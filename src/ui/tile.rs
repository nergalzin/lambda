//! The cover of a game, in the row or in the grid. They recycle their tiles: only the ones near
//! what is visible exist, and `bind` gives them another game as the user scrolls.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, pango};

use crate::animation::Player;
use crate::artwork::COVER;
use crate::covers::Covers;
use crate::game::Game;
use crate::online::steam_id;
use crate::platform::badge;
use crate::ui::item::GameItem;

/// The size in the row, and the one of the game that is chosen.
const SMALL: (f64, f64) = (112.0, 168.0);
const LARGE: (f64, f64) = (140.0, 210.0);
const GROW: u32 = 160;

const WEB_SEARCHES: [(&str, &str); 6] = [
    ("IGDB", "https://www.igdb.com/search?type=1&q="),
    (
        "SteamGridDB",
        "https://www.steamgriddb.com/search/grids?term=",
    ),
    ("ProtonDB", "https://www.protondb.com/search?q="),
    (
        "PCGamingWiki",
        "https://www.pcgamingwiki.com/w/index.php?search=",
    ),
    ("Lutris", "https://lutris.net/games?q="),
    ("HowLongToBeat", "https://howlongtobeat.com/?q="),
];

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Tile {
        pub cover: gtk::Picture,
        /// Instead of the cover of a game without one
        pub name: gtk::Label,
        pub covers: OnceCell<Rc<Covers>>,
        /// How big the tiles of the row are; `None` in the grid, which gives them their width
        pub zoom: OnceCell<Option<Rc<Cell<f64>>>>,
        /// From 0 to 1, how much of the size of the chosen game it has
        pub growth: Cell<f64>,
        pub growing: RefCell<Option<adw::TimedAnimation>>,
        pub is_current: Cell<bool>,
        /// While an animated cover moves
        pub player: RefCell<Option<Player>>,
        pub bound: RefCell<Option<(GameItem, glib::SignalHandlerId)>>,
        /// Grows with every bind and change, to drop covers that arrive late
        pub generation: Cell<u64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tile {
        const NAME: &'static str = "LambdaTile";
        type Type = super::Tile;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("tile");
        }
    }

    impl ObjectImpl for Tile {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Tile {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let is_width = orientation == gtk::Orientation::Horizontal;
            if let Some(Some(zoom)) = self.zoom.get() {
                let growth = self.growth.get();
                let (small, large) = if is_width {
                    (SMALL.0, LARGE.0)
                } else {
                    (SMALL.1, LARGE.1)
                };
                let size = ((small + (large - small) * growth) * zoom.get()).round() as i32;
                return (size, size, -1, -1);
            }
            match (is_width, for_size) {
                (true, _) => (60, 150, -1, -1),
                (false, ..=0) => (90, 225, -1, -1),
                (false, width) => (width * 3 / 2, width * 3 / 2, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            self.cover.allocate(width, height, -1, None);
            self.name.allocate(width, height, -1, None);
        }
    }
}

glib::wrapper! {
    pub struct Tile(ObjectSubclass<imp::Tile>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Tile {
    pub fn new(covers: Rc<Covers>, zoom: Option<Rc<Cell<f64>>>) -> Self {
        let tile: Self = glib::Object::new();
        let imp = tile.imp();
        let _ = imp.covers.set(covers);
        if zoom.is_some() {
            // The ones in the row stand on the same line
            tile.set_valign(gtk::Align::End);
        }
        let _ = imp.zoom.set(zoom);
        tile
    }

    fn build(&self) {
        let imp = self.imp();
        self.set_overflow(gtk::Overflow::Hidden);
        imp.cover.set_content_fit(gtk::ContentFit::Cover);
        imp.cover.set_can_target(false);
        imp.cover.set_parent(self);
        imp.name.set_wrap(true);
        imp.name.set_wrap_mode(pango::WrapMode::WordChar);
        imp.name.set_justify(gtk::Justification::Center);
        imp.name.set_ellipsize(pango::EllipsizeMode::End);
        imp.name.set_lines(5);
        imp.name.set_max_width_chars(1);
        imp.name.set_can_target(false);
        imp.name.set_visible(false);
        imp.name.set_parent(self);

        let right_click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        right_click.connect_pressed(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if let Some(item) = tile.item() {
                    let _ = tile.activate_action("win.select", Some(&item.id().to_variant()));
                }
                tile.open_menu(Some((x, y)));
            }
        ));
        self.add_controller(right_click);
        self.connect_map(|tile| tile.play());
        self.connect_unmap(|tile| tile.play());
    }

    pub fn bind(&self, item: &GameItem) {
        let handler = item.connect_changed(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |_| tile.sync()
        ));
        self.imp().bound.replace(Some((item.clone(), handler)));
        self.sync();
    }

    pub fn unbind(&self) {
        let imp = self.imp();
        if let Some((item, handler)) = imp.bound.take() {
            item.disconnect(handler);
        }
        imp.generation.set(imp.generation.get() + 1);
        imp.player.take();
        imp.cover.set_paintable(gdk::Paintable::NONE);
    }

    pub fn item(&self) -> Option<GameItem> {
        let bound = self.imp().bound.borrow();
        bound.as_ref().map(|(item, _)| item.clone())
    }

    pub fn cover(&self) -> gtk::Picture {
        self.imp().cover.clone()
    }

    /// Whether this is the game that is chosen.
    pub fn set_current(&self, current: bool, animate: bool) {
        let imp = self.imp();
        if imp.is_current.replace(current) != current {
            if current {
                self.add_css_class("current");
            } else {
                self.remove_css_class("current");
            }
            self.play();
        }
        let growth = f64::from(u8::from(current));
        if let Some(old) = imp.growing.take() {
            old.pause();
        }
        if imp.zoom.get().is_none_or(Option::is_none) || imp.growth.get() == growth {
            return;
        }
        if !animate || !self.is_mapped() {
            imp.growth.set(growth);
            self.queue_resize();
            return;
        }
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |value| {
                tile.imp().growth.set(value);
                tile.queue_resize();
            }
        ));
        let animation = adw::TimedAnimation::builder()
            .widget(self)
            .value_from(imp.growth.get())
            .value_to(growth)
            .duration(GROW)
            .easing(adw::Easing::EaseOutCubic)
            .target(&target)
            .build();
        animation.play();
        imp.growing.replace(Some(animation));
    }

    /// Move the cover, if it is an animation. Only the one of the game that is chosen does: a
    /// screen full of them would keep the processor busy.
    fn play(&self) {
        let imp = self.imp();
        let was_playing = imp.player.take().is_some();
        let Some(id) = self.item().map(|item| item.id()) else {
            return;
        };
        let covers = imp.covers.get().expect("set by new()");
        let plays =
            imp.is_current.get() && self.is_mapped() && self.settings().is_gtk_enable_animations();
        if let Some(path) = covers.animation(&id).filter(|_| plays) {
            let scale = self.scale_factor();
            let size = (COVER.0 * scale, COVER.1 * scale);
            imp.player
                .replace(Some(Player::new(path, &imp.cover, size)));
        } else if was_playing {
            // Back to the first frame
            self.show_cover(&id);
        }
    }

    fn sync(&self) {
        let Some(item) = self.item() else {
            return;
        };
        let game = item.game();
        self.imp().name.set_label(&game.name);
        self.set_tooltip_text(Some(&game.name));
        self.show_cover(&game.game_id);
        drop(game);
        self.play();
    }

    fn show_cover(&self, id: &str) {
        let imp = self.imp();
        let generation = imp.generation.get() + 1;
        imp.generation.set(generation);
        let covers = imp.covers.get().expect("set by new()").clone();
        if let Some(texture) = covers.cached(id) {
            self.set_cover(texture.as_ref());
            return;
        }
        let id = id.to_owned();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            async move {
                let is_wanted = || tile.imp().generation.get() == generation;
                // Scrolled past before its turn: decode it if it comes back
                if !is_wanted() {
                    return;
                }
                let texture = covers.load(&id).await;
                // The tile may show another game by now
                if is_wanted() {
                    tile.set_cover(texture.as_ref());
                }
            }
        ));
    }

    fn set_cover(&self, texture: Option<&gdk::Texture>) {
        self.imp().cover.set_paintable(texture);
        self.imp().name.set_visible(texture.is_none());
    }

    /// Open the menu of the game, at the pointer or over the cover.
    pub fn open_menu(&self, at: Option<(f64, f64)>) {
        let Some(item) = self.item() else {
            return;
        };
        let menu = gtk::PopoverMenu::from_model(Some(&game_menu(&item.game())));
        menu.set_parent(self);
        let (x, y) = at.unwrap_or((
            f64::from(self.width()) / 2.0,
            f64::from(self.height()) / 2.0,
        ));
        menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        menu.connect_closed(|menu| {
            // After the action of the menu, which needs it
            glib::idle_add_local_once(glib::clone!(
                #[weak]
                menu,
                move || {
                    let tile = menu.parent();
                    menu.unparent();
                    if let Some(tile) = tile {
                        let _ = tile.activate_action("win.focus-games", None);
                    }
                }
            ));
        });
        menu.popup();
    }

    /// Where it is inside of another widget.
    pub fn place_in(&self, widget: &impl IsA<gtk::Widget>) -> Option<graphene::Rect> {
        self.compute_bounds(widget)
    }
}

/// Everything that can be done with a game, but playing it.
pub fn game_menu(game: &Game) -> gio::Menu {
    let id = game.game_id.to_variant();
    let entry = |label: &str, action: &str, target: &glib::Variant| {
        let entry = gio::MenuItem::new(Some(label), None);
        entry.set_action_and_target_value(Some(action), Some(target));
        entry
    };
    let favorite = if game.favorite {
        "Remove From Favorites"
    } else {
        "Add to Favorites"
    };
    let section = gio::Menu::new();
    for (label, action) in [
        (favorite, "win.favorite"),
        ("Collections…", "win.collections"),
        ("Edit", "win.edit"),
        ("Cover…", "win.cover"),
        ("Background…", "win.background"),
        (if game.hidden { "Unhide" } else { "Hide" }, "win.hide"),
        ("Remove", "win.remove"),
    ] {
        section.append_item(&entry(label, action, &id));
    }
    let menu = gio::Menu::new();
    menu.append_section(None, &section);

    let outside = gio::Menu::new();
    if steam_id(game).is_some() {
        outside.append_item(&entry("Proton…", "win.proton", &id));
    }
    if let Some(badge) = badge(game) {
        let label = format!("Open {}", badge.client.name);
        outside.append_item(&entry(&label, "win.open-client", &id));
    }
    let web = gio::Menu::new();
    for (name, url) in WEB_SEARCHES {
        web.append_item(&entry(name, "win.web-search", &url.to_variant()));
    }
    outside.append_submenu(Some("Search on the Web"), &web);
    menu.append_section(None, &outside);
    menu
}
