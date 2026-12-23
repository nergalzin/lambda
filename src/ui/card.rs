//! The card of a game. The grid recycles cards: only the ones near the visible
//! rows exist, and `bind` gives them another game as the user scrolls.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib, pango};

use crate::animation::Player;
use crate::artwork::COVER;
use crate::covers::Covers;
use crate::online::protondb::{Rating, Ratings};
use crate::platform::{Icon, badge};
use crate::ui::item::GameItem;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Card {
        pub cover: gtk::Picture,
        pub title: gtk::Label,
        pub star: gtk::Image,
        /// Does what a click on the card does not: play, or show the details
        pub button: gtk::Button,
        pub menu: gtk::MenuButton,
        pub platform: gtk::Button,
        pub click_launches: Cell<bool>,
        /// How well it runs on Linux
        pub rating: gtk::Button,
        pub covers: OnceCell<Rc<Covers>>,
        pub ratings: OnceCell<Rc<Ratings>>,
        /// While an animated cover moves
        pub player: RefCell<Option<Player>>,
        pub bound: RefCell<Option<(GameItem, glib::SignalHandlerId)>>,
        /// Grows with every bind and change, to drop covers that arrive late
        pub generation: Cell<u64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Card {
        const NAME: &'static str = "LambdaCard";
        type Type = super::Card;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for Card {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }
    }
    impl WidgetImpl for Card {}
    impl BoxImpl for Card {}
}

glib::wrapper! {
    pub struct Card(ObjectSubclass<imp::Card>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Card {
    pub fn new(covers: Rc<Covers>, ratings: Rc<Ratings>, click_launches: bool) -> Self {
        let card: Self = glib::Object::new();
        let imp = card.imp();
        let _ = imp.covers.set(covers);
        let _ = imp.ratings.set(ratings);
        imp.click_launches.set(click_launches);
        let (icon, tooltip) = if click_launches {
            ("help-about-symbolic", "Details")
        } else {
            ("media-playback-start-symbolic", "Play")
        };
        imp.button.set_icon_name(icon);
        imp.button.set_tooltip_text(Some(tooltip));
        card
    }

    fn build(&self) {
        let imp = self.imp();
        self.set_orientation(gtk::Orientation::Vertical);
        self.set_halign(gtk::Align::Center);
        self.set_valign(gtk::Align::Start);
        self.set_overflow(gtk::Overflow::Hidden);
        self.add_css_class("card");
        self.add_css_class("activatable");

        imp.cover.set_size_request(COVER.0, COVER.1);
        imp.cover.set_content_fit(gtk::ContentFit::Cover);
        let overlay = gtk::Overlay::builder().child(&imp.cover).build();
        self.append(&overlay);

        // The whole card is one stop for the keyboard: Enter opens it and the
        // Menu key has the rest
        for widget in [
            imp.button.upcast_ref::<gtk::Widget>(),
            imp.menu.upcast_ref(),
        ] {
            widget.add_css_class("circular");
            widget.add_css_class("osd");
            widget.set_margin_top(6);
            widget.set_margin_start(6);
            widget.set_margin_end(6);
        }
        imp.button.set_focusable(false);
        imp.menu.set_focusable(false);
        imp.menu.set_icon_name("view-more-symbolic");
        imp.menu.set_tooltip_text(Some("Game Menu"));
        // Built when opened: a menu for every card would make scrolling slow
        imp.menu.set_create_popup_func(glib::clone!(
            #[weak(rename_to = card)]
            self,
            move |button| button.set_menu_model(card.game_menu().as_ref())
        ));

        let reveal = |child: &gtk::Widget, side| {
            let revealer = gtk::Revealer::builder()
                .transition_type(gtk::RevealerTransitionType::Crossfade)
                .halign(side)
                .valign(gtk::Align::Start)
                .child(child)
                .build();
            overlay.add_overlay(&revealer);
            revealer
        };
        let revealers = [
            reveal(imp.button.upcast_ref(), gtk::Align::Start),
            reveal(imp.menu.upcast_ref(), gtk::Align::End),
        ];
        let hover = gtk::EventControllerMotion::new();
        let update = glib::clone!(
            #[weak]
            hover,
            #[weak(rename_to = menu)]
            imp.menu,
            move || {
                let shown = hover.contains_pointer() || menu.is_active();
                revealers
                    .iter()
                    .for_each(|revealer| revealer.set_reveal_child(shown));
            }
        );
        hover.connect_contains_pointer_notify(glib::clone!(
            #[strong]
            update,
            #[weak(rename_to = card)]
            self,
            move |hover| {
                update();
                card.set_playing(hover.contains_pointer());
                if hover.contains_pointer()
                    && let Some(item) = card.item()
                {
                    let _ = card.activate_action("win.point-at", Some(&item.id().to_variant()));
                }
            }
        ));
        imp.menu.connect_active_notify(glib::clone!(
            #[weak(rename_to = card)]
            self,
            move |menu| {
                update();
                if !menu.is_active() {
                    card.take_focus_back();
                }
            }
        ));
        self.add_controller(hover);

        let right_click = gtk::GestureClick::builder()
            .button(gtk::gdk::BUTTON_SECONDARY)
            .build();
        right_click.connect_pressed(glib::clone!(
            #[weak(rename_to = card)]
            self,
            move |gesture, _, _, _| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                card.open_menu();
            }
        ));
        self.add_controller(right_click);

        for class in ["circular", "osd", "platform-badge"] {
            imp.platform.add_css_class(class);
        }
        imp.platform.set_focusable(false);
        imp.platform.set_halign(gtk::Align::Start);
        imp.platform.set_valign(gtk::Align::End);
        imp.platform.set_margin_start(6);
        imp.platform.set_margin_bottom(6);
        overlay.add_overlay(&imp.platform);

        imp.rating.set_focusable(false);
        imp.rating.set_halign(gtk::Align::End);
        imp.rating.set_valign(gtk::Align::End);
        imp.rating.set_margin_end(6);
        imp.rating.set_margin_bottom(6);
        overlay.add_overlay(&imp.rating);

        imp.title.set_ellipsize(pango::EllipsizeMode::End);
        imp.title.set_max_width_chars(1);
        imp.title.set_hexpand(true);
        imp.title.set_xalign(0.0);
        imp.title.set_margin_top(15);
        imp.title.set_margin_bottom(15);
        imp.title.set_margin_start(12);
        imp.title.set_margin_end(12);
        imp.star.set_icon_name(Some("starred-symbolic"));
        imp.star.set_tooltip_text(Some("Favorite"));
        imp.star.set_margin_end(12);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.append(&imp.title);
        line.append(&imp.star);
        self.append(&line);
    }

    pub fn bind(&self, item: &GameItem) {
        let handler = item.connect_changed(glib::clone!(
            #[weak(rename_to = card)]
            self,
            move |_| card.sync()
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
        imp.menu.popdown();
        imp.player.take();
        imp.cover.set_paintable(gtk::gdk::Paintable::NONE);
    }

    pub fn item(&self) -> Option<GameItem> {
        self.imp()
            .bound
            .borrow()
            .as_ref()
            .map(|(item, _)| item.clone())
    }

    pub fn cover(&self) -> gtk::Picture {
        self.imp().cover.clone()
    }

    pub fn rating(&self) -> gtk::Button {
        self.imp().rating.clone()
    }

    pub fn open_menu(&self) {
        self.imp().menu.popup();
    }

    /// Move the cover, if it is an animation. Only the card under the pointer does: a screen
    /// full of them would keep the processor busy.
    pub fn set_playing(&self, playing: bool) {
        let imp = self.imp();
        let Some(id) = self.item().map(|item| item.id()) else {
            return;
        };
        let covers = imp.covers.get().expect("set by new()");
        let path = covers
            .animation(&id)
            .filter(|_| playing && self.settings().is_gtk_enable_animations());
        let was_playing = imp.player.take().is_some();
        if let Some(path) = path {
            let scale = self.scale_factor();
            let size = (COVER.0 * scale, COVER.1 * scale);
            imp.player
                .replace(Some(Player::new(path, &imp.cover, size)));
        } else if was_playing {
            // Back to the first frame
            self.sync();
        }
    }

    /// The menu had the focus: without it, a keyboard or a controller would start again from the
    /// first game. Something the menu opened may have it already.
    fn take_focus_back(&self) {
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = card)]
            self,
            move || {
                let focus = card.root().and_then(|root| root.focus());
                let is_lost = focus.is_none_or(|focus| focus.is_ancestor(&card));
                if let Some(cell) = card.parent().filter(|cell| is_lost && cell.is_mapped()) {
                    cell.grab_focus();
                }
            }
        ));
    }

    fn sync(&self) {
        let Some(item) = self.item() else {
            return;
        };
        let imp = self.imp();
        let game = item.game();
        let id = game.game_id.clone();
        imp.title.set_label(&game.name);
        imp.star.set_visible(game.favorite);
        let click = if imp.click_launches.get() {
            "win.details"
        } else {
            "win.launch"
        };
        for (button, action) in [
            (&imp.button, click),
            (&imp.platform, "win.open-client"),
            (&imp.rating, "win.protondb"),
        ] {
            // In this order: an action without its game is a warning
            button.set_action_target_value(Some(&id.to_variant()));
            button.set_action_name(Some(action));
        }

        let badge = badge(&game);
        imp.platform.set_visible(badge.is_some());
        if let Some(badge) = badge {
            let tooltip = format!("Open {}", badge.client.name);
            imp.platform.set_tooltip_text(Some(&tooltip));
            imp.platform.set_child(Some(&match badge.icon {
                Icon::Named(name) => gtk::Image::from_icon_name(name),
                Icon::Resource(path) => gtk::Image::from_resource(&path),
            }));
        }
        let ratings = imp.ratings.get().expect("set by new()");
        show_rating(&imp.rating, ratings.get(&game).as_ref());
        ratings.request(&item);

        // A new cover takes the place of the one that was moving
        if imp.player.take().is_some() {
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = card)]
                self,
                move || card.set_playing(true)
            ));
        }
        let generation = imp.generation.get() + 1;
        imp.generation.set(generation);
        let covers = imp.covers.get().expect("set by new()").clone();
        if let Some(texture) = covers.cached(&id) {
            imp.cover
                .set_paintable(texture.as_ref().or(covers.placeholder()));
            return;
        }
        imp.cover.set_paintable(covers.placeholder());
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = card)]
            self,
            async move {
                // Scrolled past before its turn: decode it if it comes back
                if card.imp().generation.get() != generation {
                    return;
                }
                let texture = covers.load(&id).await;
                // The card may show another game by now
                if card.imp().generation.get() == generation && texture.is_some() {
                    card.imp().cover.set_paintable(texture.as_ref());
                }
            }
        ));
    }

    fn game_menu(&self) -> Option<gio::Menu> {
        let item = self.item()?;
        let game = item.game();
        let id = game.game_id.to_variant();
        let entry = |label: &str, action: &str| {
            let entry = gio::MenuItem::new(Some(label), None);
            entry.set_action_and_target_value(Some(action), Some(&id));
            entry
        };
        let section = gio::Menu::new();
        section.append_item(&entry("Details", "win.details"));
        section.append_item(&entry(
            if game.favorite {
                "Remove From Favorites"
            } else {
                "Add to Favorites"
            },
            "win.favorite",
        ));
        section.append_item(&entry("Collections…", "win.collections"));
        section.append_item(&entry("Edit", "win.edit"));
        section.append_item(&entry(
            if game.hidden { "Unhide" } else { "Hide" },
            "win.hide",
        ));
        section.append_item(&entry("Remove", "win.remove"));
        let menu = gio::Menu::new();
        menu.append_section(None, &section);
        if let Some(badge) = badge(&game) {
            let section = gio::Menu::new();
            section.append_item(&entry(
                &format!("Open {}", badge.client.name),
                "win.open-client",
            ));
            menu.append_section(None, &section);
        }
        Some(menu)
    }
}

/// Make a button the badge of a rating, or hide it.
pub fn show_rating(button: &gtk::Button, rating: Option<&Rating>) {
    button.set_visible(rating.is_some());
    if let Some(rating) = rating {
        button.set_css_classes(&["rating", rating.tier]);
        button.set_label(rating.name);
        button.set_tooltip_text(Some(&rating.description()));
    }
}
