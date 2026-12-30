//! The game that is chosen: its name, what is known about it, and what can be done with it.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib, pango};

use crate::dates;
use crate::online::protondb::Ratings;
use crate::platform::{Icon, badge};
use crate::playtime;
use crate::ui::game_menu::{InPage, game_menu};
use crate::ui::item::GameItem;

pub struct Hero {
    pub widget: gtk::Box,
    pub title: gtk::Label,
    pub facts: gtk::Label,
    pub rating: gtk::Button,
    pub client: gtk::Button,
    pub play: gtk::Button,
    pub favorite: gtk::Button,
    pub collections: gtk::Button,
    pub more: gtk::MenuButton,
    line: gtk::Box,
    ratings: Rc<Ratings>,
    /// The game that is shown, and what tells that it changed
    shown: RefCell<Option<(GameItem, glib::SignalHandlerId)>>,
}

impl Hero {
    pub fn new(ratings: &Rc<Ratings>) -> Rc<Self> {
        let title = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(pango::WrapMode::WordChar)
            .natural_wrap_mode(gtk::NaturalWrapMode::None)
            .lines(2)
            .ellipsize(pango::EllipsizeMode::End)
            .css_classes(["game-title"])
            .build();
        let facts = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .use_markup(true)
            .css_classes(["facts"])
            .build();
        let button = |action: &str, classes: &[&str]| {
            gtk::Button::builder()
                .action_name(action)
                .action_target(&"".to_variant())
                .valign(gtk::Align::Center)
                .css_classes(classes.to_vec())
                .build()
        };
        let rating = button("win.protondb", &["flat", "fact"]);
        rating.set_visible(false);
        let client = button("win.open-client", &["flat", "fact"]);
        let line = gtk::Box::builder().spacing(10).build();
        line.append(&facts);
        line.append(&rating);
        line.append(&client);

        let play = button("win.launch", &["play"]);
        play.set_label("Play");
        let favorite = button("win.favorite", &["round"]);
        let collections = button("win.collections", &["round"]);
        collections.set_icon_name("user-bookmarks-symbolic");
        collections.set_tooltip_text(Some("Collections"));
        let more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .tooltip_text("More")
            .valign(gtk::Align::Center)
            .css_classes(["round"])
            .build();
        let actions = gtk::Box::builder()
            .spacing(8)
            .valign(gtk::Align::Center)
            .build();
        actions.append(&play);
        actions.append(&favorite);
        actions.append(&collections);
        actions.append(&more);

        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .spacing(10)
            .build();
        text.append(&title);
        text.append(&line);
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(20)
            .css_classes(["hero"])
            .build();
        widget.append(&text);
        widget.append(&actions);

        let this = Rc::new(Self {
            widget,
            title,
            facts,
            rating,
            client,
            play,
            favorite,
            collections,
            more,
            line,
            ratings: ratings.clone(),
            shown: RefCell::default(),
        });
        // Built when opened: what it says depends on the game
        this.more.set_create_popup_func(glib::clone!(
            #[weak]
            this,
            move |button| {
                let menu = this
                    .item()
                    .map(|item| game_menu(&item.game(), this.in_page()));
                button.set_popover(menu.as_ref());
            }
        ));
        this
    }

    /// One line, with the buttons on the side.
    pub fn set_small(&self, small: bool) {
        self.widget.set_orientation(if small {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        });
        self.title.set_lines(if small { 1 } else { 2 });
    }

    /// Only the menu, which has all of them, and not a button for each one.
    pub fn set_few_buttons(&self, few: bool) {
        self.favorite.set_visible(!few);
        self.collections.set_visible(!few);
    }

    /// What the menu of the game does not have to repeat.
    pub fn in_page(&self) -> InPage {
        InPage {
            quick_buttons: self.favorite.get_visible() && self.collections.get_visible(),
            client: self.line.get_visible(),
        }
    }

    pub fn set_line_visible(&self, visible: bool) {
        self.line.set_visible(visible);
    }

    pub fn item(&self) -> Option<GameItem> {
        self.shown.borrow().as_ref().map(|(item, _)| item.clone())
    }

    /// Returns whether it is another game.
    pub fn show(self: &Rc<Self>, item: Option<&GameItem>) -> bool {
        if self.item().as_ref() == item {
            return false;
        }
        let new = item.map(|item| {
            let handler = item.connect_changed(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |item| this.sync(item)
            ));
            (item.clone(), handler)
        });
        if let Some((old, handler)) = self.shown.replace(new) {
            old.disconnect(handler);
        }
        if let Some(item) = item {
            self.sync(item);
            self.ratings.request(item);
        }
        true
    }

    fn sync(&self, item: &GameItem) {
        let game = item.game();
        let id = game.game_id.to_variant();
        for button in [
            &self.play,
            &self.favorite,
            &self.collections,
            &self.client,
            &self.rating,
        ] {
            button.set_action_target_value(Some(&id));
        }
        self.title.set_label(&game.name);
        let mut facts = Vec::new();
        if let Some(developer) = &game.developer {
            facts.push(glib::markup_escape_text(developer).to_string());
        }
        if item.playtime() > 0 {
            facts.push(format!("<b>{}</b>", playtime::describe(item.playtime())));
        }
        facts.push(match game.last_played {
            0 => "Never played".into(),
            date => format!("Last played <b>{}</b>", dates::relative(date)),
        });
        // A line ends between two facts, not inside of one
        let facts: Vec<_> = facts
            .iter()
            .map(|fact| fact.replace(' ', "\u{a0}"))
            .collect();
        self.facts.set_label(&facts.join(" \u{2003}"));
        let added = (game.added != 0).then(|| format!("Added: {}", dates::relative(game.added)));
        self.facts.set_tooltip_text(added.as_deref());

        let (icon, tooltip) = if game.favorite {
            ("starred-symbolic", "Remove From Favorites")
        } else {
            ("star-outline-symbolic", "Add to Favorites")
        };
        self.favorite.set_icon_name(icon);
        self.favorite.set_tooltip_text(Some(tooltip));

        let badge = badge(&game);
        self.client.set_visible(badge.is_some());
        if let Some(badge) = badge {
            let name = badge.client.name;
            let icon = match badge.icon {
                Icon::Named(icon) => gtk::Image::from_icon_name(icon),
                Icon::Resource(path) => gtk::Image::from_resource(&path),
            };
            self.client.set_child(Some(&fact(&icon, name)));
            self.client.set_tooltip_text(Some(&format!("Open {name}")));
        }
        let rating = self.ratings.get(&game);
        self.rating.set_visible(rating.is_some());
        if let Some(rating) = rating {
            let dot = gtk::Box::builder()
                .valign(gtk::Align::Center)
                .css_classes(["dot", rating.tier])
                .build();
            self.rating.set_child(Some(&fact(&dot, rating.name)));
            self.rating.set_tooltip_text(Some(&rating.description()));
        }
    }
}

fn fact(icon: &impl IsA<gtk::Widget>, text: &str) -> gtk::Box {
    let content = gtk::Box::builder().spacing(7).build();
    content.append(icon);
    content.append(&gtk::Label::new(Some(text)));
    content
}

pub fn menu_button(icon: &str, tooltip: &str, menu: &gio::Menu) -> gtk::MenuButton {
    gtk::MenuButton::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .menu_model(menu)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build()
}
