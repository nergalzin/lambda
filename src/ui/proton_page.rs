//! The versions of Proton in this computer, and the ones of GE-Proton that can be downloaded.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::dates;
use crate::heroic_proton;
use crate::online::Failure;
use crate::online::ge_proton::{self, Version};
use crate::proton::{self, Missing, Origin, Tool};
use crate::proton_files::{self, Step};
use crate::ui::item::GameItem;
use crate::ui::proton_games::{Launcher, launcher_of};
use crate::ui::window::MainWindow;

/// The answer of GitHub is good for this long: it takes 60 questions per hour.
const FRESH: Duration = Duration::from_secs(10 * 60);
const FEW: usize = 6;
const NAMES: usize = 3;
const VALVE: usize = 3;
/// How often the files of Steam are read while the page is open
const LOOK_EVERY: Duration = Duration::from_secs(2);

type Versions = Result<Vec<Version>, Failure>;

/// A version in this computer.
#[derive(Clone)]
struct Installed {
    tool: Tool,
    size: u64,
    /// The Steam IDs of the games that use it
    apps: Vec<String>,
    /// The same, of Heroic
    heroic: Vec<String>,
    is_default: bool,
    is_heroic_default: bool,
    can_remove: bool,
}

struct Download {
    id: String,
    canceled: Arc<AtomicBool>,
    part: Cell<f64>,
    unpacking: Cell<bool>,
    /// The ones that are shown now
    bar: gtk::ProgressBar,
    label: gtk::Label,
}

impl Download {
    fn sync(&self) {
        self.bar.set_fraction(self.part.get());
        self.label.set_label(&if self.unpacking.get() {
            "Unpacking…".into()
        } else {
            format!("Downloading… {:.0}%", self.part.get() * 100.0)
        });
    }
}

pub struct ProtonPage {
    pub widget: adw::ToolbarView,
    pub about: gtk::Label,
    /// One card for each version, and what can be done with it
    pub cards: gtk::Box,
    back: gtk::Button,
    pub refresh: gtk::Button,
    pages: gtk::Stack,
    generation: Cell<u64>,
    /// Opened from the page with the games, which is then where Back goes
    pub(super) from_games: Cell<bool>,
    show_all: Cell<bool>,
    show_all_valve: Cell<bool>,
    /// The versions of Valve that are not here, as they are shown
    missing: RefCell<Vec<Missing>>,
    /// The ones Steam is installing
    bars: RefCell<Vec<(&'static str, gtk::ProgressBar, gtk::Label)>>,
    /// The ones that were asked to Steam, which asks the user
    asked: RefCell<HashSet<&'static str>>,
    watching: Cell<bool>,
    versions: RefCell<Option<(Instant, Versions)>>,
    download: RefCell<Option<Rc<Download>>>,
}

impl ProtonPage {
    pub fn new() -> Rc<Self> {
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .action_name("win.go-back")
            .build();
        let refresh = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Look for New Versions")
            .action_name("win.refresh-proton")
            .build();
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("", ""))
            .build();
        header.pack_start(&back);
        header.pack_end(&refresh);
        let title = label("Proton Versions", &["game-title"]);
        let about = label("", &["about"]);
        for label in [&title, &about] {
            label.set_xalign(0.5);
            label.set_justify(gtk::Justification::Center);
        }
        let cards = column(10);
        let body = column(18);
        body.add_css_class("body");
        body.append(&title);
        body.append(&about);
        body.append(&cards);
        let clamp = adw::Clamp::builder().maximum_size(820).child(&body).build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let pages = gtk::Stack::builder().vexpand(true).build();
        pages.add_named(&adw::Spinner::new(), Some("loading"));
        pages.add_named(&scrolled, Some("versions"));
        let widget = adw::ToolbarView::new();
        widget.add_css_class("reports");
        widget.add_top_bar(&header);
        widget.set_content(Some(&pages));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            widget,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gdk::Key::Escape {
                    return glib::Propagation::Proceed;
                }
                let _ = widget.activate_action("win.go-back", None);
                glib::Propagation::Stop
            }
        ));
        widget.add_controller(keys);
        Rc::new(Self {
            widget,
            about,
            cards,
            back,
            refresh,
            pages,
            generation: Cell::default(),
            from_games: Cell::default(),
            show_all: Cell::default(),
            show_all_valve: Cell::default(),
            missing: RefCell::default(),
            bars: RefCell::default(),
            asked: RefCell::default(),
            watching: Cell::default(),
            versions: RefCell::default(),
            download: RefCell::default(),
        })
    }

    pub fn is_loading(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("loading")
    }

    pub fn is_downloading(&self) -> bool {
        self.download.borrow().is_some()
    }

    pub(super) fn grab_focus(&self) {
        if !self.cards.child_focus(gtk::DirectionType::TabForward) {
            self.back.grab_focus();
        }
    }

    pub(super) fn cancel(&self) {
        if let Some(download) = &*self.download.borrow() {
            download.canceled.store(true, Ordering::Relaxed);
        }
    }

    fn add(&self, widget: &impl IsA<gtk::Widget>) {
        self.cards.append(widget);
    }
}

impl MainWindow {
    pub fn show_proton_versions(self: &Rc<Self>) {
        self.proton_page.show_all.set(false);
        self.proton_page.show_all_valve.set(false);
        self.proton_page.asked.take();
        let from_games = self.pages.visible_child_name().as_deref() == Some("proton-games");
        self.proton_page.from_games.set(from_games);
        self.pages.set_visible_child_name("proton");
        self.proton_page.back.grab_focus();
        self.update_hints();
        self.load_proton_versions(true);
        self.watch_steam();
    }

    pub(super) fn refresh_proton_versions(self: &Rc<Self>) {
        self.proton_page.versions.take();
        self.load_proton_versions(true);
    }

    fn load_proton_versions(self: &Rc<Self>, spinner: bool) {
        let page = &self.proton_page;
        let generation = page.generation.get().wrapping_add(1);
        page.generation.set(generation);
        let is_online = self.settings.borrow().online.ge_proton;
        page.refresh.set_visible(is_online);
        if spinner {
            page.pages.set_visible_child_name("loading");
        }
        let steam = self.steam_folder();
        let heroic = self.heroic_folder();
        let system = self.places.system_data.clone();
        let known = page.versions.borrow().clone();
        let known = known.filter(|(date, answer)| answer.is_ok() && date.elapsed() < FRESH);
        let services = self.services.clone();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (sender, receiver) = async_channel::bounded(1);
            // Both at the same time: the network may be slow
            let question = (is_online && known.is_none()).then(|| {
                gio::spawn_blocking(move || {
                    let _ = sender.send_blocking(ge_proton::versions(&services));
                })
            });
            let installed = gio::spawn_blocking(move || {
                steam.map(|steam| {
                    let tools = proton::installed(&steam, &system);
                    let choices = heroic.as_deref().map(heroic_proton::choices);
                    let choices = choices.unwrap_or_default();
                    let default = heroic.as_deref().and_then(heroic_proton::default);
                    let about = |tool: Tool| {
                        let uses = |version: &heroic_proton::Version| {
                            let folder = tool.folder.as_deref();
                            folder.is_some_and(|folder| version.is_in(folder))
                        };
                        let games = choices.iter().filter(|(_, version)| uses(version));
                        let games = games.map(|(id, _)| id.clone()).collect();
                        let is_heroic_default = default.as_ref().is_some_and(uses);
                        let users = proton::users(&steam, &tool.id);
                        // Without knowing who uses it, it is not to be removed
                        let is_known = users.is_ok();
                        let (apps, is_default) = users.unwrap_or_default();
                        Installed {
                            size: tool.folder.as_deref().map_or(0, proton_files::size),
                            can_remove: is_known
                                && !is_default
                                && !is_heroic_default
                                && proton_files::removable(&steam, &tool).is_some(),
                            apps,
                            heroic: games,
                            is_default,
                            is_heroic_default,
                            tool,
                        }
                    };
                    let missing = proton::missing(&steam);
                    let installed = tools.into_iter().map(about).collect::<Vec<_>>();
                    (installed, missing)
                })
            })
            .await
            .unwrap_or_default();
            let versions = match (question, known) {
                (None, known) => known,
                (Some(_), _) => {
                    let answer = receiver
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
                    Some((Instant::now(), answer))
                }
            };
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.proton_page.generation.get() != generation {
                return;
            }
            this.proton_page.versions.replace(versions);
            this.fill_proton_page(installed);
        });
    }

    fn fill_proton_page(self: &Rc<Self>, found: Option<(Vec<Installed>, Vec<Missing>)>) {
        let page = &self.proton_page;
        let had_focus = self.pages.visible_child_name().as_deref() == Some("proton")
            && self.window.visible_dialog().is_none();
        while let Some(child) = page.cards.first_child() {
            page.cards.remove(&child);
        }
        page.pages.set_visible_child_name("versions");
        let Some((installed, missing)) = found else {
            page.about.set_label("The library of Steam was not found.");
            return;
        };
        let versions = page.versions.borrow().clone();
        let ids: Vec<_> = installed.iter().map(|one| one.tool.id.as_str()).collect();
        let is_online = self.settings.borrow().online.ge_proton;
        let new = match &versions {
            Some((_, Ok(versions))) => ge_proton::newer(versions, &ids).cloned(),
            _ => None,
        };
        page.about.set_label(&match (&versions, &new) {
            (Some((_, Ok(_))), Some(new)) => format!("{} is available.", new.tag),
            (Some((_, Ok(_))), None) => "You have the newest GE-Proton.".into(),
            (Some((_, Err(_))), _) => {
                "Couldn't look for new versions of GE-Proton. Try again later.".into()
            }
            (None, _) => "The ones your games can use.".into(),
        });

        // The same version can have been installed with another name for its folder
        let has = |version: &Version| {
            installed.iter().any(|one| {
                let folder = one.tool.folder.as_deref().and_then(|path| path.file_name());
                one.tool.id == version.id || folder.is_some_and(|name| *name == *version.id)
            })
        };
        if let Some(new) = new.as_ref().filter(|new| !has(new)) {
            page.add(&label("New", &["heading", "group"]));
            page.add(&self.version_card(new));
        }
        page.add(&label("In this computer", &["heading", "group"]));
        if installed.is_empty() {
            page.add(&label("None yet.", &["details"]));
        }
        let names = self.launcher_names();
        for one in &installed {
            page.add(&self.installed_card(one, &names));
        }
        self.add_missing(missing);
        page.add(&label("GE-Proton", &["heading", "group"]));
        if !is_online {
            let turn_on = button("Turn On");
            turn_on.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    this.settings.borrow_mut().online.ge_proton = true;
                    this.save_settings();
                    this.load_proton_versions(true);
                }
            ));
            page.add(&card(
                "Look for new versions",
                &["It asks GitHub for the list, every time you open this page. Nothing about you or your games is sent."],
                &[turn_on.upcast()],
            ));
        }
        if let Some((_, Ok(versions))) = &versions {
            let others: Vec<_> = versions
                .iter()
                .filter(|version| !has(version) && new.as_ref() != Some(version))
                .collect();
            let shown = if page.show_all.get() {
                others.len()
            } else {
                FEW
            };
            for version in others.iter().take(shown) {
                page.add(&self.version_card(version));
            }
            if others.len() > shown {
                let more = button("Show More");
                more.set_halign(gtk::Align::Center);
                more.connect_clicked(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_| {
                        this.proton_page.show_all.set(true);
                        this.load_proton_versions(false);
                    }
                ));
                page.add(&more);
            }
        }
        if had_focus {
            page.grab_focus();
        }
    }

    /// The names of the games, by how each launcher calls them.
    fn launcher_names(&self) -> HashMap<Launcher, HashMap<String, String>> {
        let mut names = HashMap::from(Launcher::ALL.map(|launcher| (launcher, HashMap::new())));
        for item in self.all.iter::<GameItem>().flatten() {
            if let Some((launcher, id)) = launcher_of(&item) {
                let names = names.entry(launcher).or_default();
                names.insert(id, item.game().name.clone());
            }
        }
        names
    }

    fn installed_card(
        self: &Rc<Self>,
        one: &Installed,
        names: &HashMap<Launcher, HashMap<String, String>>,
    ) -> gtk::Box {
        let mut facts = vec![match one.tool.origin {
            Origin::User => "In the folder of Steam",
            Origin::System => "Installed in the system",
            Origin::Valve => "From Valve, managed by Steam",
        }];
        let size = glib::format_size(one.size);
        if one.size > 0 {
            facts.push(&size);
        }
        if one.is_default {
            facts.push("Default of your Steam");
        }
        if one.is_heroic_default {
            facts.push("Default of your Heroic");
        }
        let facts = facts.join(" · ");
        let used = [
            (
                Launcher::Steam,
                used_by(&one.apps, &names[&Launcher::Steam]),
            ),
            (
                Launcher::Heroic,
                used_by(&one.heroic, &names[&Launcher::Heroic]),
            ),
        ];
        let used: Vec<_> = used
            .into_iter()
            .filter_map(|(launcher, users)| Some((launcher, users?)))
            .collect();
        let users: Vec<_> = used.iter().map(|(_, users)| users.as_str()).collect();
        let users = (!users.is_empty()).then(|| users.join(", "));
        let mut buttons = Vec::new();
        if one.can_remove {
            let remove = button("Remove…");
            remove.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                one,
                move |_| {
                    this.ask_remove_proton(&one, users.as_deref());
                }
            ));
            buttons.push(remove.upcast());
        }
        let app = proton::valve_app(&one.tool.id).filter(|_| one.tool.origin == Origin::Valve);
        if let Some(app) = app.filter(|_| !one.is_default && !one.is_heroic_default) {
            let remove = button("Remove…");
            remove.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    let address = format!("steam://uninstall/{app}");
                    this.open_in_steam(&address, "Confirm it in the window of Steam");
                }
            ));
            buttons.push(remove.upcast());
        }
        let card = card(&one.tool.name, &[&facts], &buttons);
        if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
            for (launcher, users) in used {
                let line = gtk::Box::builder().spacing(7).margin_top(4).build();
                let icon = launcher.icon();
                icon.set_valign(gtk::Align::Start);
                line.append(&icon);
                line.append(&label(&users, &["details"]));
                text.append(&line);
            }
        }
        card
    }

    /// The versions of Valve that can be installed. Steam does it, after asking the user.
    fn add_missing(self: &Rc<Self>, missing: Vec<Missing>) {
        let page = &self.proton_page;
        page.bars.take();
        let all = page.show_all_valve.get();
        if !missing.is_empty() {
            page.add(&label("Valve, through Steam", &["heading", "group"]));
        }
        let mut hidden = false;
        for (position, one) in missing.iter().enumerate() {
            if one.installing.is_none() && !all && position >= VALVE {
                hidden = true;
                continue;
            }
            page.add(&self.missing_card(one));
        }
        if hidden {
            let more = button("Show More");
            more.set_halign(gtk::Align::Center);
            more.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    this.proton_page.show_all_valve.set(true);
                    this.load_proton_versions(false);
                }
            ));
            page.add(&more);
        }
        page.missing.replace(missing);
    }

    fn missing_card(self: &Rc<Self>, one: &Missing) -> gtk::Box {
        let page = &self.proton_page;
        let (app, name) = (one.app, one.name);
        if let Some(part) = one.installing {
            page.asked.borrow_mut().remove(app);
            let card = card(name, &[], &[]);
            let text = label("", &["details"]);
            let bar = gtk::ProgressBar::builder().margin_top(6).build();
            sync_steam_download(&bar, &text, part);
            if let Some(place) = card.first_child().and_downcast::<gtk::Box>() {
                place.append(&text);
                place.append(&bar);
            }
            page.bars.borrow_mut().push((app, bar, text));
            return card;
        }
        let install = button("Install");
        let was_asked = page.asked.borrow().contains(app);
        let card = card(
            name,
            &[if was_asked {
                WAITING
            } else {
                "Downloaded and updated by Steam"
            }],
            &[install.clone().upcast()],
        );
        let details = card.first_child().and_then(|text| text.last_child());
        install.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let address = format!("steam://install/{app}");
                if this.open_in_steam(&address, "Confirm it in the window of Steam") {
                    this.proton_page.asked.borrow_mut().insert(app);
                    if let Some(details) = details.and_downcast_ref::<gtk::Label>() {
                        details.set_label(WAITING);
                    }
                }
            }
        ));
        card
    }

    /// Follow what Steam does, while the page is open.
    fn watch_steam(self: &Rc<Self>) {
        if self.proton_page.watching.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(LOOK_EVERY).await;
                let Some(steam) = this.upgrade().and_then(|this| {
                    let is_here = this.pages.visible_child_name().as_deref() == Some("proton");
                    this.proton_page.watching.set(is_here);
                    // Without Steam there was nothing to follow
                    is_here.then(|| this.steam_folder())
                }) else {
                    return;
                };
                let Some(steam) = steam else {
                    continue;
                };
                let now = gio::spawn_blocking(move || proton::missing(&steam)).await;
                if let (Some(this), Ok(now)) = (this.upgrade(), now) {
                    this.follow_steam(now);
                }
            }
        });
    }

    fn follow_steam(self: &Rc<Self>, now: Vec<Missing>) {
        let page = &self.proton_page;
        // A question is open, or the list is being read
        if page.is_loading() || self.window.visible_dialog().is_some() {
            return;
        }
        let place = |list: &[Missing]| -> Vec<_> {
            let places = list.iter();
            places
                .map(|one| (one.app, one.installing.is_some()))
                .collect()
        };
        let is_same = place(&page.missing.borrow()) == place(&now);
        if !is_same {
            self.load_proton_versions(false);
            return;
        }
        for (app, bar, text) in &*page.bars.borrow() {
            let part = now.iter().find(|one| one.app == *app);
            sync_steam_download(bar, text, part.and_then(|one| one.installing).flatten());
        }
        page.missing.replace(now);
    }

    fn version_card(self: &Rc<Self>, version: &Version) -> gtk::Box {
        let size = glib::format_size(version.file.size);
        let facts = format!("{} · {size} to download", dates::relative(version.date));
        if version.is_bad {
            let card = card(&version.tag, &[&facts], &[]);
            let warning = label("Its author says not to use this one", &["caution"]);
            if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
                text.append(&warning);
            }
            return card;
        }
        let current = self.proton_page.download.borrow().clone();
        if let Some(download) = current.as_ref().filter(|now| now.id == version.id) {
            for widget in [
                download.bar.upcast_ref::<gtk::Widget>(),
                download.label.upcast_ref(),
            ] {
                if let Some(old) = widget.parent().and_downcast::<gtk::Box>() {
                    old.remove(widget);
                }
            }
            let cancel = button("Cancel");
            cancel.connect_clicked(glib::clone!(
                #[strong]
                download,
                move |button| {
                    button.set_sensitive(false);
                    download.canceled.store(true, Ordering::Relaxed);
                }
            ));
            let card = card(&version.tag, &[], &[cancel.upcast()]);
            if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
                text.append(&download.label);
                text.append(&download.bar);
            }
            return card;
        }
        let install = button("Install");
        // One at a time
        install.set_sensitive(current.is_none());
        install.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            version,
            move |_| this.install_proton(&version)
        ));
        card(&version.tag, &[&facts], &[install.upcast()])
    }

    pub fn install_proton(self: &Rc<Self>, version: &Version) {
        let page = &self.proton_page;
        let Some(steam) = self.steam_folder().filter(|_| !page.is_downloading()) else {
            return;
        };
        let download = Rc::new(Download {
            id: version.id.clone(),
            canceled: Arc::default(),
            part: Cell::default(),
            unpacking: Cell::default(),
            bar: gtk::ProgressBar::builder().margin_top(6).build(),
            label: label("", &["details"]),
        });
        download.sync();
        page.download.replace(Some(download.clone()));
        self.load_proton_versions(false);

        let (sender, receiver) = async_channel::bounded(4);
        let canceled = download.canceled.clone();
        let (services, version) = (self.services.clone(), version.clone());
        let tag = version.tag.clone();
        let work = gio::spawn_blocking(move || {
            proton_files::install(&steam, &services, &version, |step| {
                let _ = match step {
                    // The next one says more
                    Step::Downloading(part) => sender.try_send(Some(part)),
                    Step::Unpacking => sender.try_send(None),
                };
                !canceled.load(Ordering::Relaxed)
            })
        });
        glib::spawn_future_local(glib::clone!(
            #[strong]
            download,
            async move {
                while let Ok(step) = receiver.recv().await {
                    match step {
                        Some(part) => download.part.set(part),
                        None => {
                            download.part.set(1.0);
                            download.unpacking.set(true);
                        }
                    }
                    download.sync();
                }
            }
        ));
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let done = work
                .await
                .unwrap_or_else(|_| Err("unexpected error".into()));
            let Some(this) = this.upgrade() else {
                return;
            };
            this.proton_page.download.take();
            match done {
                Ok(()) if (this.is_steam_running.get())() => {
                    this.toast(&format!("{tag} installed. Restart Steam to use it"));
                }
                Ok(()) => this.toast(&format!("{tag} installed")),
                Err(_) if download.canceled.load(Ordering::Relaxed) => {
                    this.toast("Download canceled");
                }
                Err(error) => this.toast(&format!("{tag} was not installed: {error}")),
            }
            this.load_proton_versions(false);
        });
    }

    fn ask_remove_proton(
        self: &Rc<Self>,
        one: &Installed,
        users: Option<&str>,
    ) -> Option<adw::AlertDialog> {
        if (self.is_steam_running.get())() {
            self.toast("Close Steam first: it may be using it");
            return None;
        }
        if !one.heroic.is_empty() && (self.is_heroic_running.get())() {
            self.toast("Close Heroic first: its games use it");
            return None;
        }
        let mut text = format!("It frees {}.", glib::format_size(one.size));
        if let Some(users) = users {
            text.push_str(&format!(
                "\n\nUsed by {users}. They will use the default of their launcher from now on."
            ));
        }
        let dialog =
            adw::AlertDialog::new(Some(&format!("Remove {}?", one.tool.name)), Some(&text));
        dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove")]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let (tool, games) = (one.tool.clone(), one.heroic.clone());
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response == "remove" {
                        this.remove_proton(tool.clone(), games.clone());
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        Some(dialog)
    }

    fn remove_proton(self: &Rc<Self>, tool: Tool, games: Vec<String>) {
        // It may have been opened while the question was there
        if (self.is_steam_running.get())() {
            self.toast("Close Steam first: it may be using it");
            return;
        }
        let Some(steam) = self
            .steam_folder()
            .filter(|_| !self.proton_page.is_downloading())
        else {
            self.toast("Wait for the download to end");
            return;
        };
        // First these: a game must not be left with a version that is gone
        for id in &games {
            let written = self.write_heroic(|root| heroic_proton::write(root, id, None));
            if written.is_none() {
                return;
            }
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let name = tool.name.clone();
            let done = gio::spawn_blocking(move || proton_files::remove(&steam, &tool))
                .await
                .unwrap_or_else(|_| Err("unexpected error".into()));
            let Some(this) = this.upgrade() else {
                return;
            };
            match done {
                Ok(()) => this.toast(&format!("{name} removed")),
                Err(error) => this.toast(&format!("Couldn't remove {name}: {error}")),
            }
            this.load_proton_versions(false);
        });
    }
}

const WAITING: &str = "Confirm it in the window of Steam. It continues here";

fn sync_steam_download(bar: &gtk::ProgressBar, text: &gtk::Label, part: Option<f64>) {
    bar.set_visible(part.is_some());
    bar.set_fraction(part.unwrap_or(0.0));
    text.set_label(&match part {
        Some(part) => format!("Steam is installing it… {:.0}%", part * 100.0),
        None => "Steam is installing it…".into(),
    });
}

/// "One, Two and 3 more". Games that are not in the library have no name here.
fn used_by(apps: &[String], names: &HashMap<String, String>) -> Option<String> {
    let mut known: Vec<&str> = apps
        .iter()
        .filter_map(|app| names.get(app).map(String::as_str))
        .collect();
    known.sort_unstable();
    known.truncate(NAMES);
    let others = apps.len() - known.len();
    let games = if others == 1 { "game" } else { "games" };
    match (known.is_empty(), others) {
        (true, 0) => None,
        (true, _) => Some(format!("{others} {games} not in your library")),
        (false, 0) => Some(known.join(", ")),
        (false, _) => Some(format!("{} and {others} more", known.join(", "))),
    }
}

fn card(title: &str, lines: &[&str], buttons: &[gtk::Widget]) -> gtk::Box {
    let text = column(3);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&label(title, &["with"]));
    for line in lines {
        text.append(&label(line, &["details"]));
    }
    let card = gtk::Box::builder()
        .spacing(12)
        .css_classes(["version"])
        .build();
    card.append(&text);
    for button in buttons {
        card.append(button);
    }
    card
}

fn button(text: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(text)
        .valign(gtk::Align::Center)
        .build()
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(spacing)
        .build()
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .css_classes(classes.to_vec())
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_uses_a_version() {
        let names = ["b", "a", "d", "c"].map(|name| (name.to_owned(), name.to_uppercase()));
        let names = HashMap::from(names);
        let used = |apps: &[&str]| {
            let apps: Vec<_> = apps.iter().map(|app| app.to_string()).collect();
            used_by(&apps, &names).unwrap_or_default()
        };
        assert_eq!(used(&[]), "");
        assert_eq!(used(&["b", "a"]), "A, B");
        assert_eq!(used(&["x"]), "1 game not in your library");
        assert_eq!(used(&["a", "b", "c", "d", "x"]), "A, B, C and 2 more");
    }
}
