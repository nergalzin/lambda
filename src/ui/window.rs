//! The main window: it owns the games and everything that changes them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::covers::Covers;
use crate::dates::now;
use crate::game::Game;
use crate::heroic_proton;
use crate::import::{self, Places, Plan, Scan, Source};
use crate::library::Library;
use crate::online::Services;
use crate::online::protondb::{Rating, Ratings};
use crate::online::steamgriddb::Kind;
use crate::platform::{badge, client_command};
use crate::playtime;
use crate::query::SortMode;
use crate::settings::{HintMode, HintStyle, Layout, MainMenu, PreferencesPlace, Settings};
use crate::ui::controller::Controller;
use crate::ui::editor::{CoverChange, Edit, Editor};
use crate::ui::games::{Games, sorted};
use crate::ui::hero::Hero;
use crate::ui::hints::HintBar;
use crate::ui::import_page::ImportPage;
use crate::ui::item::GameItem;
use crate::ui::main_menu::main_menu;
use crate::ui::online::CoverJob;
use crate::ui::preferences::Preferences;
use crate::ui::proton_games::{Launcher, ProtonGames, launcher_of};
use crate::ui::proton_page::ProtonPage;
use crate::ui::protondb_page::ProtonDbPage;
use crate::ui::stage::Stage;
use crate::ui::tabs::Shown;
use crate::ui::top::Top;
use crate::update::{Install, VERSION};
use crate::{APP_ID, launch, launch_options};

/// Something Ctrl+Z or the button of a toast can take back.
pub(super) enum Undo {
    /// The game was hidden or shown
    Hide(String),
    Remove(Vec<Game>),
    /// The collections some games were in
    Collections(Vec<(String, Vec<String>)>),
    Import {
        added: HashSet<String>,
        /// Games that had been missing
        back: HashSet<String>,
        gone: Vec<Game>,
    },
    /// The Steam ID of a game, and what it had
    LaunchOptions(String, Option<String>),
    /// The same, with its version of Proton
    Proton(String, Option<String>),
    /// A game of Heroic, and what its settings had
    HeroicProton(String, Option<serde_json::Value>),
}

/// The narrowest the window can be
const PANEL_WIDTH: i32 = 360;

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub stage: Stage,
    /// The library, the reports of ProtonDB and the versions of Proton
    pub pages: gtk::Stack,
    pub protondb_page: Rc<ProtonDbPage>,
    pub proton_page: Rc<ProtonPage>,
    pub proton_games: Rc<ProtonGames>,
    preferences_place: adw::Bin,
    /// Over the right side of the pages
    preferences_panel: adw::Bin,
    /// While their page is shown
    pub(super) open_preferences: RefCell<Option<Rc<Preferences>>>,
    /// The tests have their own
    pub is_steam_running: Cell<fn() -> bool>,
    pub is_heroic_running: Cell<fn() -> bool>,
    pub open_address: Cell<fn(&str) -> std::io::Result<()>>,
    pub top: Top,
    pub hero: Rc<Hero>,
    pub games: Rc<Games>,
    /// What there is instead of games
    pub empty: adw::StatusPage,
    pub covers: Rc<Covers>,
    pub library: Library,
    pub hint_bar: HintBar,
    pub(super) controller: Controller,
    pub(super) current_queued: Cell<bool>,
    pub(super) art_generation: Cell<u64>,
    /// How this copy of the app was installed
    pub install: RefCell<Install>,
    pub(super) checking_updates: Cell<bool>,
    toasts: adw::ToastOverlay,
    last_toast: RefCell<Option<adw::Toast>>,
    pub(super) all: gio::ListStore,
    sorter: gtk::CustomSorter,
    sort: Rc<Cell<SortMode>>,
    /// What was chosen in the tabs
    chosen: Rc<RefCell<Shown>>,
    /// The minutes each game was played
    playtime: RefCell<HashMap<String, u64>>,
    reading_playtime: Cell<bool>,
    /// What can be undone, the last one at the end, each with its toast
    undo: RefCell<Vec<(adw::Toast, Undo)>>,
    pub(super) settings: RefCell<Settings>,
    pub places: Places,
    pub(super) services: Services,
    pub(super) ratings: Rc<Ratings>,
    pub(super) updating_covers: Cell<bool>,
    pub(super) asking_steam: Cell<bool>,
}

impl MainWindow {
    pub fn new(
        app: &adw::Application,
        library: Library,
        settings: Settings,
        places: Places,
        services: Services,
    ) -> Rc<Self> {
        super::load_resources();

        let covers = Rc::new(Covers::new(library.covers_dir()));
        let ratings = Ratings::new(services.clone(), settings.online.protondb);
        let sort = Rc::new(Cell::new(
            SortMode::from_id(&settings.sort).unwrap_or_default(),
        ));
        let all = gio::ListStore::new::<GameItem>();
        all.extend_from_slice(
            &library
                .load()
                .into_iter()
                .map(GameItem::new)
                .collect::<Vec<_>>(),
        );

        // Sorted first, then filtered: a keystroke in the search never sorts again
        let sorter = gtk::CustomSorter::new(glib::clone!(
            #[strong]
            sort,
            move |a, b| {
                let item = |object| -> &GameItem {
                    glib::Object::downcast_ref(object).expect("a list of games")
                };
                item(a).keys().compare(&item(b).keys(), sort.get()).into()
            }
        ));
        let sorted = sorted(&all, &sorter);
        let chosen = Rc::new(RefCell::new(Shown::All));

        let import = gtk::Button::builder()
            .label("Import")
            .halign(gtk::Align::Center)
            .action_name("win.import")
            .css_classes(["pill", "suggested-action"])
            .build();
        let games = Games::new(
            &sorted,
            &covers,
            glib::clone!(
                #[strong]
                chosen,
                move |item| chosen.borrow().has(&item.game())
            ),
        );
        games.set_click_launches(settings.cover_launches_game);
        let empty = adw::StatusPage::builder().child(&import).build();
        let top = Top::new(&add_menu());
        let hero = Hero::new(&ratings);
        let stage = Stage::new(&top.widget, &hero, &games, &empty, settings.layout);

        let protondb_page = ProtonDbPage::new(services.clone());
        let pages = gtk::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        pages.add_named(&stage, Some("library"));
        pages.add_named(&protondb_page.widget, Some("protondb"));
        let proton_page = ProtonPage::new();
        pages.add_named(&proton_page.widget, Some("proton"));
        let proton_games = ProtonGames::new();
        pages.add_named(&proton_games.widget, Some("proton-games"));
        let preferences_place = adw::Bin::new();
        pages.add_named(&preferences_place, Some("preferences"));
        pages.set_visible_child_name("library");

        let toasts = adw::ToastOverlay::new();
        toasts.set_vexpand(true);
        let preferences_panel = adw::Bin::builder()
            .halign(gtk::Align::End)
            .width_request(PANEL_WIDTH)
            .css_classes(["preferences-panel"])
            .visible(false)
            .build();
        let overlay = gtk::Overlay::builder().child(&pages).build();
        overlay.add_overlay(&preferences_panel);
        toasts.set_child(Some(&overlay));
        let hint_bar = HintBar::new();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        content.append(&toasts);
        content.append(&hint_bar.widget);

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Lambda")
            .default_width(settings.width)
            .default_height(settings.height)
            .maximized(settings.maximized)
            .width_request(360)
            .height_request(340)
            .content(&content)
            .build();

        let this = Rc::new(Self {
            window,
            stage,
            pages,
            protondb_page,
            proton_page,
            proton_games,
            preferences_place,
            preferences_panel,
            open_preferences: RefCell::default(),
            open_address: Cell::new(crate::ui::launch_options::open_address),
            is_heroic_running: Cell::new(heroic_proton::is_running),
            is_steam_running: Cell::new(launch_options::is_steam_running),
            top,
            hero,
            games,
            empty,
            covers,
            library,
            hint_bar,
            controller: Controller::default(),
            current_queued: Cell::default(),
            art_generation: Cell::default(),
            install: RefCell::new(Install::current()),
            checking_updates: Cell::default(),
            toasts,
            last_toast: RefCell::default(),
            all,
            sorter,
            sort,
            chosen,
            playtime: RefCell::default(),
            reading_playtime: Cell::default(),
            undo: RefCell::default(),
            settings: RefCell::new(settings),
            places,
            services,
            ratings,
            updating_covers: Cell::default(),
            asking_steam: Cell::default(),
        });
        this.connect();
        this.add_actions(app);
        this.update_tabs();
        this.connect_current();
        this.connect_controller();
        this
    }

    pub fn present(self: &Rc<Self>) {
        self.window.present();
        self.games.grab_focus();
        self.refresh_playtime();
        if self.settings.borrow().import.automatic {
            self.import(true);
        }
        if self.settings.borrow().check_updates {
            self.check_updates(true);
        }
    }

    fn connect(self: &Rc<Self>) {
        // One of them always changes when the other does
        self.proton_page.tabs[1].connect_toggled(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.draw_proton_page()
        ));
        self.top.menu.set_create_popup_func(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| {
                let style = this.settings.borrow().main_menu;
                let shows_hidden = this.top.tabs.selected() == Shown::Hidden;
                button.set_popover(Some(&main_menu(style, this.sort.get(), shows_hidden)));
            }
        ));
        // From the library beside the panel, as from inside of it
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gtk::gdk::Key::Escape || this.open_preferences.borrow().is_none() {
                    return glib::Propagation::Proceed;
                }
                this.leave_page();
                glib::Propagation::Stop
            }
        ));
        self.pages.add_controller(keys);
        self.pages.connect_visible_child_name_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |pages| {
                if pages.visible_child_name().as_deref() != Some("preferences") {
                    this.close_preferences();
                }
            }
        ));
        self.protondb_page.connect_apply(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |item, options| {
                this.ask_launch_options(item, options);
            }
        ));
        self.protondb_page.connect_explain(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |line| {
                this.explain(line);
            }
        ));
        self.top.tabs.connect_selected(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |chosen| {
                this.top
                    .edit_collection
                    .set_visible(matches!(chosen, Shown::Collection(_)));
                let old = this.chosen.replace(chosen);
                this.games.refilter();
                this.show_current();
                if old == Shown::Hidden {
                    // Its tab goes away, but not from inside of a click on another
                    glib::idle_add_local_once(move || this.update_tabs());
                }
            }
        ));

        // Back from a game, probably
        self.window.connect_is_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |window| {
                if window.is_active() {
                    this.refresh_playtime();
                }
            }
        ));

        // Not an accelerator of the app: text entries have their own Ctrl+Z
        let undo = gtk::ShortcutController::new();
        undo.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<primary>z"),
            Some(gtk::NamedAction::new("win.undo")),
        ));
        self.stage.add_controller(undo);

        // The one strong reference: the window owns its state until it closes
        let this = RefCell::new(Some(self.clone()));
        self.window.connect_close_request(move |_| {
            if let Some(this) = this.take() {
                this.save_settings();
                this.ratings.save();
                this.proton_page.cancel();
            }
            glib::Propagation::Proceed
        });
    }

    fn add_actions(self: &Rc<Self>, app: &adw::Application) {
        type Window = adw::ApplicationWindow;
        let simple = |name: &str, run: fn(&Rc<Self>)| {
            gio::ActionEntry::builder(name)
                .activate(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_: &Window, _, _| run(&this)
                ))
                .build()
        };
        // Its parameter is the id of the game
        let on_game = |name: &str, run: fn(&Rc<Self>, &GameItem)| {
            gio::ActionEntry::builder(name)
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate(glib::clone!(
                    #[weak(rename_to = this)]
                    self,
                    move |_: &Window, _, id| {
                        if let Some(item) = id.and_then(|id| this.find(id.str()?)) {
                            run(&this, &item);
                        }
                    }
                ))
                .build()
        };
        let sort = gio::ActionEntry::builder("sort")
            .parameter_type(Some(glib::VariantTy::STRING))
            .state(self.sort.get().id().to_variant())
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_: &Window, action, id| {
                    if let Some(mode) = id.and_then(|id| id.str()).and_then(SortMode::from_id) {
                        action.set_state(&mode.id().to_variant());
                        this.set_sort(mode);
                    }
                }
            ))
            .build();
        let layout = gio::ActionEntry::builder("layout")
            .parameter_type(Some(glib::VariantTy::STRING))
            .state(self.settings.borrow().layout.id().to_variant())
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_: &Window, _, id| {
                    if let Some(layout) = id.and_then(|id| id.str()).and_then(Layout::from_id) {
                        this.set_layout(layout);
                    }
                }
            ))
            .build();
        // Its parameter is the address the name of the game is added to
        let web_search = gio::ActionEntry::builder("web-search")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |window: &Window, _, url| {
                    if let Some(url) = url.and_then(|url| url.str())
                        && let Some(item) = this.hero.item()
                    {
                        let name = glib::Uri::escape_string(&item.game().name, None, true);
                        gtk::UriLauncher::new(&format!("{url}{name}")).launch(
                            Some(window),
                            gio::Cancellable::NONE,
                            |_| {},
                        );
                    }
                }
            ))
            .build();
        self.window.add_action_entries([
            sort,
            layout,
            web_search,
            on_game("launch", Self::launch),
            on_game("select", |this, item| {
                this.games.select_game(item);
            }),
            on_game("edit", Self::edit),
            on_game("hide", Self::toggle_hidden),
            on_game("remove", Self::remove),
            on_game("favorite", Self::toggle_favorite),
            on_game("collections", |this, item| {
                this.choose_collections(item);
            }),
            on_game("background", |this, item| {
                this.choose_image(item, Kind::Background);
            }),
            on_game("cover", |this, item| {
                this.choose_image(item, Kind::Cover);
            }),
            on_game("proton", |this, item| match launcher_of(item) {
                Some((Launcher::Steam, _)) => {
                    this.choose_proton(item);
                }
                Some((Launcher::Heroic, _)) => this.show_proton_games(Some(&item.id())),
                None => {}
            }),
            on_game("open-client", Self::open_client),
            on_game("protondb", |this, item| {
                if let Some(rating) = this.ratings.get(&item.game()) {
                    this.show_protondb(item, &rating);
                }
            }),
            simple("add", |this| {
                this.add();
            }),
            simple("import", |this| this.import(false)),
            simple("edit-collection", |this| {
                this.edit_collection();
            }),
            simple("undo", |this| {
                let last = this.undo.borrow_mut().pop();
                if let Some((toast, undo)) = last {
                    toast.dismiss();
                    this.take_back(undo);
                }
            }),
            simple("search", |this| {
                if this.in_other_page() {
                    this.back_to_library();
                }
                this.set_searching(!this.top.is_searching());
            }),
            simple("focus-games", |this| this.focus_games_if_lost()),
            simple("back-to-library", |this| this.back_to_library()),
            simple("go-back", |this| this.leave_page()),
            simple("proton-games", |this| this.show_proton_games(None)),
            simple("proton-versions", Self::show_proton_versions),
            simple("refresh-proton", Self::refresh_proton_versions),
            simple("show-hidden", Self::show_hidden),
            simple("check-updates", |this| this.check_updates(false)),
            simple("preferences", |this| {
                this.preferences();
            }),
            simple("quit", |this| {
                // Not from inside the action of a widget that goes away with the window
                let window = this.window.clone();
                glib::idle_add_local_once(move || window.close());
            }),
            simple("about", |this| about_dialog().present(Some(&this.window))),
        ]);
        for (action, keys) in [
            ("win.search", &["<primary>f"][..]),
            ("win.add", &["<primary>n"]),
            ("win.import", &["<primary>i"]),
            ("win.show-hidden", &["<primary>h"]),
            ("win.preferences", &["<primary>comma"]),
            ("window.close", &["<primary>w", "<primary>q"]),
        ] {
            app.set_accels_for_action(action, keys);
        }
    }

    pub fn find(&self, id: &str) -> Option<GameItem> {
        self.all
            .iter::<GameItem>()
            .flatten()
            .find(|item| item.game().game_id == id)
    }

    // Changing games

    /// Save a game and show the change everywhere. Nothing changes if it can't be saved.
    pub(super) fn update(&self, item: &GameItem, game: Game) -> bool {
        if !self.save(&game) {
            return false;
        }
        item.set_game(game);
        if let Some(position) = self.all.find(item) {
            let (current, place) = (self.games.current(), self.games.position());
            // Replacing the item is what makes the models sort and filter it again
            self.all.splice(position, 1, std::slice::from_ref(item));
            // It is still the one that was chosen, or the one that took its place is
            if !current.is_some_and(|current| self.games.select_game(&current)) {
                let last = self.games.shown.n_items().saturating_sub(1);
                self.games.select(place.min(last));
            }
        }
        self.update_tabs();
        true
    }

    fn save(&self, game: &Game) -> bool {
        match self.library.save(game) {
            Ok(()) => true,
            Err(error) => {
                self.toast(&format!("Couldn't save {}: {error}", game.name));
                false
            }
        }
    }

    /// Launch a game by its id, from outside of the window.
    pub fn launch_id(self: &Rc<Self>, id: &str) {
        if let Some(item) = self.find(id) {
            self.launch(&item);
        }
    }

    /// Show the library with this search.
    pub fn search_for(self: &Rc<Self>, text: &str) {
        self.set_searching(true);
        self.top.search.set_text(text);
    }

    pub(super) fn launch(self: &Rc<Self>, item: &GameItem) {
        let mut game = item.game().clone();
        if let Err(error) = launch::play(&game, self.library.root()) {
            self.toast(&format!("Couldn't launch {}: {error}", game.name));
            return;
        }
        self.toast(&format!("{} launched", game.name));
        game.last_played = now();
        self.update(item, game);
        if self.settings.borrow().exit_after_launch {
            // Not from inside the action of a widget that goes away with the window
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = window)]
                self.window,
                move || window.close()
            ));
        }
    }

    fn open_client(self: &Rc<Self>, item: &GameItem) {
        let game = item.game();
        let Some(command) = client_command(&game) else {
            return;
        };
        let name = badge(&game).map_or("", |badge| badge.client.name);
        match launch::run(&command, &glib::home_dir()) {
            Ok(()) => self.toast(&format!("Opening {name}…")),
            Err(error) => self.toast(&format!("Couldn't open {name}: {error}")),
        }
    }

    fn toggle_hidden(self: &Rc<Self>, item: &GameItem) {
        if self.set_hidden(item) {
            let game = item.game();
            let done = if game.hidden { "hidden" } else { "unhidden" };
            self.toast_undo(
                &format!("{} {done}", game.name),
                Undo::Hide(game.game_id.clone()),
            );
        }
    }

    fn set_hidden(&self, item: &GameItem) -> bool {
        let mut game = item.game().clone();
        game.hidden = !game.hidden;
        self.update(item, game)
    }

    pub(super) fn remove(self: &Rc<Self>, item: &GameItem) {
        let name = item.game().name.clone();
        let removed = self.take_out(&HashSet::from([item.id()]), false);
        if !removed.is_empty() {
            self.toast_undo(&format!("{name} removed"), Undo::Remove(removed));
        }
    }

    fn remove_all(self: &Rc<Self>) {
        let ids = self
            .all
            .iter::<GameItem>()
            .flatten()
            .map(|item| item.id())
            .collect();
        let removed = self.take_out(&ids, false);
        if !removed.is_empty() {
            self.toast_undo("All games removed", Undo::Remove(removed));
        }
    }

    /// Remove games from the library. Their files stay, marked as removed, so that it can be
    /// undone. `missing` ones come back when an import finds them again.
    pub(super) fn take_out(&self, ids: &HashSet<String>, missing: bool) -> Vec<Game> {
        let mut removed = Vec::new();
        let place = self.games.position();
        for position in (0..self.all.n_items()).rev() {
            let Some(item) = self.all.item(position).and_downcast::<GameItem>() else {
                continue;
            };
            if !ids.contains(&item.game().game_id) {
                continue;
            }
            let game = Game {
                removed: true,
                missing,
                ..item.game().clone()
            };
            if self.save(&game) {
                self.all.remove(position);
                removed.push(game);
            }
        }
        self.update_tabs();
        if !removed.is_empty() {
            let last = self.games.shown.n_items().saturating_sub(1);
            self.games.select(place.min(last));
        }
        removed
    }

    /// Return removed games to the library, and how many could be saved.
    fn put_back(&self, games: Vec<Game>) -> usize {
        let items: Vec<_> = games
            .into_iter()
            .filter_map(|game| {
                let game = Game {
                    removed: false,
                    missing: false,
                    ..game
                };
                self.save(&game).then(|| {
                    let minutes = self.playtime.borrow().get(&game.game_id).copied();
                    let item = GameItem::new(game);
                    item.set_playtime(minutes.unwrap_or(0));
                    item
                })
            })
            .collect();
        self.all.extend_from_slice(&items);
        self.update_tabs();
        items.len()
    }

    fn take_back(self: &Rc<Self>, undo: Undo) {
        match undo {
            Undo::Hide(id) => {
                if let Some(item) = self.find(&id) {
                    self.set_hidden(&item);
                }
            }
            Undo::Collections(before) => {
                for (id, collections) in before {
                    if let Some(item) = self.find(&id) {
                        let game = item.game().clone();
                        self.update(
                            &item,
                            Game {
                                collections,
                                ..game
                            },
                        );
                    }
                }
            }
            Undo::Remove(games) => {
                self.put_back(games);
            }
            Undo::Import { added, back, gone } => {
                self.take_out(&added, false);
                self.take_out(&back, true);
                self.put_back(gone);
            }
            Undo::LaunchOptions(id, before) => {
                self.write_launch_options(&id, before.as_deref());
            }
            Undo::Proton(id, before) => {
                self.write_proton(&id, before.as_deref());
                self.reload_proton_games();
            }
            Undo::HeroicProton(id, before) => {
                self.write_heroic(|root| heroic_proton::restore(root, &id, before));
                self.reload_proton_games();
            }
        }
    }

    // Importing

    /// Look for games in the other launchers. An automatic import only speaks when it changes
    /// something.
    fn import(self: &Rc<Self>, automatic: bool) {
        let Some(action) = self
            .window
            .lookup_action("import")
            .and_downcast::<gio::SimpleAction>()
        else {
            return;
        };
        if !action.is_enabled() {
            return;
        }
        action.set_enabled(false);
        if !automatic {
            self.toast("Looking for games…");
        }

        let settings = Rc::new(self.settings.borrow().import.clone());
        let date = now();
        let readers = Source::ALL.map(|source| {
            let (settings, places) = ((*settings).clone(), self.places.clone());
            gio::spawn_blocking(move || import::scan(source, &settings, &places, date))
        });
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut scans = Vec::new();
            for (source, reader) in Source::ALL.into_iter().zip(readers) {
                scans.push(reader.await.unwrap_or_else(|_| Scan {
                    problems: vec![format!("{}: unexpected error", source.id())],
                    ..Scan::default()
                }));
            }
            if let Some(this) = this.upgrade() {
                this.finish_import(scans, automatic, settings.remove_missing);
                action.set_enabled(true);
            }
        });
    }

    fn finish_import(self: &Rc<Self>, scans: Vec<Scan>, automatic: bool, remove_missing: bool) {
        let problems: Vec<_> = scans
            .iter()
            .flat_map(|scan| scan.problems.clone())
            .collect();
        let mut images: HashMap<_, _> = scans
            .iter()
            .flat_map(|scan| &scan.found)
            .filter_map(|found| Some((found.game.game_id.clone(), found.image.clone()?)))
            .collect();

        let Plan {
            add,
            back,
            gone,
            learn,
        } = import::plan(scans, self.library.load_all(), remove_missing);
        let ids = |games: &[Game]| -> HashSet<_> {
            games.iter().map(|game| game.game_id.clone()).collect()
        };
        let add: Vec<_> = add.into_iter().map(|found| found.game).collect();
        let (added, returned) = (ids(&add), ids(&back));
        let imported = self.put_back(add) + self.put_back(back);
        let gone = self.take_out(&ids(&gone), true);
        for game in learn {
            if let Some(item) = self.find(&game.game_id) {
                self.update(&item, game);
            }
        }
        self.complete_steam_games();
        self.refresh_playtime();
        // Asking for every cover that is missing would repeat the same questions each time
        let jobs: Vec<_> = self
            .all
            .iter::<GameItem>()
            .flatten()
            .map(|item| CoverJob {
                image: images.remove(&item.id()),
                item,
            })
            .filter(|job| job.image.is_some() || added.contains(&job.item.id()))
            .collect();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let (_, failure) = this.make_covers(jobs, false).await;
            if let Some(failure) = failure.filter(|_| !automatic) {
                this.explain_sgdb(&failure);
            }
        });

        let games = |count| if count == 1 { "game" } else { "games" };
        let summary = match (imported, gone.len()) {
            (0, 0) => None,
            (0, gone) => Some(format!("{gone} {} removed", games(gone))),
            (new, 0) => Some(format!("{new} {} imported", games(new))),
            (new, gone) => Some(format!("{new} {} imported, {gone} removed", games(new))),
        };
        match summary {
            Some(text) => {
                self.toast_undo(
                    &text,
                    Undo::Import {
                        added,
                        back: returned,
                        gone,
                    },
                );
            }
            None if !automatic => self.toast("No new games found"),
            None => {}
        }
        for problem in &problems {
            eprintln!("{problem}");
        }
        if !automatic && !problems.is_empty() {
            let alert = adw::AlertDialog::new(
                Some("Some Games Could Not Be Read"),
                Some(&format!(
                    "{}\n\nThe games you already had from there were not changed.",
                    problems.join("\n")
                )),
            );
            alert.add_response("close", "Close");
            alert.present(Some(&self.window));
        }
    }

    // Dialogs

    pub fn add(self: &Rc<Self>) -> Rc<Editor> {
        let editor = Editor::new(
            &self.covers,
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[upgrade_or]
                false,
                move |edit| {
                    let item = GameItem::new(Game::new(
                        this.library.new_id(),
                        "imported",
                        "",
                        String::new(),
                        now(),
                    ));
                    if !this.apply(&item, edit) {
                        return false;
                    }
                    this.all.append(&item);
                    this.update_tabs();
                    this.show_game(&item);
                    true
                }
            ),
        );
        editor.dialog.present(Some(&self.window));
        editor
    }

    fn edit(self: &Rc<Self>, item: &GameItem) {
        self.editor(item);
    }

    fn show_protondb(self: &Rc<Self>, item: &GameItem, rating: &Rating) {
        self.protondb_page.load(item, rating);
        self.pages.set_visible_child_name("protondb");
        self.protondb_page.grab_focus();
        self.update_hints();
    }

    /// Returns whether they were open.
    fn close_preferences(&self) -> bool {
        self.preferences_place.set_child(gtk::Widget::NONE);
        self.preferences_panel.set_child(gtk::Widget::NONE);
        self.preferences_panel.set_visible(false);
        self.open_preferences.take().is_some()
    }

    /// From the versions to the games, when they were opened there.
    pub(super) fn leave_page(self: &Rc<Self>) {
        let preferences = self.open_preferences.borrow().clone();
        if preferences.is_some_and(|preferences| preferences.leave_removed()) {
            return;
        }
        // The panel, over a page that is not the library
        let page = self.pages.visible_child_name();
        if !matches!(page.as_deref(), Some("library" | "preferences")) && self.close_preferences() {
            self.pages.child_focus(gtk::DirectionType::TabForward);
            self.update_hints();
            return;
        }
        let is_in_versions = self.pages.visible_child_name().as_deref() == Some("proton");
        let is_in_games = self.pages.visible_child_name().as_deref() == Some("proton-games");
        let version = self.proton_games.only_id().filter(|_| is_in_games);
        if version.is_some() {
            // Where it was opened, which goes on to where it was opened from
            let from_games = self.proton_page.from_games.get();
            self.show_proton_versions();
            self.proton_page.from_games.set(from_games);
            self.proton_page.wanted.replace(version);
        } else if is_in_versions && self.proton_page.from_games.get() {
            self.show_proton_games(None);
            self.proton_games.manage.grab_focus();
        } else {
            self.back_to_library();
        }
    }

    pub(super) fn back_to_library(self: &Rc<Self>) {
        self.pages.set_visible_child_name("library");
        self.close_preferences();
        self.games.grab_focus();
        self.update_hints();
    }

    pub fn editor(self: &Rc<Self>, item: &GameItem) -> Rc<Editor> {
        let editor = Editor::new(
            &self.covers,
            Some(&item.game()),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                item,
                #[upgrade_or]
                false,
                move |edit| this.apply(&item, edit)
            ),
        );
        editor.dialog.present(Some(&self.window));
        editor
    }

    fn apply(&self, item: &GameItem, edit: Edit) -> bool {
        let mut game = item.game().clone();
        game.name = edit.name;
        game.developer = edit.developer;
        game.executable = edit.executable;
        let id = game.game_id.clone();
        // The cover first: `update` shows the game again, with the new one
        let cover = match edit.cover {
            CoverChange::Keep => Ok(()),
            CoverChange::Remove => {
                (game.no_cover, game.own_cover) = (true, false);
                self.covers.install(&id, None)
            }
            CoverChange::Replace(cover) => {
                (game.no_cover, game.own_cover) = (false, true);
                self.covers.install(&id, Some(cover))
            }
        };
        if let Err(error) = cover {
            self.toast(&format!(
                "Couldn't save the cover of {}: {error}",
                game.name
            ));
        }
        self.update(item, game)
    }

    /// The games the user removed, by name.
    pub fn removed_games(&self) -> Vec<Game> {
        let mut games = self.library.load_all();
        games.retain(|game| game.removed && !game.missing && !game.blacklisted);
        games.sort_by_key(|game| game.name.to_lowercase());
        games
    }

    pub fn restore(&self, game: Game) -> bool {
        self.put_back(vec![game]) == 1
    }

    /// Open the preferences, which are made again each time.
    pub fn preferences(self: &Rc<Self>) -> Rc<Preferences> {
        if let Some(preferences) = &*self.open_preferences.borrow() {
            return preferences.clone();
        }
        let settings = self.settings.borrow().clone();
        let import = ImportPage::new(
            settings.import.clone(),
            self.places.clone(),
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |import| {
                    this.settings.borrow_mut().import = import;
                    this.save_settings();
                }
            ),
        );
        let preferences = Rc::new(Preferences::new(import, self.online_page()));
        let removed = &preferences.import.removed;
        removed.connect_activated(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            preferences,
            move |_| {
                let restore = glib::clone!(
                    #[weak]
                    this,
                    #[upgrade_or]
                    false,
                    move |game| this.restore(game)
                );
                preferences.show_removed(this.removed_games(), restore);
            }
        ));
        preferences
            .exit_after_launch
            .set_active(settings.exit_after_launch);
        preferences
            .cover_launches_game
            .set_active(settings.cover_launches_game);
        preferences
            .exit_after_launch
            .connect_active_notify(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |row| {
                    this.settings.borrow_mut().exit_after_launch = row.is_active();
                    this.save_settings();
                }
            ));
        preferences
            .cover_launches_game
            .connect_active_notify(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |row| {
                    this.settings.borrow_mut().cover_launches_game = row.is_active();
                    this.save_settings();
                    this.games.set_click_launches(row.is_active());
                }
            ));
        let row = &preferences.layout;
        row.set_selected(settings.layout as u32);
        row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| this.set_layout(Layout::ALL[row.selected() as usize % 3].0)
        ));
        let row = &preferences.check_updates;
        row.set_active(settings.check_updates);
        row.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                this.settings.borrow_mut().check_updates = row.is_active();
                this.save_settings();
            }
        ));
        preferences.check_now.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.check_updates(false)
        ));
        const MODES: [HintMode; 3] = [HintMode::Auto, HintMode::Always, HintMode::Never];
        const STYLES: [HintStyle; 3] = [HintStyle::Auto, HintStyle::Xbox, HintStyle::Playstation];
        let position = |found: Option<usize>| found.unwrap_or_default() as u32;
        let row = &preferences.hint_mode;
        row.set_selected(position(
            MODES.iter().position(|mode| *mode == settings.hint_mode),
        ));
        row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                this.settings.borrow_mut().hint_mode = MODES[row.selected() as usize % 3];
                this.save_settings();
                this.update_hints();
            }
        ));
        let row = &preferences.hint_style;
        row.set_selected(position(
            STYLES
                .iter()
                .position(|style| *style == settings.hint_style),
        ));
        row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                this.settings.borrow_mut().hint_style = STYLES[row.selected() as usize % 3];
                this.save_settings();
                this.update_hints();
            }
        ));
        preferences.remove_all.connect_activated(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.back_to_library();
                this.remove_all();
            }
        ));
        let row = &preferences.menu;
        row.set_selected(settings.main_menu as u32);
        row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                this.settings.borrow_mut().main_menu = match row.selected() {
                    1 => MainMenu::Compact,
                    _ => MainMenu::Panel,
                };
                this.save_settings();
            }
        ));
        let row = &preferences.place;
        row.set_selected(settings.preferences as u32);
        row.connect_selected_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            preferences,
            move |row| {
                let place = match row.selected() {
                    1 => PreferencesPlace::Panel,
                    _ => PreferencesPlace::Page,
                };
                this.settings.borrow_mut().preferences = place;
                this.save_settings();
                // Not while its list of choices closes
                glib::idle_add_local_once(move || {
                    if this.close_preferences() {
                        this.place_preferences(&preferences);
                        preferences.place.grab_focus();
                    }
                });
            }
        ));
        self.place_preferences(&preferences);
        preferences.grab_focus();
        self.update_hints();
        preferences
    }

    fn place_preferences(&self, preferences: &Rc<Preferences>) {
        let place = self.settings.borrow().preferences;
        let is_page = self.pages.visible_child_name().as_deref() == Some("preferences");
        if place == PreferencesPlace::Panel {
            if is_page {
                self.pages.set_visible_child_name("library");
            }
            self.preferences_panel.set_child(Some(&preferences.widget));
            self.preferences_panel.set_visible(true);
        } else {
            self.preferences_place.set_child(Some(&preferences.widget));
        }
        self.open_preferences.replace(Some(preferences.clone()));
        if place == PreferencesPlace::Page {
            self.pages.set_visible_child_name("preferences");
        }
    }

    // Keeping the window up to date

    fn set_sort(&self, mode: SortMode) {
        let focus = self.menu_focus();
        self.sort.set(mode);
        self.sorter.changed(gtk::SorterChange::Different);
        self.games.select(0);
        self.settings.borrow_mut().sort = mode.id().into();
        self.save_settings();
        if let Some(focus) = focus {
            focus.grab_focus();
        }
    }

    pub(super) fn update_tabs(&self) {
        let items: Vec<_> = self.all.iter::<GameItem>().flatten().collect();
        self.top.tabs.update(items.iter().map(|item| item.game()));
    }

    /// Ask the launchers again how long their games were played.
    pub fn refresh_playtime(self: &Rc<Self>) {
        if self.reading_playtime.replace(true) {
            return;
        }
        let root = self.library.root().to_owned();
        let settings = self.settings.borrow().import.clone();
        let places = self.places.clone();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || playtime::read(&root, &settings, &places)).await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.reading_playtime.set(false);
            this.playtime.replace(read.unwrap_or_default());
            let items: Vec<_> = this.all.iter::<GameItem>().flatten().collect();
            let mut changed = false;
            for item in items {
                let minutes = this.playtime.borrow().get(&item.id()).copied();
                changed |= item.set_playtime(minutes.unwrap_or(0));
            }
            if changed && this.sort.get() == SortMode::MostPlayed {
                this.sorter.changed(gtk::SorterChange::Different);
            }
        });
    }

    pub(super) fn toast(&self, text: &str) {
        self.show_toast(toast(text));
    }

    /// The last thing that happened replaces what is shown, it does not wait
    /// in a queue. What it replaces can still be undone with Ctrl+Z.
    pub(super) fn show_toast(&self, toast: adw::Toast) {
        if let Some(old) = self.last_toast.replace(Some(toast.clone())) {
            old.dismiss();
        }
        self.toasts.add_toast(toast);
    }

    pub(super) fn toast_undo(self: &Rc<Self>, text: &str, undo: Undo) {
        let toast = toast(text);
        toast.set_button_label(Some("Undo"));
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |toast| {
                let mut list = this.undo.borrow_mut();
                let position = list.iter().position(|(known, _)| known == toast);
                let undo = position.map(|position| list.remove(position));
                drop(list);
                if let Some((_, undo)) = undo {
                    this.take_back(undo);
                }
            }
        ));
        self.undo.borrow_mut().push((toast.clone(), undo));
        self.show_toast(toast);
    }

    pub(super) fn save_settings(&self) {
        let mut settings = self.settings.borrow_mut();
        (settings.width, settings.height) = self.window.default_size();
        settings.maximized = self.window.is_maximized();
        if let Err(error) = settings.save() {
            eprintln!("Couldn't save the settings: {error}");
        }
    }
}

fn toast(text: &str) -> adw::Toast {
    adw::Toast::builder().title(text).use_markup(false).build()
}

fn add_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Add Game"), Some("win.add"));
    menu.append(Some("Import"), Some("win.import"));
    menu
}

fn about_dialog() -> adw::AboutDialog {
    let about = adw::AboutDialog::builder()
        .application_name("Lambda")
        .application_icon(APP_ID)
        .version(VERSION)
        .developers(["Nergalzin https://github.com/nergalzin"])
        .copyright("© 2026 Nergalzin, © 2022-2024 kramo and the Cartridges contributors")
        .license_type(gtk::License::Gpl30)
        .build();
    about.add_acknowledgement_section(
        Some("Based on"),
        &["Cartridges and its icon, by kramo and contributors https://apps.gnome.org/Cartridges/"],
    );
    about
}
