//! A grid of games with its search: the library, and the hidden games.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use crate::artwork::COVER;
use crate::covers::Covers;
use crate::online::protondb::Ratings;
use crate::ui::card::Card;
use crate::ui::item::GameItem;

/// Card plus the space around it, and the space around the grid (see style.css).
const CARD_SPACE: i32 = COVER.0 + 12;
const GRID_PADDING: i32 = 9;
const MAX_COLUMNS: i32 = 10;

pub struct Shelf {
    pub view: adw::ToolbarView,
    pub header: adw::HeaderBar,
    pub search: gtk::SearchEntry,
    pub search_bar: gtk::SearchBar,
    pub grid: gtk::GridView,
    /// The games in the order they are shown.
    pub shown: gtk::FilterListModel,
    /// Which page is visible: `grid`, `empty` or `no-results`.
    pub stack: gtk::Stack,
    /// Room for something above the grid.
    pub top: gtk::Box,
    covers: Rc<Covers>,
    ratings: Rc<Ratings>,
    filter: gtk::CustomFilter,
    text: Rc<RefCell<String>>,
    click_launches: Cell<bool>,
}

impl Shelf {
    /// `name` is unique, `games` are sorted and `accepts` says which belong here.
    pub fn new(
        name: &str,
        games: &gtk::SortListModel,
        covers: &Rc<Covers>,
        ratings: &Rc<Ratings>,
        accepts: impl Fn(&GameItem) -> bool + 'static,
        empty: &adw::StatusPage,
    ) -> Rc<Self> {
        let text = Rc::new(RefCell::new(String::new()));
        let filter = gtk::CustomFilter::new(glib::clone!(
            #[strong]
            text,
            move |object| {
                let item: &GameItem = object.downcast_ref().expect("the models only hold games");
                accepts(item) && item.keys().matches(&text.borrow())
            }
        ));
        let shown = gtk::FilterListModel::new(Some(games.clone()), Some(filter.clone()));

        let grid = gtk::GridView::builder()
            .name(name)
            .model(&gtk::NoSelection::new(Some(shown.clone())))
            .single_click_activate(true)
            .css_classes(["library"])
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&grid)
            .build();
        let stack = gtk::Stack::new();
        stack.add_named(&Columns::new(&scroller, &grid), Some("grid"));
        stack.add_named(empty, Some("empty"));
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
                .menu_model(&super::window::main_menu())
                .primary(true)
                .build(),
        );
        header.pack_end(&search_button);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&search_bar);
        stack.set_vexpand(true);
        let top = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        content.append(&top);
        content.append(&stack);
        view.set_content(Some(&content));
        // Typing anywhere in this page starts a search
        search_bar.set_key_capture_widget(Some(&view));

        let this = Rc::new(Self {
            view,
            header,
            search,
            search_bar,
            grid,
            shown,
            stack,
            top,
            covers: covers.clone(),
            ratings: ratings.clone(),
            filter,
            text,
            click_launches: Cell::new(false),
        });
        this.connect();
        this.set_click_launches(false);
        this.update_page();
        this
    }

    fn connect(self: &Rc<Self>) {
        self.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |entry| {
                this.text.replace(entry.text().trim().to_lowercase());
                this.refilter();
            }
        ));
        // Enter goes to the results, where another Enter opens the game
        self.search.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.focus_first()
        ));
        self.shown.connect_items_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _, _| this.update_page()
        ));
        self.grid.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |grid, position| {
                if let Some(item) = this.shown.item(position).and_downcast::<GameItem>() {
                    let action = if this.click_launches.get() {
                        "win.launch"
                    } else {
                        "win.details"
                    };
                    let _ = grid.activate_action(action, Some(&item.id().to_variant()));
                }
            }
        ));

        let menu_key = gtk::ShortcutController::new();
        menu_key.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Menu|<shift>F10"),
            Some(gtk::CallbackAction::new(|grid, _| {
                let card = grid.focus_child().and_then(|row| row.first_child());
                match card.and_downcast::<Card>() {
                    Some(card) => {
                        card.open_menu();
                        glib::Propagation::Stop
                    }
                    None => glib::Propagation::Proceed,
                }
            })),
        ));
        self.grid.add_controller(menu_key);
    }

    /// Whether a click on a card plays the game or shows its details.
    pub fn set_click_launches(&self, launches: bool) {
        self.click_launches.set(launches);
        // Another factory makes the grid build its cards again
        self.grid
            .set_factory(Some(&card_factory(&self.covers, &self.ratings, launches)));
    }

    /// Ask again which games belong here.
    pub fn refilter(&self) {
        self.filter.changed(gtk::FilterChange::Different);
        self.update_page();
        self.scroll_to_top();
    }

    /// The grid keeps its top card in view when the order changes; the user
    /// expects the first games instead.
    pub fn scroll_to_top(&self) {
        if self.shown.n_items() > 0 {
            self.grid.scroll_to(0, gtk::ListScrollFlags::NONE, None);
        }
    }

    /// Give the focus to the card of a game, if it is here.
    pub fn focus_game(&self, item: &GameItem) -> bool {
        let mut shown = self.shown.iter::<glib::Object>().flatten();
        let Some(position) = shown.position(|object| object == *item) else {
            return false;
        };
        let flags = gtk::ListScrollFlags::FOCUS;
        self.grid.scroll_to(position as u32, flags, None);
        self.grid.grab_focus()
    }

    /// The column and the row of a cell of the grid.
    pub fn place_of(&self, cell: &gtk::Widget) -> Option<(u32, u32)> {
        let item = cell.first_child().and_downcast::<Card>()?.item()?;
        let mut shown = self.shown.iter::<glib::Object>().flatten();
        let position = shown.position(|object| object == item)? as u32;
        let columns = self.grid.max_columns();
        Some((position % columns, position / columns))
    }

    /// Move the focus from the first row to what is above the grid. GTK stops there.
    pub fn focus_above(&self) {
        if self.search_bar.is_search_mode() {
            self.search.grab_focus();
        } else if !self.top.child_focus(gtk::DirectionType::Up) {
            self.header.child_focus(gtk::DirectionType::TabForward);
        }
    }

    pub fn toggle_search(&self) {
        self.search_bar
            .set_search_mode(!self.search_bar.is_search_mode());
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
        } else if self.text.borrow().is_empty() {
            "empty"
        } else {
            "no-results"
        };
        self.stack.set_visible_child_name(page);
    }
}

fn card_factory(
    covers: &Rc<Covers>,
    ratings: &Rc<Ratings>,
    click_launches: bool,
) -> gtk::SignalListItemFactory {
    fn list_item(object: &glib::Object) -> &gtk::ListItem {
        object.downcast_ref().expect("a grid only has list items")
    }

    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(glib::clone!(
        #[strong]
        covers,
        #[strong]
        ratings,
        move |_, object| {
            list_item(object).set_child(Some(&Card::new(
                covers.clone(),
                ratings.clone(),
                click_launches,
            )));
        }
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

mod imp {
    use super::*;

    /// Holds the scrolled grid and shows as many columns as fit, centered.
    ///
    /// The grid keeps about 30 rows of cards alive, so its column limit has to be
    /// what is really shown. It would also spread the space left between the
    /// columns; padding (its margins are ignored in a scrolled window) avoids it.
    ///
    /// This follows the width itself. The adjustment of the grid says nothing when
    /// the width and the padding change together and leave the same space.
    #[derive(Default)]
    pub struct Columns {
        pub grid: OnceCell<gtk::GridView>,
        pub css: gtk::CssProvider,
        pub padding: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Columns {
        const NAME: &'static str = "LambdaColumns";
        type Type = super::Columns;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Columns {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    // Not a bin: those have a layout manager, and GTK does not call `size_allocate` then
    impl WidgetImpl for Columns {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let child = self.obj().first_child();
            child.map_or((0, 0, -1, -1), |child| child.measure(orientation, for_size))
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.fit(width);
            if let Some(child) = self.obj().first_child() {
                child.allocate(width, height, baseline, None);
            }
        }
    }

    impl Columns {
        fn fit(&self, width: i32) {
            let width = width - 2 * GRID_PADDING;
            let Some(grid) = self.grid.get().filter(|_| width > 0) else {
                return;
            };
            let columns = (width / CARD_SPACE).clamp(1, MAX_COLUMNS);
            if grid.max_columns() != columns as u32 {
                grid.set_max_columns(columns as u32);
            }
            let padding = GRID_PADDING + (width - columns * CARD_SPACE).max(0) / 2;
            if self.padding.replace(padding) != padding {
                self.css.load_from_string(&format!(
                    "gridview#{} {{ padding-left: {padding}px; padding-right: {padding}px; }}",
                    grid.widget_name()
                ));
            }
        }
    }
}

glib::wrapper! {
    pub struct Columns(ObjectSubclass<imp::Columns>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Columns {
    fn new(scroller: &gtk::ScrolledWindow, grid: &gtk::GridView) -> Self {
        let this: Self = glib::Object::new();
        let imp = this.imp();
        if let Some(display) = gdk::Display::default() {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1;
            gtk::style_context_add_provider_for_display(&display, &imp.css, priority);
        }
        let _ = imp.grid.set(grid.clone());
        scroller.set_parent(&this);
        this
    }
}

/// The models of the shelves share one list of games.
pub fn sorted(games: &gio::ListStore, sorter: &gtk::CustomSorter) -> gtk::SortListModel {
    gtk::SortListModel::new(Some(games.clone()), Some(sorter.clone()))
}
