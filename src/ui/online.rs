//! What the window does with the online services.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::art;
use crate::artwork::NewCover;
use crate::game::Game;
use crate::import::{Image, steam as steam_images};
use crate::online::{Failure, OnlineSettings, steam, steam_id, steamgriddb};
use crate::ui::item::GameItem;
use crate::ui::online_page::OnlinePage;
use crate::ui::window::{MainWindow, Undo};

/// How many covers are made at the same time.
const COVER_WORKERS: usize = 4;
/// Failures in a row that mean that there is no point in going on.
const FAILURES: u32 = 3;
/// The store answers about 200 questions every 5 minutes.
const STORE_BURST: usize = 100;
const STORE_PACE: Duration = Duration::from_millis(1600);

/// A game whose cover is missing or can be a better one.
pub(super) struct CoverJob {
    pub item: GameItem,
    /// What its launcher has.
    pub image: Option<Image>,
}

#[derive(Default)]
struct CoverRun {
    waiting: RefCell<VecDeque<CoverJob>>,
    made: Cell<usize>,
    failures: Cell<u32>,
    /// Why SteamGridDB is not asked anymore.
    stopped: RefCell<Option<Failure>>,
}

impl MainWindow {
    pub(super) fn online_page(self: &Rc<Self>) -> Rc<OnlinePage> {
        let settings = self.settings.borrow().online.clone();
        let page = Rc::new(OnlinePage::new(
            settings,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |online| this.set_online(online)
            ),
        ));
        page.set_updating(self.updating_covers.get());
        page.update.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            page,
            move |_| {
                page.set_updating(true);
                glib::spawn_future_local(async move {
                    this.update_covers().await;
                    page.set_updating(false);
                });
            }
        ));
        page
    }

    fn set_online(self: &Rc<Self>, online: OnlineSettings) {
        let old = std::mem::replace(&mut self.settings.borrow_mut().online, online.clone());
        self.save_settings();
        if old.protondb != online.protondb {
            self.ratings.set_enabled(online.protondb);
            if let Some(item) = self.hero.item() {
                self.ratings.request(&item);
                item.changed();
            }
        }
        if online.steam && !old.steam {
            self.complete_steam_games();
        }
    }

    /// Ask the store about the Steam games without a developer, one at a time.
    pub(super) fn complete_steam_games(self: &Rc<Self>) {
        if !self.settings.borrow().online.steam || self.asking_steam.replace(true) {
            return;
        }
        let ids: Vec<_> = self
            .all
            .iter::<GameItem>()
            .flatten()
            .filter(|item| item.game().developer.is_none())
            .filter_map(|item| Some((item.id(), steam_id(&item.game())?.to_owned())))
            .collect();
        let services = self.services.clone();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut failures = 0;
            let mut not_games = Vec::new();
            for (position, (game_id, id)) in ids.into_iter().enumerate() {
                if position >= STORE_BURST {
                    glib::timeout_future(STORE_PACE).await;
                }
                let services = services.clone();
                let answer = gio::spawn_blocking(move || steam::app(&services, &id)).await;
                let Some(this) = this.upgrade() else {
                    return;
                };
                if !this.settings.borrow().online.steam {
                    break;
                }
                let app = match answer {
                    Ok(Ok(app)) => app,
                    // Not sold anymore, or not in this country: it is still a game
                    Ok(Err(Failure::NotFound)) => continue,
                    error => {
                        eprintln!(
                            "Steam does not answer: {:?}",
                            error.map(|answer| answer.err())
                        );
                        failures += 1;
                        if failures == FAILURES {
                            break;
                        }
                        continue;
                    }
                };
                failures = 0;
                // It may have changed, or be gone, meanwhile
                let Some(item) = this.find(&game_id) else {
                    continue;
                };
                let game = item.game().clone();
                if game.developer.is_none() && app.developer.is_some() {
                    // Having it saved is also what makes this not ask, and not remove, again
                    if this.update(
                        &item,
                        Game {
                            developer: app.developer,
                            ..game
                        },
                    ) && !app.is_game
                    {
                        not_games.push(game_id);
                    }
                }
            }
            if let Some(this) = this.upgrade() {
                this.asking_steam.set(false);
                let removed = this.take_out(&not_games.into_iter().collect(), false);
                let text = match removed.as_slice() {
                    [] => return,
                    [app] => format!("{} removed: it is not a game", app.name),
                    apps => format!("{} apps that are not games removed", apps.len()),
                };
                this.toast_undo(&text, Undo::Remove(removed));
            }
        });
    }

    /// Download the covers the library does not have, or better ones.
    async fn update_covers(self: &Rc<Self>) {
        if self.updating_covers.replace(true) {
            return;
        }
        let jobs = self
            .all
            .iter::<GameItem>()
            .flatten()
            .map(|item| CoverJob { item, image: None })
            .collect();
        let (made, failure) = self.make_covers(jobs, true).await;
        self.updating_covers.set(false);
        self.toast(&match made {
            0 => "No covers were updated".into(),
            1 => "1 cover updated".into(),
            made => format!("{made} covers updated"),
        });
        if let Some(failure) = failure {
            self.explain_sgdb(&failure);
        }
    }

    pub(super) fn explain_sgdb(&self, failure: &Failure) {
        let (title, text) = match failure {
            Failure::Denied => (
                "SteamGridDB Did Not Accept the Key",
                "Check the API key in Preferences, under Online.",
            ),
            _ => (
                "SteamGridDB Does Not Answer",
                "Some covers were not downloaded. Check your connection and try again later, with \
                 Update Covers in Preferences, under Online.",
            ),
        };
        let alert = adw::AlertDialog::new(Some(title), Some(text));
        alert.add_response("close", "Close");
        alert.present(Some(&self.window));
    }

    /// Make covers, a few at a time. With `replace`, also for games that have one, if the user
    /// prefers the ones of SteamGridDB. Returns how many, and why the downloads stopped.
    pub(super) async fn make_covers(
        self: &Rc<Self>,
        jobs: Vec<CoverJob>,
        replace: bool,
    ) -> (usize, Option<Failure>) {
        let run = Rc::new(CoverRun {
            waiting: RefCell::new(jobs.into()),
            ..CoverRun::default()
        });
        let workers = [(); COVER_WORKERS].map(|()| {
            let (this, run) = (Rc::downgrade(self), run.clone());
            glib::spawn_future_local(async move {
                loop {
                    let job = run.waiting.borrow_mut().pop_front();
                    let (Some(job), Some(this)) = (job, this.upgrade()) else {
                        break;
                    };
                    this.make_cover(job, &run, replace).await;
                }
            })
        });
        for worker in workers {
            let _ = worker.await;
        }
        (run.made.get(), run.stopped.take())
    }

    async fn make_cover(self: &Rc<Self>, job: CoverJob, run: &CoverRun, replace: bool) {
        let game = job.item.game().clone();
        let online = self.settings.borrow().online.clone();
        self.make_art(&job.item, &game, run).await;
        let had = self.covers.exists(&game.game_id);
        let can_replace = replace && online.uses_sgdb() && online.sgdb_prefer && !game.own_cover;
        if game.no_cover || (had && !can_replace) {
            return;
        }
        let mut cover = None;
        // Its own image goes first, unless the user prefers the other
        for downloads in [online.sgdb_prefer, !online.sgdb_prefer] {
            cover = if downloads {
                self.download_cover(&game, run).await
            } else {
                self.own_image(&game, job.image.clone()).await
            };
            if cover.is_some() {
                break;
            }
        }
        let Some(cover) = cover else {
            return;
        };
        // The user may have chosen one, deleted it or removed the game meanwhile
        {
            let now = job.item.game();
            let chosen =
                now.no_cover || now.own_cover || (!had && self.covers.exists(&game.game_id));
            if chosen || self.all.find(&job.item).is_none() {
                return;
            }
        }
        match self.covers.install(&game.game_id, Some(cover)) {
            Ok(()) => run.made.set(run.made.get() + 1),
            Err(error) => {
                eprintln!("Couldn't save the cover of {}: {error}", game.game_id);
                return;
            }
        }
        job.item.changed();
        self.image_changed(&job.item);
    }

    async fn own_image(&self, game: &Game, image: Option<Image>) -> Option<NewCover> {
        let cover = self
            .covers
            .prepare(image?, self.window.scale_factor())
            .await;
        cover
            .inspect_err(|error| eprintln!("No cover for {}: {error}", game.game_id))
            .ok()
    }

    async fn download_cover(&self, game: &Game, run: &CoverRun) -> Option<NewCover> {
        let online = self.settings.borrow().online.clone();
        if !online.uses_sgdb() || run.stopped.borrow().is_some() {
            return None;
        }
        let request = request(&online, game);
        let scale = self.window.scale_factor();
        let result = self
            .covers
            .download(self.services.clone(), request, scale)
            .await;
        match result {
            Ok(cover) => {
                run.failures.set(0);
                return Some(cover);
            }
            Err(Failure::NotFound) => run.failures.set(0),
            Err(failure) => {
                eprintln!("No cover for {}: {failure:?}", game.game_id);
                run.failed(failure);
            }
        }
        None
    }

    /// Download the background of one game again, after the user stopped using another.
    pub(super) async fn find_background(self: &Rc<Self>, item: &GameItem) {
        let game = item.game().clone();
        self.make_art(item, &game, &CoverRun::default()).await;
    }

    /// Go back to the cover its launcher or SteamGridDB has. Without one, the cover stays.
    pub(super) async fn find_cover(self: &Rc<Self>, item: &GameItem) {
        let game = item.game().clone();
        let changes = self.covers.changes(&game.game_id);
        let (prefer, import) = {
            let settings = self.settings.borrow();
            (settings.online.sgdb_prefer, settings.import.clone())
        };
        let (places, of_steam) = (self.places.clone(), game.clone());
        let image = gio::spawn_blocking(move || {
            art::of_steam(&places, &import, &of_steam, &steam_images::COVERS)
        });
        let image = image.await.ok().flatten().map(Image::Cover);
        let run = CoverRun::default();
        let mut cover = None;
        for downloads in [prefer, !prefer] {
            cover = if downloads {
                self.download_cover(&game, &run).await
            } else {
                self.own_image(&game, image.clone()).await
            };
            if cover.is_some() {
                break;
            }
        }
        // The user may have chosen another one meanwhile
        if self.covers.changes(&game.game_id) != changes {
            return;
        }
        match cover {
            Some(cover) => {
                self.set_cover(item, cover, false);
            }
            None => self.toast(&format!("No other cover was found for {}", game.name)),
        }
    }

    /// Download the wide image of a game that has none in this computer.
    async fn make_art(self: &Rc<Self>, item: &GameItem, game: &Game, run: &CoverRun) {
        let (online, import) = {
            let settings = self.settings.borrow();
            (settings.online.clone(), settings.import.clone())
        };
        if !online.uses_sgdb() || run.stopped.borrow().is_some() {
            return;
        }
        let (library, places) = (self.library.root().to_owned(), self.places.clone());
        let (services, request) = (self.services.clone(), request(&online, game));
        let game = game.clone();
        let id = game.game_id.clone();
        let result = gio::spawn_blocking(move || {
            let has_one = art::downloaded(&library, &game.game_id).is_some()
                || art::of_steam(&places, &import, &game, &["library_hero.jpg"]).is_some();
            if has_one {
                return Ok(None);
            }
            let failed = |error: std::io::Error| Failure::Later(error.to_string());
            let mut file = art::temporary(&library).map_err(failed)?;
            steamgriddb::hero(&services, &request, &mut file)?;
            if art::load(file.path()).is_none() {
                return Err(Failure::NotFound);
            }
            Ok(Some(file.into_temp_path()))
        })
        .await;
        match result {
            Ok(Ok(Some(file))) => {
                run.failures.set(0);
                // The user may have chosen one meanwhile
                if art::downloaded(self.library.root(), &id).is_some() {
                    return;
                }
                match art::install(self.library.root(), &id, file) {
                    Ok(()) => self.image_changed(item),
                    Err(error) => eprintln!("Couldn't save the background of {id}: {error}"),
                }
            }
            Ok(Ok(None) | Err(Failure::NotFound)) => {}
            Ok(Err(failure)) => run.failed(failure),
            Err(_) => {}
        }
    }
}

impl CoverRun {
    fn failed(&self, failure: Failure) {
        self.failures.set(self.failures.get() + 1);
        if failure == Failure::Denied || self.failures.get() >= FAILURES {
            self.stopped.replace(Some(failure));
        }
    }
}

pub(super) fn request(online: &OnlineSettings, game: &Game) -> steamgriddb::Request {
    steamgriddb::Request {
        key: online.sgdb_key.clone(),
        name: game.name.clone(),
        steam_id: steam_id(game).map(str::to_owned),
        animated: online.sgdb_animated,
    }
}
