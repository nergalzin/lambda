//! How well games run on Linux, according to ProtonDB.
//!
//! It knows games by their Steam id. For the ones of other launchers the id is found by title in
//! the Steam store, and only the same title counts: a wrong rating is worse than none.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::{fs, io};

use gtk::{gio, glib};
use serde::{Deserialize, Serialize};

use super::{Failure, Services, escape, get_json, normalize_title, steam_id};
use crate::dates::now;
use crate::game::Game;
use crate::ui::item::GameItem;

const TIERS: [(&str, &str); 6] = [
    ("platinum", "Platinum"),
    ("gold", "Gold"),
    ("silver", "Silver"),
    ("bronze", "Bronze"),
    ("borked", "Borked"),
    ("pending", "Pending"),
];

/// How long an answer is good for, in seconds.
const FOUND_FOR: i64 = 7 * 24 * 3600;
/// Games without reports may get some.
const NOT_FOUND_FOR: i64 = 24 * 3600;
const WORKERS: usize = 3;
/// After this many failures in a row, nothing is asked for a while.
const FAILURES: u32 = 5;
const PAUSE: i64 = 600;

#[derive(Clone, Debug, PartialEq)]
pub struct Rating {
    pub steam_id: String,
    /// The class of its color.
    pub tier: &'static str,
    pub name: &'static str,
    pub reports: u64,
}

impl Rating {
    pub fn url(&self) -> String {
        format!("https://www.protondb.com/app/{}", self.steam_id)
    }

    pub fn description(&self) -> String {
        match self.reports {
            0 => format!("ProtonDB: {}", self.name),
            1 => format!("ProtonDB: {} · 1 report", self.name),
            reports => format!("ProtonDB: {} · {reports} reports", self.name),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    /// By Steam id
    apps: HashMap<String, App>,
    /// By normalized title
    names: HashMap<String, Name>,
}

#[derive(Clone, Serialize, Deserialize)]
struct App {
    date: i64,
    tier: Option<String>,
    reports: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Name {
    date: i64,
    steam_id: Option<String>,
}

fn is_fresh(date: i64, found: bool) -> bool {
    let age = now() - date;
    // A date in the future is one from a clock that was wrong
    (0..if found { FOUND_FOR } else { NOT_FOUND_FOR }).contains(&age)
}

struct Question {
    key: String,
    title: String,
    steam_id: Option<String>,
}

struct Answer {
    steam_id: Option<String>,
    app: Option<App>,
}

pub struct Ratings {
    services: Services,
    enabled: Cell<bool>,
    cache: RefCell<Cache>,
    changed: Cell<bool>,
    queue: RefCell<VecDeque<Question>>,
    /// The games that wait for each question
    waiting: RefCell<HashMap<String, Vec<GameItem>>>,
    running: Cell<usize>,
    failures: Cell<u32>,
    paused_until: Cell<i64>,
}

impl Ratings {
    pub fn new(services: Services, enabled: bool) -> Rc<Self> {
        let cache = fs::read(services.cache.join("protondb.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Rc::new(Self {
            services,
            enabled: Cell::new(enabled),
            cache: RefCell::new(cache),
            changed: Cell::default(),
            queue: RefCell::default(),
            waiting: RefCell::default(),
            running: Cell::default(),
            failures: Cell::default(),
            paused_until: Cell::default(),
        })
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
        self.paused_until.set(0);
        if !enabled {
            self.queue.borrow_mut().clear();
            self.waiting.borrow_mut().clear();
        }
    }

    /// Games of consoles have no rating, even if there is a PC game with their name.
    fn applies_to(&self, game: &Game) -> bool {
        self.enabled.get() && game.source != "retroarch" && game.emulator.is_none()
    }

    /// The rating of a game, if it is known already.
    pub fn get(&self, game: &Game) -> Option<Rating> {
        if self.applies_to(game) {
            self.known(game)?
        } else {
            None
        }
    }

    /// The outer `None` means that it has to be asked.
    fn known(&self, game: &Game) -> Option<Option<Rating>> {
        let cache = self.cache.borrow();
        let id = match steam_id(game) {
            Some(id) => id,
            None => {
                let title = normalize_title(&game.name);
                if title.is_empty() {
                    return Some(None);
                }
                let name = cache.names.get(&title)?;
                if !is_fresh(name.date, name.steam_id.is_some()) {
                    return None;
                }
                match &name.steam_id {
                    Some(id) => id,
                    None => return Some(None),
                }
            }
        };
        let app = cache.apps.get(id)?;
        if !is_fresh(app.date, app.tier.is_some()) {
            return None;
        }
        let tier = app
            .tier
            .as_ref()
            .and_then(|tier| TIERS.iter().find(|(id, _)| id == tier));
        Some(tier.map(|(tier, name)| Rating {
            steam_id: id.to_owned(),
            tier,
            name,
            reports: app.reports,
        }))
    }

    /// Ask for the rating of a game unless it is known. The item says that it changed when it
    /// arrives; after a failure it does not, and the next request tries again.
    pub fn request(self: &Rc<Self>, item: &GameItem) {
        let game = item.game();
        if !self.applies_to(&game) || now() < self.paused_until.get() || self.known(&game).is_some()
        {
            return;
        }
        let steam_id = steam_id(&game).map(str::to_owned);
        let key = match &steam_id {
            Some(id) => format!("steam_{id}"),
            None => normalize_title(&game.name),
        };
        let mut waiting = self.waiting.borrow_mut();
        if let Some(items) = waiting.get_mut(&key) {
            // Already asked, by this game or by another with the same title
            if !items.contains(item) {
                items.push(item.clone());
            }
            return;
        }
        waiting.insert(key.clone(), vec![item.clone()]);
        self.queue.borrow_mut().push_back(Question {
            key,
            title: game.name.clone(),
            steam_id,
        });
        drop(waiting);
        self.work();
    }

    fn work(self: &Rc<Self>) {
        while self.running.get() < WORKERS {
            let Some(question) = self.queue.borrow_mut().pop_front() else {
                break;
            };
            self.running.set(self.running.get() + 1);
            let this = self.clone();
            glib::spawn_future_local(async move {
                let services = this.services.clone();
                let (key, title) = (question.key.clone(), normalize_title(&question.title));
                let by_name = question.steam_id.is_none();
                let answer = gio::spawn_blocking(move || ask(&services, &question))
                    .await
                    .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
                this.running.set(this.running.get() - 1);
                this.finish(&key, by_name.then_some(title), answer);
                this.work();
            });
        }
    }

    fn finish(self: &Rc<Self>, key: &str, title: Option<String>, answer: Result<Answer, Failure>) {
        let items = self.waiting.borrow_mut().remove(key).unwrap_or_default();
        let answer = match answer {
            Ok(answer) => answer,
            Err(error) => {
                self.failures.set(self.failures.get() + 1);
                if self.failures.get() >= FAILURES {
                    eprintln!("ProtonDB does not answer, trying again later: {error:?}");
                    self.failures.set(0);
                    self.paused_until.set(now() + PAUSE);
                    self.queue.borrow_mut().clear();
                    self.waiting.borrow_mut().clear();
                }
                return;
            }
        };
        self.failures.set(0);
        {
            let mut cache = self.cache.borrow_mut();
            if let Some(title) = title {
                let name = Name {
                    date: now(),
                    steam_id: answer.steam_id.clone(),
                };
                cache.names.insert(title, name);
            }
            if let (Some(id), Some(app)) = (answer.steam_id, answer.app) {
                cache.apps.insert(id, app);
            }
        }
        self.save_later();
        for item in items {
            item.changed();
        }
    }

    /// Not once per answer: they come together.
    fn save_later(self: &Rc<Self>) {
        if self.changed.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_seconds_local_once(5, move || {
            if let Some(this) = this.upgrade() {
                this.save();
            }
        });
    }

    pub fn save(&self) {
        if !self.changed.replace(false) {
            return;
        }
        let write = || -> io::Result<()> {
            fs::create_dir_all(&self.services.cache)?;
            let mut file = tempfile::NamedTempFile::new_in(&self.services.cache)?;
            serde_json::to_writer(&mut file, &*self.cache.borrow())?;
            file.flush()?;
            file.persist(self.path())?;
            Ok(())
        };
        if let Err(error) = write() {
            eprintln!("Couldn't save the ratings: {error}");
        }
    }

    fn path(&self) -> PathBuf {
        self.services.cache.join("protondb.json")
    }
}

/// Blocks: for a worker.
fn ask(services: &Services, question: &Question) -> Result<Answer, Failure> {
    let steam_id = match &question.steam_id {
        Some(id) => Some(id.clone()),
        None => find_steam_id(services, &question.title)?,
    };
    let Some(id) = steam_id else {
        return Ok(Answer {
            steam_id: None,
            app: None,
        });
    };

    #[derive(Deserialize)]
    struct Summary {
        tier: Option<String>,
        #[serde(default)]
        total: u64,
    }
    let summary: Summary = match get_json(&format!("{}/{id}.json", services.protondb), None) {
        // Nobody reported it
        Err(Failure::NotFound) => Summary {
            tier: None,
            total: 0,
        },
        result => result?,
    };
    Ok(Answer {
        steam_id: Some(id),
        app: Some(App {
            date: now(),
            tier: summary.tier,
            reports: summary.total,
        }),
    })
}

fn find_steam_id(services: &Services, title: &str) -> Result<Option<String>, Failure> {
    #[derive(Deserialize)]
    struct Results {
        #[serde(default)]
        items: Vec<Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        id: u64,
        #[serde(default)]
        name: String,
        #[serde(default, rename = "type")]
        kind: String,
    }
    let url = format!(
        "{}/storesearch/?term={}&cc=us&l=en",
        services.steam,
        escape(title)
    );
    let wanted = normalize_title(title);
    let results: Results = match get_json(&url, None) {
        Err(Failure::NotFound) => return Ok(None),
        result => result?,
    };
    let same = |item: &&Item| item.kind == "app" && normalize_title(&item.name) == wanted;
    Ok(results
        .items
        .iter()
        .find(same)
        .map(|item| item.id.to_string()))
}
