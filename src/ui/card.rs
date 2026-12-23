//! The card of a game. The grid recycles cards: only the ones near the visible
//! rows exist, and `bind` gives them another game as the user scrolls.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, pango};

use crate::covers::Covers;
use crate::ui::item::GameItem;

pub const COVER_WIDTH: i32 = 200;
pub const COVER_HEIGHT: i32 = 300;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Card {
        pub cover: gtk::Picture,
        pub title: gtk::Label,
        pub play: gtk::Button,
        pub covers: OnceCell<Rc<Covers>>,
        pub game_id: RefCell<Option<String>>,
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
    pub fn new(covers: Rc<Covers>) -> Self {
        let card: Self = glib::Object::new();
        let _ = card.imp().covers.set(covers);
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

        imp.cover.set_size_request(COVER_WIDTH, COVER_HEIGHT);
        imp.cover.set_content_fit(gtk::ContentFit::Cover);

        imp.play.set_icon_name("media-playback-start-symbolic");
        imp.play.set_tooltip_text(Some("Play"));
        imp.play.set_action_name(Some("win.launch"));
        // The whole card is one stop for the keyboard, where Enter plays
        imp.play.set_focusable(false);
        imp.play.set_margin_start(6);
        imp.play.set_margin_top(6);
        imp.play.add_css_class("circular");
        imp.play.add_css_class("osd");

        let revealer = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .child(&imp.play)
            .build();
        let overlay = gtk::Overlay::builder().child(&imp.cover).build();
        overlay.add_overlay(&revealer);
        self.append(&overlay);

        imp.title.set_ellipsize(pango::EllipsizeMode::End);
        imp.title.set_max_width_chars(1);
        imp.title.set_hexpand(true);
        imp.title.set_xalign(0.0);
        imp.title.set_margin_top(15);
        imp.title.set_margin_bottom(15);
        imp.title.set_margin_start(12);
        imp.title.set_margin_end(12);
        self.append(&imp.title);

        let hover = gtk::EventControllerMotion::new();
        hover
            .bind_property("contains-pointer", &revealer, "reveal-child")
            .sync_create()
            .build();
        self.add_controller(hover);
    }

    pub fn bind(&self, item: &GameItem) {
        let imp = self.imp();
        let covers = imp.covers.get().expect("set by new()").clone();
        let game = item.game();
        let id = game.game_id.clone();

        imp.title.set_label(&game.name);
        imp.play.set_action_target_value(Some(&id.to_variant()));
        imp.game_id.replace(Some(id.clone()));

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
                if !card.shows(&id) {
                    return;
                }
                let texture = covers.load(&id).await;
                // The card may show another game by now
                if card.shows(&id) && texture.is_some() {
                    card.imp().cover.set_paintable(texture.as_ref());
                }
            }
        ));
    }

    pub fn unbind(&self) {
        self.imp().game_id.replace(None);
        self.imp().cover.set_paintable(gtk::gdk::Paintable::NONE);
    }

    fn shows(&self, game_id: &str) -> bool {
        self.imp().game_id.borrow().as_deref() == Some(game_id)
    }
}
