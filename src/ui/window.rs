//! The main window: it owns the games and everything that changes them.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::covers::Covers;
use crate::game::Game;
use crate::import::{self, Image, Places, Plan, Scan, Source};
use crate::library::Library;
use crate::platform::{badge, base_source, client_command};
use crate::query::SortMode;
use crate::settings::Settings;
use crate::ui::details::Details;
use crate::ui::editor::{CoverChange, Edit, Editor};
use crate::ui::import_page::ImportPage;
use crate::ui::item::GameItem;
use crate::ui::preferences::Preferences;
use crate::ui::shelf::{Shelf, sorted};
use crate::ui::sidebar::Sidebar;
use crate::{APP_ID, launch};

/// Something Ctrl+Z or the button of a toast can take back.
enum Undo {
    /// The game was hidden or shown
    Hide(String),
    Remove(Vec<Game>),
    Import {
        added: HashSet<String>,
        /// Games that had been missing
        back: HashSet<String>,
        gone: Vec<Game>,
    },
}

/// How many covers an import makes at the same time.
const COVER_WORKERS: usize = 4;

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
    library_page: adw::NavigationPage,
    hidden_page: adw::NavigationPage,
    toasts: adw::ToastOverlay,
    last_toast: RefCell<Option<adw::Toast>>,
    games: gio::ListStore,
    sorter: gtk::CustomSorter,
    sort: Rc<Cell<SortMode>>,
    /// The source chosen in the sidebar, `None` for all
    source: Rc<RefCell<Option<String>>>,
    /// What can be undone, the last one at the end, each with its toast
    undo: RefCell<Vec<(adw::Toast, Undo)>>,
    settings: RefCell<Settings>,
    places: Places,
}

impl MainWindow {
    pub fn new(
        app: &adw::Application,
        library: Library,
        settings: Settings,
        places: Places,
    ) -> Rc<Self> {
        super::load_resources();

        let covers = Rc::new(Covers::new(library.covers_dir()));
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
        let source = Rc::new(RefCell::new(None::<String>));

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
            glib::clone!(
                #[strong]
                source,
                move |item| {
                    let game = item.game();
                    let wanted = source.borrow();
                    !game.hidden
                        && wanted
                            .as_ref()
                            .is_none_or(|wanted| wanted == base_source(&game.source))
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

        let library_page = adw::NavigationPage::new(&split, "All Games");
        let hidden_page = adw::NavigationPage::new(&hidden_shelf.view, "Hidden Games");
        let navigation = adw::NavigationView::new();
        navigation.add(&library_page);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&navigation));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Lambda")
            .default_width(settings.width)
            .default_height(settings.height)
            .maximized(settings.maximized)
            .width_request(360)
            .height_request(300)
            .content(&toasts)
            .build();
        // Only one breakpoint applies at a time, so this one serves every page
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            600.0,
            adw::LengthUnit::Px,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        let details = Details::new(&narrow);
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
            library_page,
            hidden_page,
            toasts,
            last_toast: RefCell::default(),
            games,
            sorter,
            sort,
            source,
            undo: RefCell::default(),
            settings: RefCell::new(settings),
            places,
        });
        this.connect();
        this.add_actions(app);
        this.update_sidebar();
        this
    }

    pub fn present(self: &Rc<Self>) {
        self.window.present();
        self.shelf.grid.grab_focus();
        if self.settings.borrow().import.automatic {
            self.import(true);
        }
    }

    fn connect(self: &Rc<Self>) {
        self.sidebar.connect_selected(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |source| {
                let title = source.map_or("All Games", crate::platform::source_name);
                this.library_page.set_title(title);
                this.source.replace(source.map(str::to_owned));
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
            on_game("open-client", Self::open_client),
            simple("add", |this| {
                this.add();
            }),
            simple("import", |this| this.import(false)),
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

    fn shows(&self, page: &adw::NavigationPage) -> bool {
        self.navigation.visible_page().as_ref() == Some(page)
    }

    fn visible_shelf(&self) -> Option<&Rc<Shelf>> {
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
    fn update(&self, item: &GameItem, game: Game) -> bool {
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

    fn launch(self: &Rc<Self>, item: &GameItem) {
        let mut game = item.game().clone();
        if let Err(error) = launch::run(&game.executable, &glib::home_dir()) {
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
    fn take_out(&self, ids: &HashSet<String>, missing: bool) -> Vec<Game> {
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
                self.save(&game).then(|| GameItem::new(game))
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
        let images: Vec<_> = scans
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
        self.make_covers(images);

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

    /// Make the covers of the games that have none, a few at a time.
    fn make_covers(self: &Rc<Self>, images: Vec<(String, Image)>) {
        let items: HashMap<_, _> = self
            .games
            .iter::<GameItem>()
            .flatten()
            .map(|item| (item.id(), item))
            .collect();
        let waiting: VecDeque<_> = images
            .into_iter()
            .filter_map(|(id, image)| Some((items.get(&id)?.clone(), id, image)))
            .filter(|(item, id, _)| !item.game().no_cover && !self.covers.exists(id))
            .collect();
        let waiting = Rc::new(RefCell::new(waiting));
        let scale = self.window.scale_factor();
        for _ in 0..COVER_WORKERS {
            let (waiting, this) = (waiting.clone(), Rc::downgrade(self));
            let covers = self.covers.clone();
            glib::spawn_future_local(async move {
                loop {
                    let next = waiting.borrow_mut().pop_front();
                    let Some((item, id, image)) = next else {
                        break;
                    };
                    let cover = covers.prepare(image, scale).await;
                    let Some(this) = this.upgrade() else {
                        break;
                    };
                    // The user may have chosen one meanwhile
                    if covers.exists(&id) || item.game().no_cover {
                        continue;
                    }
                    match cover {
                        Ok(cover) => match covers.install(&id, Some(cover)) {
                            Ok(()) => item.changed(),
                            Err(error) => eprintln!("Couldn't save the cover of {id}: {error}"),
                        },
                        Err(error) => eprintln!("No cover for {id}: {error}"),
                    }
                    if this.details.item().as_ref() == Some(&item) {
                        this.details.show(&item, &covers);
                    }
                }
            });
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
                    if this.sidebar.selected().is_some() {
                        this.sidebar.select(Some("imported"));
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
                game.no_cover = true;
                self.covers.install(&id, None)
            }
            CoverChange::Replace(cover) => {
                game.no_cover = false;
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
        let preferences = Rc::new(Preferences::new(import));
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
        let mut counts = BTreeMap::new();
        for item in self.games.iter::<GameItem>().flatten() {
            let game = item.game();
            if !game.hidden {
                *counts
                    .entry(base_source(&game.source).to_owned())
                    .or_insert(0) += 1;
            }
        }
        self.sidebar.update(&counts);
    }

    fn leave_details(&self) {
        if self.shows(&self.details.page) {
            self.navigation.pop();
        }
    }

    fn toast(&self, text: &str) {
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

    fn toast_undo(self: &Rc<Self>, text: &str, undo: Undo) {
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

    fn save_settings(&self) {
        let mut settings = self.settings.borrow_mut();
        (settings.width, settings.height) = self.window.default_size();
        settings.maximized = self.window.is_maximized();
        if let Err(error) = settings.save() {
            eprintln!("Couldn't save the settings: {error}");
        }
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64)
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
        &["Cartridges, by kramo and contributors https://apps.gnome.org/Cartridges/"],
    );
    about
}
