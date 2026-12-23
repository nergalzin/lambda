//! The page of a game.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib, pango};

use crate::animation::Player;
use crate::artwork::{Backdrop, COVER};
use crate::covers::Covers;
use crate::dates;
use crate::online::protondb::Ratings;
use crate::platform::{Icon, badge};
use crate::playtime;
use crate::ui::card::show_rating;
use crate::ui::item::GameItem;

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

pub struct Details {
    pub page: adw::NavigationPage,
    pub title: gtk::Label,
    pub developer: gtk::Label,
    pub dates: gtk::Label,
    pub play: gtk::Button,
    pub hide: gtk::Button,
    pub favorite: gtk::Button,
    pub client: gtk::Button,
    pub rating: gtk::Button,
    pub backdrop: gtk::Picture,
    pub cover: gtk::Picture,
    player: RefCell<Option<Player>>,
    ratings: Rc<Ratings>,
    /// To know when the rating of the game arrives
    changed: RefCell<Option<(GameItem, glib::SignalHandlerId)>>,
    /// Every button, to give them the game they act on
    buttons: Vec<gtk::Button>,
    item: RefCell<Option<GameItem>>,
    tint: RefCell<Option<Backdrop>>,
    generation: Cell<u64>,
}

impl Details {
    /// `narrow` applies to windows with no room for the cover beside the text.
    pub fn new(narrow: &adw::Breakpoint, ratings: &Rc<Ratings>) -> Rc<Self> {
        let label = |classes: &[&str], characters| {
            gtk::Label::builder()
                .halign(gtk::Align::Start)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(pango::WrapMode::WordChar)
                .max_width_chars(characters)
                .css_classes(classes.to_vec())
                .build()
        };
        let button = |icon: &str, tooltip: &str, action: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .action_name(action)
                .css_classes(["raised", "circular"])
                .build()
        };

        let title = label(&["title-1"], 24);
        let developer = label(&["heading"], 36);
        developer.set_margin_top(6);
        let dates = label(&[], 48);
        dates.set_margin_top(15);

        let play = gtk::Button::builder()
            .label("Play")
            .action_name("win.launch")
            .css_classes(["pill", "suggested-action"])
            .build();
        let edit = button("document-edit-symbolic", "Edit", "win.edit");
        let hide = button("view-conceal-symbolic", "Hide", "win.hide");
        let remove = button("user-trash-symbolic", "Remove", "win.remove");
        let client = button("", "", "win.open-client");
        let web = gio::Menu::new();
        for (name, url) in WEB_SEARCHES {
            let entry = gio::MenuItem::new(Some(name), None);
            entry.set_action_and_target_value(Some("win.web-search"), Some(&url.to_variant()));
            web.append_item(&entry);
        }
        let web_menu = gio::Menu::new();
        web_menu.append_section(Some("Search on…"), &web);
        let search = gtk::MenuButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text("Search on the Web")
            .menu_model(&web_menu)
            .css_classes(["raised", "circular"])
            .build();
        let small = gtk::Box::builder()
            .spacing(6)
            .valign(gtk::Align::Center)
            .build();
        let favorite = button("non-starred-symbolic", "", "win.favorite");
        let collections = button("user-bookmarks-symbolic", "Collections", "win.collections");
        for widget in [&favorite, &collections, &edit, &hide, &remove, &client] {
            small.append(widget);
        }
        small.append(&search);
        let toolbar = gtk::Box::builder().spacing(15).margin_top(24).build();
        toolbar.append(&play);
        toolbar.append(&small);

        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .build();
        for widget in [&title, &developer, &dates] {
            text.append(widget);
        }
        let rating = gtk::Button::builder()
            .halign(gtk::Align::Start)
            .margin_top(15)
            .action_name("win.protondb")
            .action_target(&"".to_variant())
            .visible(false)
            .build();
        text.append(&rating);
        text.append(&toolbar);

        let cover = gtk::Picture::builder()
            .width_request(COVER.0)
            .height_request(COVER.1)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .content_fit(gtk::ContentFit::Cover)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["card"])
            .build();
        let content = gtk::Box::builder()
            .spacing(48)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();
        // The image must not make it bigger
        let cover_frame = adw::Clamp::builder()
            .maximum_size(COVER.0)
            .child(&cover)
            .build();
        content.append(&cover_frame);
        content.append(&text);

        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&content)
                .build(),
        ));
        let backdrop = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Fill)
            .can_target(false)
            .build();
        let overlay = gtk::Overlay::builder()
            .child(&backdrop)
            .css_classes(["details"])
            .build();
        overlay.add_overlay(&view);
        overlay.set_measure_overlay(&view, true);

        let vertical = gtk::Orientation::Vertical.to_value();
        let center = gtk::Align::Center.to_value();
        narrow.add_setter(&content, "orientation", Some(&vertical));
        narrow.add_setter(&content, "spacing", Some(&24.to_value()));
        narrow.add_setter(&toolbar, "orientation", Some(&vertical));
        for widget in [&title, &developer, &dates] {
            narrow.add_setter(widget, "halign", Some(&center));
            narrow.add_setter(
                widget,
                "justify",
                Some(&gtk::Justification::Center.to_value()),
            );
        }
        narrow.add_setter(&play, "halign", Some(&center));
        narrow.add_setter(&rating, "halign", Some(&center));
        narrow.add_setter(&small, "halign", Some(&center));

        let this = Rc::new(Self {
            page: adw::NavigationPage::builder()
                .title("Game Details")
                .child(&overlay)
                .build(),
            title,
            developer,
            dates,
            buttons: vec![
                play.clone(),
                favorite.clone(),
                collections,
                edit,
                hide.clone(),
                remove,
                client.clone(),
                rating.clone(),
            ],
            rating,
            favorite,
            player: RefCell::default(),
            ratings: ratings.clone(),
            changed: RefCell::default(),
            play,
            hide,
            client,
            backdrop,
            cover,
            item: RefCell::default(),
            tint: RefCell::default(),
            generation: Cell::default(),
        });
        let update_tint = glib::clone!(
            #[weak]
            this,
            move |_: &adw::StyleManager| this.apply_tint()
        );
        let style = adw::StyleManager::default();
        style.connect_dark_notify(update_tint.clone());
        style.connect_high_contrast_notify(update_tint);

        let delete = gtk::ShortcutController::new();
        delete.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Delete"),
            Some(gtk::CallbackAction::new(glib::clone!(
                #[weak]
                this,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |page, _| {
                    if let Some(item) = this.item() {
                        let _ = page.activate_action("win.remove", Some(&item.id().to_variant()));
                    }
                    glib::Propagation::Stop
                }
            ))),
        ));
        this.page.add_controller(delete);

        // An animated cover only moves while it can be seen
        this.page.connect_hidden(glib::clone!(
            #[weak]
            this,
            move |_| {
                this.player.take();
                this.stop_listening();
            }
        ));
        this
    }

    pub fn item(&self) -> Option<GameItem> {
        self.item.borrow().clone()
    }

    pub fn show(self: &Rc<Self>, item: &GameItem, covers: &Rc<Covers>) {
        self.item.replace(Some(item.clone()));
        let game = item.game();
        let id = game.game_id.to_variant();
        for button in &self.buttons {
            button.set_action_target_value(Some(&id));
        }

        self.page.set_title(&game.name);
        self.title.set_label(&game.name);
        self.developer
            .set_label(game.developer.as_deref().unwrap_or_default());
        self.developer.set_visible(game.developer.is_some());
        let (icon, tooltip) = if game.favorite {
            ("starred-symbolic", "Remove From Favorites")
        } else {
            ("non-starred-symbolic", "Add to Favorites")
        };
        self.favorite.set_icon_name(icon);
        self.favorite.set_tooltip_text(Some(tooltip));
        let (icon, tooltip) = if game.hidden {
            ("view-reveal-symbolic", "Unhide")
        } else {
            ("view-conceal-symbolic", "Hide")
        };
        self.hide.set_icon_name(icon);
        self.hide.set_tooltip_text(Some(tooltip));

        let badge = badge(&game);
        self.client.set_visible(badge.is_some());
        if let Some(badge) = badge {
            self.client.set_icon_name(match badge.icon {
                Icon::Named(name) => name,
                // The consoles are white, for the dark badges of the covers
                Icon::Resource(_) => "applications-games-symbolic",
            });
            let tooltip = format!("Open {}", badge.client.name);
            self.client.set_tooltip_text(Some(&tooltip));
        }
        self.load_images(game.game_id.clone(), covers.clone());
        drop(game);

        self.stop_listening();
        self.show_rating(item);
        self.show_dates(item);
        let handler = item.connect_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |item| {
                this.show_rating(item);
                this.show_dates(item);
            }
        ));
        self.changed.replace(Some((item.clone(), handler)));
        self.ratings.request(item);
    }

    fn show_dates(&self, item: &GameItem) {
        let game = item.game();
        let last_played = match game.last_played {
            0 => "Never".into(),
            date => dates::relative(date),
        };
        let mut text = format!("Last played: {last_played}");
        if game.added != 0 {
            text = format!("Added: {}   {text}", dates::relative(game.added));
        }
        if item.playtime() > 0 {
            text = format!("{text}\nPlay time: {}", playtime::describe(item.playtime()));
        }
        self.dates.set_label(&text);
    }

    fn show_rating(&self, item: &GameItem) {
        show_rating(&self.rating, self.ratings.get(&item.game()).as_ref());
    }

    fn stop_listening(&self) {
        if let Some((item, handler)) = self.changed.take() {
            item.disconnect(handler);
        }
    }

    fn load_images(self: &Rc<Self>, id: String, covers: Rc<Covers>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let cached = covers.cached(&id).flatten();
        self.cover
            .set_paintable(cached.as_ref().or(covers.placeholder()));
        self.player.take();
        self.tint.replace(None);
        self.backdrop.set_paintable(gtk::gdk::Paintable::NONE);

        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let texture = match cached {
                Some(texture) => Some(texture),
                None => covers.load(&id).await,
            };
            let backdrop = covers.backdrop(&id).await;
            // Another game may be open by now
            let Some(this) = this
                .upgrade()
                .filter(|this| this.generation.get() == generation)
            else {
                return;
            };
            if texture.is_some() {
                this.cover.set_paintable(texture.as_ref());
            }
            this.backdrop
                .set_paintable(backdrop.as_ref().map(|backdrop| &backdrop.texture));
            this.tint.replace(backdrop);
            this.apply_tint();
            if let Some(path) = covers.animation(&id)
                && this.page.is_mapped()
                && this.page.settings().is_gtk_enable_animations()
            {
                let scale = this.cover.scale_factor();
                let size = (COVER.0 * scale, COVER.1 * scale);
                this.player
                    .replace(Some(Player::new(path, &this.cover, size)));
            }
        });
    }

    /// Dim the backdrop as much as its text needs, in light and dark mode.
    fn apply_tint(&self) {
        let style = adw::StyleManager::default();
        if let Some(backdrop) = self.tint.borrow().as_ref() {
            self.backdrop.set_opacity(if style.is_high_contrast() {
                0.3
            } else if style.is_dark() {
                backdrop.opacity_dark
            } else {
                backdrop.opacity_light
            });
        }
    }
}
