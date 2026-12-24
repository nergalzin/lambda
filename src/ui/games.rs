//! The games of the library: a row or a grid, with the search and the game that is chosen.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::covers::Covers;
use crate::ui::item::GameItem;
use crate::ui::tile::Tile;

/// The space a tile of the grid needs, with what is around it (see style.css).
const COLUMN: i32 = 164;
/// Between the cover that is chosen and the side of the window
const EDGE: i32 = 48;
/// A little more than what a cover takes to grow
const FOLLOW: Duration = Duration::from_millis(400);
const MAX_COLUMNS: u32 = 14;

type OnSelect = Box<dyn Fn(bool)>;

pub struct Games {
    /// Holds the row or the grid.
    pub view: adw::Bin,
    /// The games in the order they are shown.
    pub shown: gtk::FilterListModel,
    pub selection: gtk::SingleSelection,
    pub row: gtk::ListView,
    pub grid: gtk::GridView,
    row_scroller: gtk::ScrolledWindow,
    grid_scroller: gtk::ScrolledWindow,
    filter: gtk::CustomFilter,
    text: Rc<RefCell<String>>,
    /// The size of the tiles of the row
    zoom: Rc<Cell<f64>>,
    is_grid: Cell<bool>,
    on_select: RefCell<Option<OnSelect>>,
    is_following: Cell<bool>,
}

impl Games {
    /// `games` are sorted and `accepts` says which are shown.
    pub fn new(
        games: &gtk::SortListModel,
        covers: &Rc<Covers>,
        accepts: impl Fn(&GameItem) -> bool + 'static,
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
        let selection = gtk::SingleSelection::new(Some(shown.clone()));
        let zoom = Rc::new(Cell::new(1.0));

        let row = gtk::ListView::builder()
            .orientation(gtk::Orientation::Horizontal)
            .factory(&factory(covers, Some(&zoom)))
            .css_classes(["games"])
            .build();
        let row_scroller = gtk::ScrolledWindow::builder()
            // Without a bar: the games are the bar
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&row)
            .build();
        scroll_with_wheel(&row_scroller);
        let grid = gtk::GridView::builder()
            .factory(&factory(covers, None))
            .css_classes(["games"])
            .build();
        let grid_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&grid)
            .build();

        let this = Rc::new(Self {
            view: adw::Bin::new(),
            shown,
            selection,
            row,
            grid,
            row_scroller,
            grid_scroller,
            filter,
            text,
            zoom,
            is_grid: Cell::new(true),
            on_select: RefCell::default(),
            is_following: Cell::default(),
        });
        let launch = glib::clone!(
            #[weak(rename_to = this)]
            this,
            move |_: &gtk::Widget, position: u32| {
                if let Some(item) = this.shown.item(position).and_downcast::<GameItem>() {
                    let _ = this
                        .view
                        .activate_action("win.launch", Some(&item.id().to_variant()));
                }
            }
        );
        let on_row = launch.clone();
        this.row
            .connect_activate(move |row, position| on_row(row.upcast_ref(), position));
        this.grid
            .connect_activate(move |grid, position| launch(grid.upcast_ref(), position));
        this.selection.connect_selected_item_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.follow_current()
        ));
        this.set_grid(false);
        this
    }

    pub fn set_grid(&self, is_grid: bool) {
        if self.is_grid.replace(is_grid) == is_grid {
            return;
        }
        // Only the one that is seen has tiles
        let nothing = gtk::SelectionModel::NONE;
        if is_grid {
            self.row.set_model(nothing);
            self.grid.set_model(Some(&self.selection));
            self.view.set_child(Some(&self.grid_scroller));
        } else {
            self.grid.set_model(nothing);
            self.row.set_model(Some(&self.selection));
            self.view.set_child(Some(&self.row_scroller));
        }
        self.show_current();
    }

    pub fn is_grid(&self) -> bool {
        self.is_grid.get()
    }

    /// With one click, the game under the pointer is also the one that is chosen.
    pub fn set_click_launches(&self, launches: bool) {
        self.row.set_single_click_activate(launches);
        self.grid.set_single_click_activate(launches);
    }

    pub fn set_zoom(&self, zoom: f64) {
        if self.zoom.replace(zoom) == zoom {
            return;
        }
        let mut cell = self.row.first_child();
        while let Some(widget) = cell {
            if let Some(tile) = widget.first_child() {
                tile.queue_resize();
            }
            cell = widget.next_sibling();
        }
    }

    /// As many columns as fit. The grid keeps about 30 rows alive, so the limit has to be what
    /// is really shown.
    pub fn fit(&self, width: i32) {
        let columns = ((width / COLUMN).max(2) as u32).min(MAX_COLUMNS);
        if self.grid.max_columns() != columns {
            self.grid.set_max_columns(columns);
            self.grid.set_min_columns(columns);
        }
    }

    pub fn columns(&self) -> u32 {
        if self.is_grid.get() {
            self.grid.max_columns()
        } else {
            u32::MAX
        }
    }

    pub fn scroll(&self) -> gtk::Adjustment {
        self.grid_scroller.vadjustment()
    }

    // The game that is chosen

    pub fn current(&self) -> Option<GameItem> {
        self.selection.selected_item().and_downcast()
    }

    pub fn position(&self) -> u32 {
        self.selection.selected()
    }

    fn position_of(&self, item: &GameItem) -> Option<u32> {
        let mut shown = self.shown.iter::<glib::Object>().flatten();
        shown
            .position(|object| object == *item)
            .map(|position| position as u32)
    }

    pub fn select(&self, position: u32) {
        if position >= self.shown.n_items() {
            return;
        }
        let flags = gtk::ListScrollFlags::FOCUS | gtk::ListScrollFlags::SELECT;
        if self.is_grid.get() {
            self.grid.scroll_to(position, flags, None);
            let in_first_row = position < self.columns();
            if let Some(on_select) = self.on_select.borrow().as_ref() {
                on_select(in_first_row);
            }
            if in_first_row {
                // With the space over the first row
                let scroll = self.scroll();
                glib::idle_add_local_once(move || scroll.set_value(0.0));
            }
        } else {
            self.row.scroll_to(position, flags, None);
        }
    }

    /// Called when a game of the grid is chosen, but not with a click, with whether it is in the
    /// first row.
    pub fn connect_select(&self, on_select: impl Fn(bool) + 'static) {
        self.on_select.replace(Some(Box::new(on_select)));
    }

    /// How tall the grid is with a width, as style.css says.
    pub fn grid_height(&self, width: i32) -> i32 {
        let columns = self.grid.max_columns() as i32;
        let rows = (self.shown.n_items() as i32 + columns - 1) / columns;
        let cover = (width - 40) / columns - 14;
        rows * (cover * 3 / 2 + 14) + 30
    }

    /// The cover that is chosen grows, after GTK scrolled to it: keep it whole and away from the
    /// edge, until it stops.
    pub fn follow_current(self: &Rc<Self>) {
        if self.is_grid.get() || self.is_following.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        let start = Instant::now();
        self.row.add_tick_callback(move |_, _| {
            let Some(this) = this.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let tile = this.current_tile();
            if let Some(place) = tile.and_then(|tile| tile.place_in(&this.row_scroller)) {
                let scroll = this.row_scroller.hadjustment();
                let edge = f64::from(EDGE.min(this.row_scroller.width() / 12));
                let left = f64::from(place.x()) - edge;
                let right = f64::from(place.x() + place.width()) + edge - scroll.page_size();
                if right > 0.0 {
                    scroll.set_value(scroll.value() + right);
                } else if left < 0.0 {
                    scroll.set_value(scroll.value() + left);
                }
            }
            if start.elapsed() < FOLLOW {
                return glib::ControlFlow::Continue;
            }
            this.is_following.set(false);
            glib::ControlFlow::Break
        });
    }

    /// Choose a game, if it is here.
    pub fn select_game(&self, item: &GameItem) -> bool {
        let position = self.position_of(item);
        if let Some(position) = position {
            self.select(position);
        }
        position.is_some()
    }

    pub fn show_current(&self) {
        self.select(self.position());
    }

    /// Give the focus to the game that is chosen.
    pub fn grab_focus(&self) -> bool {
        self.show_current();
        if self.is_grid.get() {
            self.grid.grab_focus()
        } else {
            self.row.grab_focus()
        }
    }

    /// The tile that has the focus, or the chosen one if it exists.
    pub fn current_tile(&self) -> Option<Tile> {
        let current = self.current()?;
        self.tiles()
            .into_iter()
            .find(|tile| tile.item().as_ref() == Some(&current))
    }

    pub fn tiles(&self) -> Vec<Tile> {
        let view: &gtk::Widget = if self.is_grid.get() {
            self.grid.upcast_ref()
        } else {
            self.row.upcast_ref()
        };
        let cells = std::iter::successors(view.first_child(), gtk::Widget::next_sibling);
        cells
            .filter_map(|cell| cell.first_child().and_downcast())
            .collect()
    }

    // The search

    pub fn set_text(&self, text: &str) {
        let text = text.trim().to_lowercase();
        if *self.text.borrow() != text {
            self.text.replace(text);
            self.refilter();
        }
    }

    pub fn is_searching(&self) -> bool {
        !self.text.borrow().is_empty()
    }

    /// Ask again which games belong here, and choose the first one.
    pub fn refilter(&self) {
        self.filter.changed(gtk::FilterChange::Different);
        self.select(0);
    }
}

fn factory(covers: &Rc<Covers>, zoom: Option<&Rc<Cell<f64>>>) -> gtk::SignalListItemFactory {
    fn parts(object: &glib::Object) -> (&gtk::ListItem, Option<Tile>) {
        let item: &gtk::ListItem = object.downcast_ref().expect("they only have list items");
        (item, item.child().and_downcast())
    }

    let factory = gtk::SignalListItemFactory::new();
    let (covers, zoom) = (covers.clone(), zoom.cloned());
    factory.connect_setup(move |_, object| {
        let (item, _) = parts(object);
        item.set_child(Some(&Tile::new(covers.clone(), zoom.clone())));
        item.connect_selected_notify(|item| {
            if let Some(tile) = item.child().and_downcast::<Tile>() {
                tile.set_current(item.is_selected(), true);
            }
        });
    });
    factory.connect_bind(|_, object| {
        if let (item, Some(tile)) = parts(object)
            && let Some(game) = item.item().and_downcast::<GameItem>()
        {
            item.set_accessible_label(&game.game().name);
            tile.bind(&game);
            tile.set_current(item.is_selected(), false);
        }
    });
    factory.connect_unbind(|_, object| {
        if let (_, Some(tile)) = parts(object) {
            tile.unbind();
        }
    });
    factory
}

/// The wheel of a mouse goes up and down, and what it is over goes to the sides.
pub fn scroll_with_wheel(scroller: &gtk::ScrolledWindow) {
    let flags = gtk::EventControllerScrollFlags::BOTH_AXES;
    let wheel = gtk::EventControllerScroll::new(flags);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let scroll = scroller.hadjustment();
    wheel.connect_scroll(move |wheel, x, y| {
        if x != 0.0 || y == 0.0 {
            return glib::Propagation::Proceed;
        }
        let step = match wheel.unit() {
            gtk::gdk::ScrollUnit::Wheel => 120.0,
            _ => 1.0,
        };
        scroll.set_value(scroll.value() + y * step);
        glib::Propagation::Stop
    });
    scroller.add_controller(wheel);
}

/// The games in their order. A keystroke in the search filters them, and never sorts again.
pub fn sorted(games: &gio::ListStore, sorter: &gtk::CustomSorter) -> gtk::SortListModel {
    gtk::SortListModel::new(Some(games.clone()), Some(sorter.clone()))
}
