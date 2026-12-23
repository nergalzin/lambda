//! The main window: the library grid, its search and its sort order.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::covers::Covers;
use crate::library::Library;
use crate::query::SortMode;
use crate::settings::Settings;
use crate::ui::card::{COVER_WIDTH, Card};
use crate::ui::item::GameItem;
use crate::{APP_ID, launch};

/// Card plus the space around it, and the space around the grid (see style.css).
const CARD_SPACE: i32 = COVER_WIDTH + 12;
const GRID_PADDING: i32 = 9;
const MAX_COLUMNS: i32 = 10;

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    pub search: gtk::SearchEntry,
    pub search_bar: gtk::SearchBar,
    pub grid: gtk::GridView,
    /// The games in the order they are shown.
    pub shown: gtk::FilterListModel,
    pub covers: Rc<Covers>,
    /// Which page is visible: `grid`, `empty` or `no-results`.
    pub stack: gtk::Stack,
    toasts: adw::ToastOverlay,
    games: gio::ListStore,
    filter: gtk::CustomFilter,
    sorter: gtk::CustomSorter,
    search_text: Rc<RefCell<String>>,
    sort: Rc<Cell<SortMode>>,
    library: Library,
    settings: RefCell<Settings>,
}

impl MainWindow {
    pub fn new(app: &adw::Application, library: Library, settings: Settings) -> Rc<Self> {
        load_css();

        let covers = Rc::new(Covers::new(library.covers_dir()));
        let sort = Rc::new(Cell::new(
            SortMode::from_id(&settings.sort).unwrap_or_default(),
        ));
        let search_text = Rc::new(RefCell::new(String::new()));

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
            move |a, b| item(a).keys().compare(&item(b).keys(), sort.get()).into()
        ));
        let filter = gtk::CustomFilter::new(glib::clone!(
            #[strong]
            search_text,
            move |object| {
                let item = item(object);
                !item.game().hidden && item.keys().matches(&search_text.borrow())
            }
        ));
        let sorted = gtk::SortListModel::new(Some(games.clone()), Some(sorter.clone()));
        let shown = gtk::FilterListModel::new(Some(sorted), Some(filter.clone()));

        let grid = gtk::GridView::builder()
            .model(&gtk::NoSelection::new(Some(shown.clone())))
            .factory(&card_factory(&covers))
            .single_click_activate(true)
            .css_classes(["library"])
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&grid)
            .build();
        fit_columns(&scroller, &grid);

        let stack = gtk::Stack::new();
        stack.add_named(&scroller, Some("grid"));
        stack.add_named(
            &adw::StatusPage::builder()
                .icon_name("applications-games-symbolic")
                .title("No Games")
                .description("Your library is empty")
                .build(),
            Some("empty"),
        );
        stack.add_named(
            &adw::StatusPage::builder()
                .icon_name("system-search-symbolic")
                .title("No Games Found")
                .description("Try a different search")
                .build(),
            Some("no-results"),
        );

        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search")
            .hexpand(true)
            .build();
        // Instant: filtering takes less than a frame
        search.set_search_delay(0);
        let search_bar = gtk::SearchBar::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(500)
                    .child(&search)
                    .build(),
            )
            .build();
        search_bar.connect_entry(&search);

        let search_button = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text("Search")
            .build();
        search_button
            .bind_property("active", &search_bar, "search-mode-enabled")
            .bidirectional()
            .build();

        let header = adw::HeaderBar::new();
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("open-menu-symbolic")
                .tooltip_text("Main Menu")
                .menu_model(&main_menu())
                .primary(true)
                .build(),
        );
        header.pack_end(&search_button);

        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&search_bar);
        view.set_content(Some(&stack));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&view));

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
        // Typing anywhere starts a search
        search_bar.set_key_capture_widget(Some(&window));

        let this = Rc::new(Self {
            window,
            search,
            search_bar,
            grid,
            shown,
            covers,
            stack,
            toasts,
            games,
            filter,
            sorter,
            search_text,
            sort,
            library,
            settings: RefCell::new(settings),
        });
        this.connect(app);
        this.update_page();
        this
    }

    pub fn present(&self) {
        self.window.present();
        self.grid.grab_focus();
    }

    fn connect(self: &Rc<Self>, app: &adw::Application) {
        self.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |entry| this.set_search(&entry.text())
        ));
        // Enter goes to the results, where another Enter plays
        self.search.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.focus_first()
        ));
        self.grid.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, position| {
                if let Some(object) = this.shown.item(position) {
                    this.launch(item(&object));
                }
            }
        ));

        let launch = gio::ActionEntry::builder("launch")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_: &adw::ApplicationWindow, _, id| {
                    let id = id.and_then(|id| id.str());
                    let found = this
                        .games
                        .iter::<GameItem>()
                        .flatten()
                        .find(|item| Some(item.game().game_id.as_str()) == id);
                    if let Some(item) = found {
                        this.launch(&item);
                    }
                }
            ))
            .build();
        let sort = gio::ActionEntry::builder("sort")
            .parameter_type(Some(glib::VariantTy::STRING))
            .state(self.sort.get().id().to_variant())
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_: &adw::ApplicationWindow, action, id| {
                    if let Some(mode) = id.and_then(|id| id.str()).and_then(SortMode::from_id) {
                        action.set_state(&mode.id().to_variant());
                        this.set_sort(mode);
                    }
                }
            ))
            .build();
        let search = gio::ActionEntry::builder("search")
            .activate(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_: &adw::ApplicationWindow, _, _| {
                    let bar = &this.search_bar;
                    bar.set_search_mode(!bar.is_search_mode());
                }
            ))
            .build();
        let about = gio::ActionEntry::builder("about")
            .activate(|window: &adw::ApplicationWindow, _, _| about_dialog().present(Some(window)))
            .build();
        self.window
            .add_action_entries([launch, sort, search, about]);

        app.set_accels_for_action("win.search", &["<primary>f"]);
        app.set_accels_for_action("window.close", &["<primary>w", "<primary>q"]);

        // The one strong reference: the window owns its state until it closes
        let this = RefCell::new(Some(self.clone()));
        self.window.connect_close_request(move |_| {
            if let Some(this) = this.take() {
                this.save_settings();
            }
            glib::Propagation::Proceed
        });
    }

    fn set_search(&self, text: &str) {
        self.search_text.replace(text.trim().to_lowercase());
        self.filter.changed(gtk::FilterChange::Different);
        self.update_page();
        self.scroll_to_top();
    }

    fn set_sort(&self, mode: SortMode) {
        self.sort.set(mode);
        self.sorter.changed(gtk::SorterChange::Different);
        self.scroll_to_top();
        self.settings.borrow_mut().sort = mode.id().into();
        self.save_settings();
    }

    /// The grid keeps its top card in view when the order changes; the user
    /// expects the first games instead.
    fn scroll_to_top(&self) {
        if self.shown.n_items() > 0 {
            self.grid.scroll_to(0, gtk::ListScrollFlags::NONE, None);
        }
    }

    fn focus_first(&self) {
        if self.shown.n_items() > 0 {
            self.grid.scroll_to(0, gtk::ListScrollFlags::FOCUS, None);
            // The flag only chooses the card that gets the focus with the grid
            self.grid.grab_focus();
        }
    }

    fn update_page(&self) {
        let page = if self.shown.n_items() > 0 {
            "grid"
        } else if self.search_text.borrow().is_empty() {
            "empty"
        } else {
            "no-results"
        };
        self.stack.set_visible_child_name(page);
    }

    fn launch(&self, item: &GameItem) {
        let mut game = item.game().clone();
        if let Err(error) = launch::run(&game.executable, &glib::home_dir()) {
            self.toast(&format!("Couldn't launch {}: {error}", game.name));
            return;
        }
        self.toast(&format!("{} launched", game.name));

        game.last_played = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(game.last_played, |now| now.as_secs() as i64);
        if let Err(error) = self.library.save(&game) {
            self.toast(&format!("Couldn't save {}: {error}", game.name));
        }
        item.set_game(game);
        if let Some(position) = self.games.find(item) {
            // Replacing the item is what makes the models sort it again
            self.games.splice(position, 1, std::slice::from_ref(item));
        }
    }

    fn toast(&self, text: &str) {
        let toast = adw::Toast::new(text);
        toast.set_use_markup(false);
        self.toasts.add_toast(toast);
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

fn item(object: &glib::Object) -> &GameItem {
    object.downcast_ref().expect("the models only hold games")
}

fn card_factory(covers: &Rc<Covers>) -> gtk::SignalListItemFactory {
    fn list_item(object: &glib::Object) -> &gtk::ListItem {
        object.downcast_ref().expect("a grid only has list items")
    }

    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong]
        covers,
        move |_, object| list_item(object).set_child(Some(&Card::new(covers.clone())))
    ));
    factory.connect_bind(|_, object| {
        let list_item = list_item(object);
        if let Some(card) = list_item.child().and_downcast::<Card>()
            && let Some(item) = list_item.item().and_downcast::<GameItem>()
        {
            list_item.set_accessible_label(&item.game().name);
            card.bind(&item);
        }
    });
    factory.connect_unbind(|_, object| {
        if let Some(card) = list_item(object).child().and_downcast::<Card>() {
            card.unbind();
        }
    });
    factory
}

/// As many columns as fit, centered.
///
/// The grid keeps about 30 rows of cards alive, so its column limit has to be
/// what is really shown. It would also spread the space left between the
/// columns; padding (its margins are ignored in a scrolled window) avoids it.
fn fit_columns(scroller: &gtk::ScrolledWindow, grid: &gtk::GridView) {
    let css = gtk::CssProvider::new();
    add_css(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    let last_padding = Cell::new(-1);

    scroller.hadjustment().connect_changed(glib::clone!(
        #[weak]
        scroller,
        #[weak]
        grid,
        move |_| {
            let width = scroller.width() - 2 * GRID_PADDING;
            if width <= 0 {
                return;
            }
            let columns = (width / CARD_SPACE).clamp(1, MAX_COLUMNS);
            if grid.max_columns() != columns as u32 {
                grid.set_max_columns(columns as u32);
            }
            let padding = GRID_PADDING + (width - columns * CARD_SPACE).max(0) / 2;
            if last_padding.replace(padding) != padding {
                css.load_from_string(&format!(
                    "gridview.library {{ padding-left: {padding}px; padding-right: {padding}px; }}"
                ));
            }
        }
    ));
}

fn load_css() {
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("../../data/style.css"));
    add_css(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}

fn add_css(css: &gtk::CssProvider, priority: u32) {
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, css, priority);
    }
}

fn main_menu() -> gio::Menu {
    let sort = gio::Menu::new();
    for (_, id, label) in SortMode::ALL {
        sort.append(Some(label), Some(&format!("win.sort::{id}")));
    }
    let library = gio::Menu::new();
    library.append_submenu(Some("Sort"), &sort);
    let app = gio::Menu::new();
    app.append(Some("About Lambda"), Some("win.about"));

    let menu = gio::Menu::new();
    menu.append_section(None, &library);
    menu.append_section(None, &app);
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
