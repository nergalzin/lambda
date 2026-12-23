//! The main window: it owns the games and everything that changes them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::covers::Covers;
use crate::dates::now;
use crate::game::Game;
use crate::import::{self, Places, Plan, Scan, Source};
use crate::library::Library;
use crate::online::Services;
use crate::online::protondb::Ratings;
use crate::platform::{badge, client_command};
use crate::playtime;
use crate::query::SortMode;
use crate::settings::{HintMode, HintStyle, Settings};
use crate::ui::banner::Banner;
use crate::ui::controller::Controller;
use crate::ui::details::Details;
use crate::ui::editor::{CoverChange, Edit, Editor};
use crate::ui::hints::HintBar;
use crate::ui::import_page::ImportPage;
use crate::ui::item::GameItem;
use crate::ui::online::CoverJob;
use crate::ui::preferences::Preferences;
use crate::ui::rail::Rail;
use crate::ui::shelf::{Shelf, sorted};
use crate::ui::sidebar::{Shown, Sidebar};
use crate::{APP_ID, launch};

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
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub navigation: adw::NavigationView,
    pub split: adw::OverlaySplitView,
    pub sidebar: Rc<Sidebar>,
    pub shelf: Rc<Shelf>,
    pub hidden_shelf: Rc<Shelf>,
    pub details: Rc<Details>,
    pub covers: Rc<Covers>,
    pub library: Library,
    pub banner: Rc<Banner>,
    pub rail: Rail,
    /// The banner and the row of recent games
    pub home: gtk::Revealer,
    pub rail_revealer: gtk::Revealer,
    pub hint_bar: HintBar,
    pub(super) controller: Controller,
    pub(super) home_queued: Cell<bool>,
    /// The game that will be in the banner in a moment
    pub(super) pointed: RefCell<Option<GameItem>>,
    pub(super) library_page: adw::NavigationPage,
    pub(super) hidden_page: adw::NavigationPage,
    edit_collection: gtk::Button,
    toasts: adw::ToastOverlay,
    last_toast: RefCell<Option<adw::Toast>>,
    pub(super) games: gio::ListStore,
    sorter: gtk::CustomSorter,
    sort: Rc<Cell<SortMode>>,
    /// What was chosen in the sidebar
    chosen: Rc<RefCell<Shown>>,
    /// The minutes each game was played
    playtime: RefCell<HashMap<String, u64>>,
    reading_playtime: Cell<bool>,
    /// What can be undone, the last one at the end, each with its toast
    undo: RefCell<Vec<(adw::Toast, Undo)>>,
    pub(super) settings: RefCell<Settings>,
    places: Places,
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
        let games = gio::ListStore::new::<GameItem>();
        games.extend_from_slice(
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
        let sorted = sorted(&games, &sorter);
        let chosen = Rc::new(RefCell::new(Shown::All));

        let import = gtk::Button::builder()
            .label("Import")
            .halign(gtk::Align::Center)
            .action_name("win.import")
            .css_classes(["pill", "suggested-action"])
            .build();
        let shelf = Shelf::new(
            "library",
            &sorted,
            &covers,
            &ratings,
            glib::clone!(
                #[strong]
                chosen,
                move |item| {
                    let game = item.game();
                    !game.hidden && chosen.borrow().has(&game)
                }
            ),
            &adw::StatusPage::builder()
                .icon_name("applications-games-symbolic")
                .title("No Games")
                .description("Import them from your launchers, or add them with the + button")
                .child(&import)
                .build(),
        );
        let hidden_shelf = Shelf::new(
            "hidden",
            &sorted,
            &covers,
            &ratings,
            |item| item.game().hidden,
            &adw::StatusPage::builder()
                .icon_name("view-conceal-symbolic")
                .title("No Hidden Games")
                .description("Games you hide will appear here")
                .build(),
        );
        for shelf in [&shelf, &hidden_shelf] {
            shelf.set_click_launches(settings.cover_launches_game);
        }

        let sidebar = Sidebar::new();
        let split = adw::OverlaySplitView::builder()
            .sidebar(&sidebar.page)
            .content(&shelf.view)
            .sidebar_width_fraction(0.2)
            .show_sidebar(settings.show_sidebar)
            // Or it would open by itself when a narrow window gets wide
            .pin_sidebar(true)
            .build();
        let show_sidebar = gtk::Button::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text("Toggle Sidebar")
            .action_name("win.sidebar")
            .build();
        split
            .bind_property("show-sidebar", &show_sidebar, "visible")
            .invert_boolean()
            .sync_create()
            .build();
        shelf.header.pack_start(&show_sidebar);
        shelf.header.pack_start(
            &gtk::MenuButton::builder()
                .icon_name("list-add-symbolic")
                .tooltip_text("Add Games")
                .menu_model(&add_menu())
                .build(),
        );

        let edit_collection = gtk::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text("Edit Collection")
            .action_name("win.edit-collection")
            .visible(false)
            .build();
        shelf.header.pack_start(&edit_collection);

        let library_page = adw::NavigationPage::new(&split, "All Games");
        let hidden_page = adw::NavigationPage::new(&hidden_shelf.view, "Hidden Games");
        let navigation = adw::NavigationView::new();
        navigation.add(&library_page);
        let toasts = adw::ToastOverlay::new();
        toasts.set_vexpand(true);
        toasts.set_child(Some(&navigation));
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
            .height_request(300)
            .content(&content)
            .build();
        let rail = Rail::new(&covers);
        let rail_revealer = gtk::Revealer::builder().child(&rail.widget).build();
        // Hidden by the breakpoints, whatever the revealer says
        let rail_room = adw::Bin::builder().child(&rail_revealer).build();
        let short = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxHeight,
            820.0,
            adw::LengthUnit::Px,
        ));
        short.add_setter(&rail_room, "visible", Some(&false.to_value()));
        window.add_breakpoint(short);
        // Only the last breakpoint that fits applies, so this one serves every page
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            600.0,
            adw::LengthUnit::Px,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        narrow.add_setter(&rail_room, "visible", Some(&false.to_value()));
        let details = Details::new(&narrow, &ratings);
        let banner = Banner::new(&covers, &ratings, &narrow);
        let above = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        above.append(&banner.widget);
        above.append(&rail_room);
        let home = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::None)
            .child(&above)
            .build();
        shelf.top.append(&home);
        window.add_breakpoint(narrow);

        let this = Rc::new(Self {
            window,
            navigation,
            split,
            sidebar,
            shelf,
            hidden_shelf,
            details,
            covers,
            library,
            banner,
            rail,
            home,
            rail_revealer,
            hint_bar,
            controller: Controller::default(),
            home_queued: Cell::default(),
            pointed: RefCell::default(),
            library_page,
            hidden_page,
            edit_collection,
            toasts,
            last_toast: RefCell::default(),
            games,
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
        this.update_sidebar();
        this.connect_home();
        this.connect_controller();
        this
    }

    pub fn present(self: &Rc<Self>) {
        self.window.present();
        self.shelf.grid.grab_focus();
        self.refresh_playtime();
        if self.settings.borrow().import.automatic {
            self.import(true);
        }
    }

    fn connect(self: &Rc<Self>) {
        self.sidebar.connect_selected(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |chosen| {
                this.library_page.set_title(chosen.title());
                this.edit_collection
                    .set_visible(matches!(chosen, Shown::Collection(_)));
                this.chosen.replace(chosen);
                this.shelf.refilter();
                if this.split.is_collapsed() {
                    this.split.set_show_sidebar(false);
                }
            }
        ));

        self.split.connect_collapsed_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |split| {
                let wanted = this.settings.borrow().show_sidebar;
                split.set_show_sidebar(wanted && !split.is_collapsed());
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
        self.navigation.add_controller(undo);

        // The one strong reference: the window owns its state until it closes
        let this = RefCell::new(Some(self.clone()));
        self.window.connect_close_request(move |_| {
            if let Some(this) = this.take() {
                this.save_settings();
                this.ratings.save();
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
        // Its parameter is the address the name of the game is added to
        let web_search = gio::ActionEntry::builder("web-search")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |window: &Window, _, url| {
                    if let Some(url) = url.and_then(|url| url.str())
                        && let Some(item) = this.details.item()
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
            web_search,
            on_game("launch", Self::launch),
            on_game("details", Self::show_details),
            on_game("edit", Self::edit),
            on_game("hide", Self::toggle_hidden),
            on_game("remove", Self::remove),
            on_game("favorite", Self::toggle_favorite),
            on_game("collections", |this, item| {
                this.choose_collections(item);
            }),
            on_game("open-client", Self::open_client),
            on_game("point-at", |this, item| {
                if !this.controller.was_just_used() {
                    this.point_at(item);
                }
            }),
            on_game("protondb", |this, item| {
                if let Some(rating) = this.ratings.get(&item.game()) {
                    gtk::UriLauncher::new(&rating.url()).launch(
                        Some(&this.window),
                        gio::Cancellable::NONE,
                        |_| {},
                    );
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
                if let Some(shelf) = this.visible_shelf() {
                    shelf.toggle_search();
                }
            }),
            simple("sidebar", |this| {
                let shown = !this.split.shows_sidebar();
                this.split.set_show_sidebar(shown);
                // In a narrow window it is open just to choose something
                if !this.split.is_collapsed() {
                    this.settings.borrow_mut().show_sidebar = shown;
                }
            }),
            simple("show-hidden", |this| {
                if this.shows(&this.library_page) {
                    this.navigation.push(&this.hidden_page);
                    this.hidden_shelf.grid.grab_focus();
                }
            }),
            simple("preferences", |this| {
                this.preferences();
            }),
            simple("about", |this| about_dialog().present(Some(&this.window))),
        ]);
        for (action, keys) in [
            ("win.search", &["<primary>f"][..]),
            ("win.add", &["<primary>n"]),
            ("win.import", &["<primary>i"]),
            ("win.sidebar", &["F9"]),
            ("win.show-hidden", &["<primary>h"]),
            ("win.preferences", &["<primary>comma"]),
            ("window.close", &["<primary>w", "<primary>q"]),
        ] {
            app.set_accels_for_action(action, keys);
        }
    }

    pub(super) fn shows(&self, page: &adw::NavigationPage) -> bool {
        self.navigation.visible_page().as_ref() == Some(page)
    }

    pub(super) fn visible_shelf(&self) -> Option<&Rc<Shelf>> {
        if self.shows(&self.library_page) {
            Some(&self.shelf)
        } else if self.shows(&self.hidden_page) {
            Some(&self.hidden_shelf)
        } else {
            None
        }
    }

    pub fn find(&self, id: &str) -> Option<GameItem> {
        self.games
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
        if let Some(position) = self.games.find(item) {
            // Replacing the item is what makes the models sort and filter it again
            self.games.splice(position, 1, std::slice::from_ref(item));
        }
        self.update_sidebar();
        if self.details.item().as_ref() == Some(item) {
            self.details.show(item, &self.covers);
        }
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
    pub fn search_for(&self, text: &str) {
        if !self.shows(&self.library_page) {
            self.navigation.pop_to_page(&self.library_page);
        }
        self.shelf.search_bar.set_search_mode(true);
        self.shelf.search.set_text(text);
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

    fn show_details(self: &Rc<Self>, item: &GameItem) {
        self.details.show(item, &self.covers);
        if !self.shows(&self.details.page) {
            self.navigation.push(&self.details.page);
        }
        self.details.play.grab_focus();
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
            self.leave_details();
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

    fn remove(self: &Rc<Self>, item: &GameItem) {
        let name = item.game().name.clone();
        let removed = self.take_out(&HashSet::from([item.id()]), false);
        if !removed.is_empty() {
            self.toast_undo(&format!("{name} removed"), Undo::Remove(removed));
        }
    }

    fn remove_all(self: &Rc<Self>) {
        let ids = self
            .games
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
        for position in (0..self.games.n_items()).rev() {
            let Some(item) = self.games.item(position).and_downcast::<GameItem>() else {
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
                self.games.remove(position);
                removed.push(game);
            }
        }
        self.update_sidebar();
        if self
            .details
            .item()
            .is_some_and(|item| ids.contains(&item.game().game_id))
        {
            self.leave_details();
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
        self.games.extend_from_slice(&items);
        self.update_sidebar();
        items.len()
    }

    fn take_back(&self, undo: Undo) {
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
            .games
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
                    this.games.append(&item);
                    this.update_sidebar();
                    if this.sidebar.selected() != Shown::All {
                        this.sidebar.select(&Shown::Source("imported".into()));
                    }
                    this.show_details(&item);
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

    pub fn preferences(self: &Rc<Self>) -> Rc<Preferences> {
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
        // The dialog owns its state until it closes
        let owner = RefCell::new(Some(preferences.clone()));
        preferences.dialog.connect_closed(move |_| {
            owner.take();
        });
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
                    for shelf in [&this.shelf, &this.hidden_shelf] {
                        shelf.set_click_launches(row.is_active());
                    }
                }
            ));
        let row = &preferences.show_continue_playing;
        row.set_active(settings.show_continue_playing);
        row.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| {
                this.settings.borrow_mut().show_continue_playing = row.is_active();
                this.save_settings();
                this.refresh_home();
            }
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
            #[weak(rename_to = dialog)]
            preferences.dialog,
            move |_| {
                // The toast with the undo button is in the window
                dialog.close();
                this.remove_all();
            }
        ));
        preferences.dialog.present(Some(&self.window));
        preferences
    }

    // Keeping the window up to date

    fn set_sort(&self, mode: SortMode) {
        self.sort.set(mode);
        self.sorter.changed(gtk::SorterChange::Different);
        self.shelf.scroll_to_top();
        self.hidden_shelf.scroll_to_top();
        self.settings.borrow_mut().sort = mode.id().into();
        self.save_settings();
    }

    fn update_sidebar(&self) {
        let items: Vec<_> = self.games.iter::<GameItem>().flatten().collect();
        let games = items.iter().map(|item| item.game());
        self.sidebar.update(games.filter(|game| !game.hidden));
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
            let items: Vec<_> = this.games.iter::<GameItem>().flatten().collect();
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

    fn leave_details(&self) {
        if self.shows(&self.details.page) {
            self.navigation.pop();
        }
    }

    pub(super) fn toast(&self, text: &str) {
        self.show_toast(toast(text));
    }

    /// The last thing that happened replaces what is shown, it does not wait
    /// in a queue. What it replaces can still be undone with Ctrl+Z.
    fn show_toast(&self, toast: adw::Toast) {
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

pub(super) fn main_menu() -> gio::Menu {
    let sort = gio::Menu::new();
    for (_, id, label) in SortMode::ALL {
        sort.append(Some(label), Some(&format!("win.sort::{id}")));
    }
    let library = gio::Menu::new();
    library.append_submenu(Some("Sort"), &sort);
    library.append(Some("Show Hidden"), Some("win.show-hidden"));
    let app = gio::Menu::new();
    app.append(Some("Preferences"), Some("win.preferences"));
    app.append(Some("About Lambda"), Some("win.about"));

    let menu = gio::Menu::new();
    menu.append_section(None, &library);
    menu.append_section(None, &app);
    menu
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
        .version(env!("CARGO_PKG_VERSION"))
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
