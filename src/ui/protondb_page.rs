//! The reports of ProtonDB about a game, and the launch options people used.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::dates;
use crate::online::protondb::Rating;
use crate::online::protondb_reports::{self, GameReports, LaunchOption, Report};
use crate::online::{Failure, Services, steam_id};
use crate::ui::directions;
use crate::ui::item::GameItem;

/// Every card has many widgets: not all of them at once
const PAGE: usize = 25;
const BEST: usize = 5;

type Apply = Box<dyn Fn(&GameItem, &str)>;
type Explain = Box<dyn Fn(&str)>;

pub struct ProtonDbPage {
    pub widget: adw::ToolbarView,
    title: adw::WindowTitle,
    pub name: gtk::Label,
    pub tier: gtk::Label,
    back: gtk::Button,
    /// To the page of the game, in the browser
    pub site: gtk::LinkButton,
    pages: gtk::Stack,
    status: adw::StatusPage,
    scrolled: gtk::ScrolledWindow,
    summary: gtk::Label,
    options: gtk::Box,
    cards: gtk::Box,
    pub more: gtk::Button,
    services: Services,
    cache: RefCell<HashMap<String, Rc<GameReports>>>,
    shown: RefCell<Option<Rc<GameReports>>>,
    item: RefCell<Option<GameItem>>,
    count: Cell<usize>,
    generation: Cell<u64>,
    apply: OnceCell<Apply>,
    explain: OnceCell<Explain>,
}

impl ProtonDbPage {
    pub fn new(services: Services) -> Rc<Self> {
        let title = adw::WindowTitle::new("", "");
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .action_name("win.back-to-library")
            .build();
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        header.pack_start(&back);
        let site = gtk::LinkButton::with_label("https://www.protondb.com", "View on ProtonDB");
        // A button as the others, not a text with a line under it
        site.set_css_classes(&["flat"]);
        header.pack_end(&site);

        let column = |spacing| {
            gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(spacing)
                .build()
        };
        // As ProtonDB shows it: the name of the game over its tier
        let name = label("", &["game-title"]);
        let tier = label("", &["tier"]);
        tier.set_halign(gtk::Align::Center);
        let summary = label("", &["about"]);
        for label in [&name, &tier, &summary] {
            label.set_xalign(0.5);
            label.set_justify(gtk::Justification::Center);
        }
        let (options, cards) = (column(8), column(12));
        let more = gtk::Button::builder()
            .label("Show More")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        let body = column(18);
        body.add_css_class("body");
        body.append(&name);
        body.append(&tier);
        body.append(&summary);
        body.append(&options);
        body.append(&cards);
        body.append(&more);
        let clamp = adw::Clamp::builder().maximum_size(920).child(&body).build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let status = adw::StatusPage::new();
        let pages = gtk::Stack::builder().vexpand(true).build();
        pages.add_named(&adw::Spinner::new(), Some("loading"));
        pages.add_named(&status, Some("status"));
        pages.add_named(&scrolled, Some("reports"));
        let widget = adw::ToolbarView::new();
        widget.add_css_class("reports");
        widget.add_top_bar(&header);
        widget.set_content(Some(&pages));

        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            widget,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gdk::Key::Escape {
                    return glib::Propagation::Proceed;
                }
                let _ = widget.activate_action("win.back-to-library", None);
                glib::Propagation::Stop
            }
        ));
        widget.add_controller(keys);

        let this = Rc::new(Self {
            widget,
            title,
            name,
            tier,
            back,
            site,
            pages,
            status,
            scrolled,
            summary,
            options,
            cards,
            more,
            services,
            cache: RefCell::default(),
            shown: RefCell::default(),
            item: RefCell::default(),
            count: Cell::default(),
            generation: Cell::default(),
            apply: OnceCell::new(),
            explain: OnceCell::new(),
        });
        // The name goes to the bar when it is not seen anymore
        this.scrolled
            .vadjustment()
            .connect_value_changed(glib::clone!(
                #[weak]
                this,
                move |_| this.sync_title()
            ));
        this.pages.connect_visible_child_notify(glib::clone!(
            #[weak]
            this,
            move |_| this.sync_title()
        ));
        this.more.connect_clicked(glib::clone!(
            #[weak]
            this,
            move |_| {
                let first = this.count.get();
                this.show_more();
                // The button may be gone
                if let Some(card) = this.cards.observe_children().item(first as u32) {
                    card.downcast::<gtk::Widget>().unwrap().grab_focus();
                }
            }
        ));
        this
    }

    /// What to do with launch options the user wants in the game.
    pub fn connect_apply(&self, apply: impl Fn(&GameItem, &str) + 'static) {
        let _ = self.apply.set(Box::new(apply));
    }

    pub fn connect_explain(&self, explain: impl Fn(&str) + 'static) {
        let _ = self.explain.set(Box::new(explain));
    }

    fn sync_title(&self) {
        let is_seen = self.pages.visible_child_name().as_deref() == Some("reports")
            // At the top it is, also before it has a size
            && self.scrolled.vadjustment().value() < f64::from(self.name.height().max(1));
        let name = self.name.label();
        self.title.set_title(if is_seen { "" } else { &name });
    }

    pub fn load(self: &Rc<Self>, item: &GameItem, rating: &Rating) {
        let app_id = rating.steam_id.as_str();
        self.name.set_label(&item.game().name);
        self.tier.set_label(&rating.name.to_uppercase());
        self.tier.set_css_classes(&["tier", rating.tier]);
        self.site.set_uri(&rating.url());
        self.site.set_visited(false);
        self.sync_title();
        self.item.replace(Some(item.clone()));
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let cached = self.cache.borrow().get(app_id).cloned();
        if let Some(cached) = cached {
            return self.show(cached);
        }
        self.pages.set_visible_child_name("loading");
        let (services, app_id) = (self.services.clone(), app_id.to_owned());
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let id = app_id.clone();
            let result = gio::spawn_blocking(move || protondb_reports::fetch(&services, &id))
                .await
                .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
            // Another game may have been opened meanwhile
            let Some(this) = this.upgrade().filter(|t| t.generation.get() == generation) else {
                return;
            };
            match result {
                Ok(game) => {
                    let game = Rc::new(game);
                    this.cache.borrow_mut().insert(app_id, game.clone());
                    this.show(game);
                }
                Err(Failure::NotFound) => this.say(
                    "No Reports Yet",
                    "They come from the export ProtonDB makes every month.",
                ),
                Err(_) => this.say("Couldn't Get the Reports", "Try again later."),
            }
        });
    }

    fn say(&self, title: &str, description: &str) {
        self.status.set_title(title);
        self.status.set_description(Some(description));
        self.pages.set_visible_child_name("status");
    }

    fn show(self: &Rc<Self>, game: Rc<GameReports>) {
        clear(&self.options);
        clear(&self.cards);
        self.count.set(0);
        let percent = game.works * 100 / game.total.max(1);
        self.summary.set_label(&format!(
            "It works in {percent}% of {} reports. From the monthly export of ProtonDB.",
            game.total
        ));
        let best: Vec<_> = game
            .launch_options
            .iter()
            .filter(|option| option.works > 0 && option.ready().is_some())
            .take(BEST)
            .collect();
        self.options.set_visible(!best.is_empty());
        if !best.is_empty() {
            self.options
                .append(&label("Launch options that worked", &["heading"]));
        }
        for option in best {
            let line = self.option_line(option);
            let used = match option.reports {
                1 => "1 report".into(),
                reports => format!("{} of {reports} reports", option.works),
            };
            let used = label(&used, &["quiet"]);
            used.set_wrap(false);
            line.insert_child_after(&used, line.first_child().as_ref());
            self.options.append(&line);
        }
        self.shown.replace(Some(game));
        self.show_more();
        self.scrolled.vadjustment().set_value(0.0);
        self.pages.set_visible_child_name("reports");
    }

    fn show_more(self: &Rc<Self>) {
        let Some(game) = self.shown.borrow().clone() else {
            return;
        };
        let start = self.count.get();
        for report in game.reports.iter().skip(start).take(PAGE) {
            self.cards.append(&self.card(report, &game));
        }
        self.count.set((start + PAGE).min(game.reports.len()));
        self.more.set_visible(self.count.get() < game.reports.len());
    }

    /// The text of launch options, with what can be done with them.
    fn option_line(self: &Rc<Self>, option: &LaunchOption) -> gtk::Box {
        let line = gtk::Box::builder()
            .spacing(8)
            .css_classes(["launch-option"])
            .build();
        let text = option.ready().unwrap_or_else(|| option.text.clone());
        let shown = label(&text, &["monospace"]);
        shown.set_hexpand(true);
        // A hyphen where the line is cut would look like a part of it
        let whole = pango::AttrList::new();
        whole.insert(pango::AttrInt::new_insert_hyphens(false));
        shown.set_attributes(Some(&whole));
        line.append(&shown);
        let help = gtk::Button::builder()
            .icon_name("help-about-symbolic")
            .tooltip_text("What These Do")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        help.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            text,
            move |_| {
                if let Some(explain) = this.explain.get() {
                    explain(&text);
                }
            }
        ));
        line.append(&help);
        let copy = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text("Copy")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        copy.connect_clicked(glib::clone!(
            #[strong]
            text,
            move |button| {
                button.clipboard().set_text(&text);
                button.set_icon_name("object-select-symbolic");
                let button = button.downgrade();
                glib::timeout_add_seconds_local_once(2, move || {
                    if let Some(button) = button.upgrade() {
                        button.set_icon_name("edit-copy-symbolic");
                    }
                });
            }
        ));
        line.append(&copy);
        let item = self.item.borrow().clone();
        let Some(item) = item.filter(|item| steam_id(&item.game()).is_some()) else {
            return line;
        };
        if option.ready().is_some() {
            let apply = gtk::Button::builder()
                .label("Apply…")
                .valign(gtk::Align::Center)
                .build();
            apply.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    if let Some(apply) = this.apply.get() {
                        apply(&item, &text);
                    }
                }
            ));
            line.append(&apply);
        }
        line
    }

    fn card(self: &Rc<Self>, report: &Report, game: &GameReports) -> gtk::Box {
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            // The controller goes from one to the next
            .focusable(true)
            .css_classes(["report"])
            .build();
        let top = gtk::Box::builder().spacing(10).build();
        let (verdict, class) = if report.works {
            ("Works", "works")
        } else {
            ("Does Not Work", "broken")
        };
        for (text, class) in [
            (verdict, class),
            (&proton(report), "with"),
            (device(&report.device), "quiet"),
        ] {
            let label = label(text, &[class]);
            label.set_wrap(false);
            label.set_visible(!text.is_empty());
            top.append(&label);
        }
        let date = label(&dates::relative(report.time), &["quiet"]);
        date.set_wrap(false);
        date.set_hexpand(true);
        date.set_xalign(1.0);
        top.append(&date);
        card.append(&top);

        for text in [&report.summary, &report.notes, &report.tweak_notes] {
            if !text.is_empty() {
                card.append(&label(text, &[]));
            }
        }
        if !report.launch_options.is_empty() {
            let known = game
                .launch_options
                .iter()
                .find(|option| option.text == report.launch_options);
            let option = known.cloned().unwrap_or_else(|| LaunchOption {
                text: report.launch_options.clone(),
                problems: vec!["unknown".into()],
                ..LaunchOption::default()
            });
            card.append(&self.option_line(&option));
            if let Some(warning) = option.warning() {
                card.append(&label(warning, &["caution"]));
            }
        }
        let (told, only_named): (Vec<_>, Vec<_>) =
            report.faults.iter().partition(|(_, said)| !said.is_empty());
        let mut faults: Vec<_> = told
            .iter()
            .map(|(name, said)| format!("{}: {said}", words(name, true)))
            .collect();
        if !only_named.is_empty() {
            let names: Vec<_> = only_named
                .iter()
                .map(|(name, _)| words(name, false))
                .collect();
            faults.push(format!("Problems: {}", names.join(", ")));
        }
        if !report.tweaks.is_empty() {
            let names: Vec<_> = report
                .tweaks
                .iter()
                .map(|name| words(name, false))
                .collect();
            faults.push(format!("Changed: {}", names.join(", ")));
        }
        if !faults.is_empty() {
            card.append(&label(&faults.join("\n"), &["details"]));
        }
        // The rest of the name of a GPU is about its driver
        let gpu = report.gpu.split(" (").next().unwrap_or_default();
        let computer: Vec<_> = [&report.os, &report.cpu, gpu, &report.driver, &report.ram]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        if !computer.is_empty() {
            card.append(&label(&computer.join(" · "), &["quiet"]));
        }
        card
    }

    pub fn grab_focus(&self) {
        self.back.grab_focus();
    }

    /// Up and down go over the cards and what can be pressed in them, in order. GTK would stay in
    /// a column of buttons.
    pub fn move_focus(&self, direction: gtk::DirectionType) {
        let step = match direction {
            gtk::DirectionType::Up => -1,
            gtk::DirectionType::Down => 1,
            _ => {
                let line = self.stops().into_iter().find_map(|stop| {
                    let line = stop.parent()?;
                    (line.has_css_class("launch-option") && line.focus_child().is_some())
                        .then_some(line)
                });
                // The buttons of a line, and then the header bar, as in the other pages
                if !line.is_some_and(|line| line.child_focus(direction)) {
                    directions::move_focus(&self.widget, direction);
                }
                return;
            }
        };
        let stops = self.stops();
        // Any button of a line is the line
        let now = stops.iter().position(|stop| {
            stop.has_focus()
                || stop.parent().is_some_and(|line| {
                    line.has_css_class("launch-option") && line.focus_child().is_some()
                })
        });
        let next = now.map_or(0, |now| now.saturating_add_signed(step));
        if let Some(stop) = stops.get(next) {
            stop.grab_focus();
        }
    }

    fn stops(&self) -> Vec<gtk::Widget> {
        let mut stops = vec![self.back.clone().upcast(), self.site.clone().upcast()];
        if self.pages.visible_child_name().as_deref() != Some("reports") {
            return stops;
        }
        stops.extend(children(&self.options).filter_map(|line| button(&line)));
        for card in children(&self.cards) {
            let button = children(&card).find_map(|line| button(&line));
            stops.push(card);
            stops.extend(button);
        }
        if self.more.is_visible() {
            stops.push(self.more.clone().upcast());
        }
        stops
    }
}

fn children(parent: &impl IsA<gtk::Widget>) -> std::vec::IntoIter<gtk::Widget> {
    let first = parent.as_ref().first_child();
    std::iter::successors(first, gtk::prelude::WidgetExt::next_sibling)
        .collect::<Vec<_>>()
        .into_iter()
}

/// The most important one of launch options, which is the last.
fn button(line: &gtk::Widget) -> Option<gtk::Widget> {
    line.last_child()
        .filter(|_| line.has_css_class("launch-option"))
}

fn clear(parent: &gtk::Box) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .css_classes(classes.to_vec())
        .build()
}

fn device(name: &str) -> &str {
    match name {
        "steam_deck" => "Steam Deck",
        "handheld" => "Handheld",
        _ => "",
    }
}

fn proton(report: &Report) -> String {
    let version = report.proton.as_str();
    let name = match report.variant.as_str() {
        "native" => return "Native".into(),
        "ge" => "GE-Proton",
        "experimental" => return "Proton Experimental".into(),
        _ if version.is_empty() => return String::new(),
        _ => "Proton",
    };
    if version.starts_with(|first: char| first.is_ascii_digit()) {
        format!("{name} {version}")
    } else if version.is_empty() {
        name.into()
    } else {
        version.into()
    }
}

/// "save game" for `save_game`, and "config change" for `configChange`.
fn words(name: &str, is_first: bool) -> String {
    let mut text = String::new();
    for character in name.chars() {
        if character == '_' {
            text.push(' ');
        } else if text.is_empty() && is_first {
            text.extend(character.to_uppercase());
        } else {
            if character.is_uppercase() {
                text.push(' ');
            }
            text.extend(character.to_lowercase());
        }
    }
    text
}
