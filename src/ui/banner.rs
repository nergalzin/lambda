//! The banner on top of the library: the game under the pointer or with the focus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{glib, pango};

use crate::covers::Covers;
use crate::dates;
use crate::online::protondb::Ratings;
use crate::platform::{Icon, badge};
use crate::playtime;
use crate::ui::card::show_rating;
use crate::ui::item::GameItem;

const HEIGHT: i32 = 190;
const NARROW_HEIGHT: i32 = 170;

pub struct Banner {
    pub widget: gtk::Overlay,
    pub title: gtk::Label,
    pub subtitle: gtk::Label,
    pub play: gtk::Button,
    pub details: gtk::Button,
    pub client: gtk::Button,
    pub rating: gtk::Button,
    cover: gtk::Picture,
    backdrop: gtk::Picture,
    covers: Rc<Covers>,
    ratings: Rc<Ratings>,
    /// The game that is shown, and what tells that it changed
    shown: RefCell<Option<(GameItem, glib::SignalHandlerId)>>,
    generation: Cell<u64>,
}

impl Banner {
    /// `narrow` applies to windows with no room for the cover and the buttons side by side.
    pub fn new(covers: &Rc<Covers>, ratings: &Rc<Ratings>, narrow: &adw::Breakpoint) -> Rc<Self> {
        let label = |class: &str| {
            gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(pango::EllipsizeMode::End)
                .css_classes([class])
                .build()
        };
        let button = |action: &str, classes: &[&str]| {
            gtk::Button::builder()
                .action_name(action)
                .action_target(&"".to_variant())
                .valign(gtk::Align::Center)
                .css_classes(classes.to_vec())
                .build()
        };
        let title = label("title-1");
        let subtitle = label("dimmed");
        let client = button("win.open-client", &["client"]);
        let rating = button("win.protondb", &[]);
        rating.set_visible(false);
        let pills = gtk::Box::builder().spacing(8).margin_top(8).build();
        pills.append(&client);
        pills.append(&rating);
        let info = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .spacing(4)
            .build();
        info.append(&title);
        info.append(&subtitle);
        info.append(&pills);

        let play = button("win.launch", &["pill", "suggested-action"]);
        play.set_label("Play");
        let details = button("win.details", &["pill"]);
        details.set_label("Details");
        let actions = gtk::Box::builder()
            .spacing(8)
            .valign(gtk::Align::Center)
            .build();
        actions.append(&play);
        actions.append(&details);

        let cover = gtk::Picture::builder()
            .width_request(100)
            .height_request(150)
            .valign(gtk::Align::Center)
            .content_fit(gtk::ContentFit::Cover)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["card"])
            .build();
        // The image must not make it bigger
        let cover_frame = adw::Clamp::builder()
            .maximum_size(100)
            .child(&cover)
            .build();
        let content = gtk::Box::builder()
            .spacing(20)
            .margin_start(20)
            .margin_end(20)
            .build();
        content.append(&cover_frame);
        content.append(&info);
        content.append(&actions);

        let backdrop = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_target(false)
            .css_classes(["backdrop"])
            .build();
        let veil = gtk::Box::builder()
            .can_target(false)
            .css_classes(["veil"])
            .build();
        // Only this gives the banner its height: the image would give its own
        let size = gtk::Box::builder().height_request(HEIGHT).build();
        let widget = gtk::Overlay::builder()
            .child(&size)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["banner"])
            .build();
        for layer in [
            backdrop.upcast_ref::<gtk::Widget>(),
            veil.upcast_ref(),
            content.upcast_ref(),
        ] {
            widget.add_overlay(layer);
        }

        narrow.add_setter(&cover_frame, "visible", Some(&false.to_value()));
        narrow.add_setter(
            &content,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        narrow.add_setter(&content, "spacing", Some(&12.to_value()));
        narrow.add_setter(&content, "valign", Some(&gtk::Align::Center.to_value()));
        narrow.add_setter(&size, "height-request", Some(&NARROW_HEIGHT.to_value()));

        Rc::new(Self {
            widget,
            title,
            subtitle,
            play,
            details,
            client,
            rating,
            cover,
            backdrop,
            covers: covers.clone(),
            ratings: ratings.clone(),
            shown: RefCell::default(),
            generation: Cell::default(),
        })
    }

    pub fn item(&self) -> Option<GameItem> {
        self.shown.borrow().as_ref().map(|(item, _)| item.clone())
    }

    pub fn show(self: &Rc<Self>, item: &GameItem) {
        if self.item().as_ref() == Some(item) {
            return;
        }
        let handler = item.connect_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |item| this.sync(item)
        ));
        if let Some((old, handler)) = self.shown.replace(Some((item.clone(), handler))) {
            old.disconnect(handler);
        }
        self.sync(item);
        self.ratings.request(item);
    }

    fn sync(self: &Rc<Self>, item: &GameItem) {
        let game = item.game();
        let id = game.game_id.to_variant();
        for button in [&self.play, &self.details, &self.client, &self.rating] {
            button.set_action_target_value(Some(&id));
        }
        self.title.set_label(&game.name);
        let played = match game.last_played {
            0 => "Never played".into(),
            date => format!("Last played: {}", dates::relative(date)),
        };
        let played = match item.playtime() {
            0 => played,
            minutes => format!("{played} · {}", playtime::describe(minutes)),
        };
        self.subtitle.set_label(&match &game.developer {
            Some(developer) => format!("{developer} · {played}"),
            None => played,
        });

        let badge = badge(&game);
        self.client.set_visible(badge.is_some());
        if let Some(badge) = badge {
            let name = badge.client.name;
            let content = gtk::Box::builder().spacing(6).build();
            if let Icon::Named(icon) = badge.icon {
                content.append(&gtk::Image::from_icon_name(icon));
            }
            content.append(&gtk::Label::new(Some(name)));
            self.client.set_child(Some(&content));
            self.client.set_tooltip_text(Some(&format!("Open {name}")));
        }
        show_rating(&self.rating, self.ratings.get(&game).as_ref());
        self.load_images(game.game_id.clone());
    }

    fn load_images(self: &Rc<Self>, id: String) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let this = Rc::downgrade(self);
        let covers = self.covers.clone();
        // The old images stay until the new ones are ready: an empty banner would blink
        glib::spawn_future_local(async move {
            let texture = match covers.cached(&id) {
                Some(texture) => texture,
                None => covers.load(&id).await,
            };
            let backdrop = covers.backdrop(&id).await;
            // It may show another game by now
            let this = this
                .upgrade()
                .filter(|this| this.generation.get() == generation);
            if let Some(this) = this {
                this.cover
                    .set_paintable(texture.as_ref().or(covers.placeholder()));
                this.backdrop
                    .set_paintable(backdrop.as_ref().map(|backdrop| &backdrop.texture));
            }
        });
    }
}
