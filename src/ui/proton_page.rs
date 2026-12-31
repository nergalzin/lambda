//! The versions of Proton: the ones in this computer, and the ones that can be installed.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::dates;
use crate::heroic_proton;
use crate::online::Failure;
use crate::online::ge_proton::{self, Version};
use crate::proton::{self, Missing, Origin, Tool};
use crate::proton_files::{self, Step};
use crate::ui::item::GameItem;
use crate::ui::proton_games::{Launcher, Only, launcher_of};
use crate::ui::window::MainWindow;

/// The answer of GitHub is good for this long: it takes 60 questions per hour.
const FRESH: Duration = Duration::from_secs(10 * 60);
const FEW: usize = 6;
const NAMES: usize = 3;
const VALVE: usize = 3;
/// Narrower than this, the tabs are under the title and the rows have no covers
const NARROW: f64 = 620.0;
/// Of each version, in the bar and beside its name
pub(super) const COLORS: [(f64, f64, f64); 12] = [
    (0.50, 0.70, 0.90),
    (0.44, 0.76, 0.64),
    (0.85, 0.65, 0.40),
    (0.88, 0.48, 0.48),
    (0.65, 0.55, 0.82),
    (0.84, 0.82, 0.42),
    (0.31, 0.72, 0.79),
    (0.88, 0.56, 0.75),
    (0.56, 0.75, 0.35),
    (0.71, 0.54, 0.42),
    (0.48, 0.53, 0.88),
    (0.66, 0.71, 0.76),
];
/// How often the files of Steam are read while the page is open
const LOOK_EVERY: Duration = Duration::from_secs(2);

type Versions = Result<Vec<Version>, Failure>;

/// A version in this computer.
#[derive(Clone)]
struct Installed {
    tool: Tool,
    size: u64,
    /// The Steam IDs of the games that use it
    apps: Vec<String>,
    /// The same, of Heroic
    heroic: Vec<String>,
    is_default: bool,
    is_heroic_default: bool,
    can_remove: bool,
    /// Without it, nobody knows which games use it
    is_known: bool,
}

impl Installed {
    fn is_chosen(&self) -> bool {
        !self.apps.is_empty() || !self.heroic.is_empty()
    }

    fn is_a_default(&self) -> bool {
        self.is_default || self.is_heroic_default
    }

    /// The number of the ones of Valve that can go, which only Steam removes.
    fn removed_by_steam(&self) -> Option<&'static str> {
        let app = proton::valve_app(&self.tool.id)?;
        (self.tool.origin == Origin::Valve && !self.is_a_default()).then_some(app)
    }

    fn is_left_over(&self) -> bool {
        self.is_known && !self.is_chosen() && (self.can_remove || self.removed_by_steam().is_some())
    }
}

/// Its size and its color.
type Part = (u64, (f64, f64, f64));

struct Download {
    id: String,
    canceled: Arc<AtomicBool>,
    part: Cell<f64>,
    unpacking: Cell<bool>,
    /// The ones that are shown now
    bar: gtk::ProgressBar,
    label: gtk::Label,
}

impl Download {
    fn sync(&self) {
        self.bar.set_fraction(self.part.get());
        self.label.set_label(&if self.unpacking.get() {
            "Unpacking…".into()
        } else {
            format!("Downloading… {:.0}%", self.part.get() * 100.0)
        });
    }
}

pub struct ProtonPage {
    pub widget: adw::ToolbarView,
    pub about: gtk::Label,
    /// One card for each version, and what can be done with it
    pub cards: gtk::Box,
    /// What is installed, and what can be
    pub tabs: [gtk::ToggleButton; 2],
    /// The room each version takes
    bar: gtk::DrawingArea,
    parts: Rc<RefCell<Vec<Part>>>,
    /// The version that stands out in the bar, and what is said of it
    marked: Rc<Cell<Option<usize>>>,
    pub caption: gtk::Label,
    /// The version whose button gets the focus when the page is ready
    pub(super) wanted: RefCell<Option<String>>,
    /// The buttons that show all the games of a version
    more_games: RefCell<Vec<(String, gtk::Button)>>,
    installed: RefCell<Vec<Installed>>,
    is_narrow: Cell<bool>,
    /// Of the rows, hidden when it is narrow
    covers: RefCell<Vec<gtk::Box>>,
    /// The ones of Valve still to be removed. Steam asks about one at a time
    leaving: RefCell<VecDeque<&'static str>>,
    back: gtk::Button,
    pub refresh: gtk::Button,
    pages: gtk::Stack,
    generation: Cell<u64>,
    /// Opened from the page with the games, which is then where Back goes
    pub(super) from_games: Cell<bool>,
    show_all: Cell<bool>,
    show_all_valve: Cell<bool>,
    /// The versions of Valve that are not here, as they are shown
    missing: RefCell<Vec<Missing>>,
    /// The ones Steam is installing
    bars: RefCell<Vec<(&'static str, gtk::ProgressBar, gtk::Label)>>,
    /// The ones that were asked to Steam, which asks the user
    asked: RefCell<HashSet<&'static str>>,
    watching: Cell<bool>,
    versions: RefCell<Option<(Instant, Versions)>>,
    download: RefCell<Option<Rc<Download>>>,
}

impl ProtonPage {
    pub fn new() -> Rc<Self> {
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .action_name("win.go-back")
            .build();
        let refresh = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Look for New Versions")
            .action_name("win.refresh-proton")
            .build();
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("", ""))
            .build();
        header.pack_start(&back);
        header.pack_end(&refresh);
        let title = label("Proton Versions", &["game-title"]);
        let about = label("", &["about"]);
        let text = column(4);
        text.set_hexpand(true);
        text.append(&title);
        text.append(&about);
        let tabs = ["Installed", "Available"].map(|name| {
            gtk::ToggleButton::builder()
                .label(name)
                .css_classes(["tab"])
                .build()
        });
        tabs[1].set_group(Some(&tabs[0]));
        tabs[0].set_active(true);
        let switcher = gtk::Box::builder()
            .homogeneous(true)
            .hexpand(false)
            .valign(gtk::Align::End)
            .css_classes(["switcher"])
            .build();
        for tab in &tabs {
            switcher.append(tab);
        }
        let top = gtk::Box::builder().spacing(16).build();
        top.append(&text);
        top.append(&switcher);
        let parts: Rc<RefCell<Vec<Part>>> = Rc::default();
        let marked: Rc<Cell<Option<usize>>> = Rc::default();
        let bar = gtk::DrawingArea::builder().content_height(10).build();
        // It keeps its height without a text
        let caption = gtk::Label::builder()
            .label(" ")
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["quiet"])
            .build();
        let room = column(6);
        room.append(&bar);
        room.append(&caption);
        bar.bind_property("visible", &room, "visible").build();
        bar.set_draw_func(glib::clone!(
            #[strong]
            parts,
            #[strong]
            marked,
            move |_, context, width, height| {
                let (width, height) = (width.into(), height.into());
                draw_parts(context, &parts.borrow(), marked.get(), width, height);
            }
        ));
        let cards = column(10);
        let body = column(18);
        body.add_css_class("body");
        body.append(&top);
        body.append(&room);
        body.append(&cards);
        let clamp = adw::Clamp::builder().maximum_size(820).child(&body).build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let pages = gtk::Stack::builder().vexpand(true).build();
        pages.add_named(&adw::Spinner::new(), Some("loading"));
        pages.add_named(&scrolled, Some("versions"));
        let widget = adw::ToolbarView::new();
        widget.add_css_class("reports");
        widget.add_top_bar(&header);
        let sized = adw::BreakpointBin::builder()
            .width_request(300)
            .height_request(200)
            .child(&pages)
            .build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            NARROW,
            adw::LengthUnit::Px,
        ));
        let vertical = gtk::Orientation::Vertical.to_value();
        narrow.add_setter(&top, "orientation", Some(&vertical));
        widget.set_content(Some(&sized));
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
                let _ = widget.activate_action("win.go-back", None);
                glib::Propagation::Stop
            }
        ));
        widget.add_controller(keys);
        let this = Rc::new(Self {
            widget,
            about,
            cards,
            tabs,
            bar,
            parts,
            marked,
            caption,
            wanted: RefCell::default(),
            more_games: RefCell::default(),
            installed: RefCell::default(),
            is_narrow: Cell::default(),
            covers: RefCell::default(),
            leaving: RefCell::default(),
            back,
            refresh,
            pages,
            generation: Cell::default(),
            from_games: Cell::default(),
            show_all: Cell::default(),
            show_all_valve: Cell::default(),
            missing: RefCell::default(),
            bars: RefCell::default(),
            asked: RefCell::default(),
            watching: Cell::default(),
            versions: RefCell::default(),
            download: RefCell::default(),
        });
        for (is_narrow, signal) in [(true, "apply"), (false, "unapply")] {
            narrow.connect_local(
                signal,
                false,
                glib::clone!(
                    #[weak]
                    this,
                    #[upgrade_or]
                    None,
                    move |_| {
                        this.is_narrow.set(is_narrow);
                        for covers in &*this.covers.borrow() {
                            covers.set_visible(!is_narrow);
                        }
                        None
                    }
                ),
            );
        }
        sized.add_breakpoint(narrow);
        this
    }

    /// Make one version stand out, or none.
    fn mark(&self, place: Option<usize>) {
        self.marked.set(place);
        let installed = self.installed.borrow();
        let text = place.and_then(|place| installed.get(place)).map(|one| {
            let games = match one.apps.len() + one.heroic.len() {
                1 => "1 game".to_owned(),
                many => format!("{many} games"),
            };
            format!(
                "{}: {}, {games}",
                one.tool.name,
                glib::format_size(one.size)
            )
        });
        self.caption.set_label(text.as_deref().unwrap_or(" "));
        self.bar.queue_draw();
    }

    fn unmark(&self, place: usize) {
        if self.marked.get() == Some(place) {
            self.mark(None);
        }
    }

    fn shows_available(&self) -> bool {
        self.tabs[1].is_active()
    }

    /// With the buttons on the back of a controller.
    pub(super) fn step(&self, step: i32) {
        let tab = &self.tabs[usize::from(step > 0)];
        tab.set_active(true);
        tab.grab_focus();
    }

    pub fn is_loading(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("loading")
    }

    pub fn is_downloading(&self) -> bool {
        self.download.borrow().is_some()
    }

    pub(super) fn grab_focus(&self) {
        let tab = &self.tabs[usize::from(self.shows_available())];
        if !tab.grab_focus() {
            self.back.grab_focus();
        }
    }

    pub(super) fn cancel(&self) {
        if let Some(download) = &*self.download.borrow() {
            download.canceled.store(true, Ordering::Relaxed);
        }
    }

    fn add(&self, widget: &impl IsA<gtk::Widget>) {
        self.cards.append(widget);
    }

    /// Rows that belong together, with a title when there is more than one group.
    fn add_group(&self, title: Option<&str>, rows: Vec<gtk::Box>) {
        if rows.is_empty() {
            return;
        }
        if let Some(title) = title {
            self.add(&label(title, &["heading", "group"]));
        }
        let group = column(0);
        group.add_css_class("versions");
        group.set_overflow(gtk::Overflow::Hidden);
        for row in rows {
            group.append(&row);
        }
        self.add(&group);
    }

    fn buttons(&self) -> Vec<gtk::Button> {
        fn find(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
            let mut child = widget.first_child();
            while let Some(widget) = child {
                child = widget.next_sibling();
                match widget.downcast::<gtk::Button>() {
                    Ok(button) => found.push(button),
                    Err(other) => find(&other, found),
                }
            }
        }
        let mut found = Vec::new();
        find(self.cards.upcast_ref(), &mut found);
        found
    }
}

impl MainWindow {
    pub fn show_proton_versions(self: &Rc<Self>) {
        self.proton_page.show_all.set(false);
        self.proton_page.show_all_valve.set(false);
        self.proton_page.asked.take();
        self.proton_page.leaving.take();
        self.proton_page.tabs[0].set_active(true);
        let from_games = self.pages.visible_child_name().as_deref() == Some("proton-games");
        self.proton_page.from_games.set(from_games);
        self.pages.set_visible_child_name("proton");
        self.proton_page.back.grab_focus();
        self.update_hints();
        self.load_proton_versions(true);
        self.watch_steam();
    }

    pub(super) fn refresh_proton_versions(self: &Rc<Self>) {
        self.proton_page.versions.take();
        self.load_proton_versions(true);
    }

    fn load_proton_versions(self: &Rc<Self>, spinner: bool) {
        let page = &self.proton_page;
        let generation = page.generation.get().wrapping_add(1);
        page.generation.set(generation);
        let is_online = self.settings.borrow().online.ge_proton;
        page.refresh.set_visible(is_online);
        if spinner {
            page.pages.set_visible_child_name("loading");
        }
        let steam = self.steam_folder();
        let heroic = self.heroic_folder();
        let system = self.places.system_data.clone();
        let known = page.versions.borrow().clone();
        let known = known.filter(|(date, answer)| answer.is_ok() && date.elapsed() < FRESH);
        let services = self.services.clone();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (sender, receiver) = async_channel::bounded(1);
            // Both at the same time: the network may be slow
            let question = (is_online && known.is_none()).then(|| {
                gio::spawn_blocking(move || {
                    let _ = sender.send_blocking(ge_proton::versions(&services));
                })
            });
            let installed = gio::spawn_blocking(move || {
                steam.map(|steam| {
                    let tools = proton::installed(&steam, &system);
                    let choices = heroic.as_deref().map(heroic_proton::choices);
                    let choices = choices.unwrap_or_default();
                    let default = heroic.as_deref().and_then(heroic_proton::default);
                    let about = |tool: Tool| {
                        let uses = |version: &heroic_proton::Version| {
                            let folder = tool.folder.as_deref();
                            folder.is_some_and(|folder| version.is_in(folder))
                        };
                        let games = choices.iter().filter(|(_, version)| uses(version));
                        let games = games.map(|(id, _)| id.clone()).collect();
                        let is_heroic_default = default.as_ref().is_some_and(uses);
                        let users = proton::users(&steam, &tool.id);
                        // Without knowing who uses it, it is not to be removed
                        let is_known = users.is_ok();
                        let (apps, is_default) = users.unwrap_or_default();
                        Installed {
                            size: tool.folder.as_deref().map_or(0, proton_files::size),
                            is_known,
                            can_remove: is_known
                                && !is_default
                                && !is_heroic_default
                                && proton_files::removable(&steam, &tool).is_some(),
                            apps,
                            heroic: games,
                            is_default,
                            is_heroic_default,
                            tool,
                        }
                    };
                    let missing = proton::missing(&steam);
                    let installed = tools.into_iter().map(about).collect::<Vec<_>>();
                    (installed, missing)
                })
            })
            .await
            .unwrap_or_default();
            let versions = match (question, known) {
                (None, known) => known,
                (Some(_), _) => {
                    let answer = receiver
                        .recv()
                        .await
                        .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
                    Some((Instant::now(), answer))
                }
            };
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.proton_page.generation.get() != generation {
                return;
            }
            this.proton_page.versions.replace(versions);
            this.fill_proton_page(installed);
        });
    }

    fn fill_proton_page(self: &Rc<Self>, found: Option<(Vec<Installed>, Vec<Missing>)>) {
        let page = &self.proton_page;
        page.pages.set_visible_child_name("versions");
        let is_found = found.is_some();
        let (installed, missing) = found.unwrap_or_default();
        page.installed.replace(installed);
        page.missing.replace(missing);
        self.draw_proton_page();
        page.tabs[0]
            .parent()
            .inspect(|tabs| tabs.set_visible(is_found));
        if !is_found {
            page.about.set_label("The library of Steam was not found.");
            while let Some(child) = page.cards.first_child() {
                page.cards.remove(&child);
            }
        }
    }

    /// The tab that is open, with what is already known.
    pub(super) fn draw_proton_page(self: &Rc<Self>) {
        let page = &self.proton_page;
        let is_here = self.pages.visible_child_name().as_deref() == Some("proton")
            && self.window.visible_dialog().is_none();
        // The button in the same place has the focus after this
        let focused = page.buttons().iter().position(|button| button.has_focus());
        let on_tab = page.tabs.iter().any(|tab| tab.has_focus());
        while let Some(child) = page.cards.first_child() {
            page.cards.remove(&child);
        }
        page.covers.take();
        page.bars.take();
        page.more_games.take();
        page.mark(None);
        let installed = page.installed.borrow().clone();
        let versions = page.versions.borrow().clone();
        let ids: Vec<_> = installed.iter().map(|one| one.tool.id.as_str()).collect();
        let new = match &versions {
            Some((_, Ok(versions))) => ge_proton::newer(versions, &ids).cloned(),
            _ => None,
        };
        let total = installed.iter().map(|one| one.size).sum();
        let mut about = vec![format!(
            "{} installed, {}",
            installed.len(),
            glib::format_size(total)
        )];
        about.extend(match (&versions, &new) {
            (Some((_, Ok(_))), Some(new)) => Some(format!("{} is available", new.tag)),
            (Some((_, Ok(_))), None) => Some("You have the newest GE-Proton".into()),
            (Some((_, Err(_))), _) => {
                Some("Couldn't look for new versions of GE-Proton. Try again later".into())
            }
            (None, _) => None,
        });
        page.about.set_label(&about.join(" · "));

        let shows_available = page.shows_available();
        page.bar.set_visible(!shows_available && total > 0);
        if shows_available {
            self.add_available(&installed, new.as_ref());
        } else {
            self.add_installed(&installed, new.as_ref());
        }
        let wanted = page.wanted.take().filter(|_| is_here);
        let more_games = page.more_games.borrow();
        let wanted = wanted.and_then(|id| more_games.iter().find(|(one, _)| *one == id));
        if let Some((_, button)) = wanted {
            button.grab_focus();
        } else if is_here && !on_tab {
            let buttons = page.buttons();
            let next = focused.and_then(|place| buttons.get(place).or(buttons.last()));
            if !next.is_some_and(|button| button.grab_focus()) {
                page.grab_focus();
            }
        }
    }

    fn add_installed(self: &Rc<Self>, installed: &[Installed], new: Option<&Version>) {
        let page = &self.proton_page;
        if let Some(new) = new.filter(|new| !has(installed, new)) {
            page.add_group(Some("New"), vec![self.version_card(new)]);
            page.add(&label("In this computer", &["heading", "group"]));
        }
        let colors = COLORS.iter().cycle();
        let parts = installed.iter().zip(colors);
        let parts = parts.map(|(one, color)| (one.size, *color)).collect();
        page.parts.replace(parts);
        page.bar.queue_draw();
        self.add_left_over(installed);
        if installed.is_empty() {
            page.add(&label("None yet.", &["details"]));
        }
        let newest = match &*page.versions.borrow() {
            Some((_, Ok(versions))) => versions.iter().find(|version| !version.is_bad).cloned(),
            _ => None,
        };
        let names = self.launcher_names();
        let mut pictures = Vec::new();
        let rows = installed.iter().zip(COLORS.iter().cycle()).enumerate();
        let rows = rows.map(|(place, (one, color))| {
            let is_newest = newest
                .as_ref()
                .is_some_and(|newest| has(std::slice::from_ref(one), newest));
            let row = self.installed_card(one, *color, is_newest, &names, &mut pictures);
            self.mark_with(&row, place);
            row
        });
        page.add_group(None, rows.collect());
        let covers = self.covers.clone();
        glib::spawn_future_local(async move {
            for (id, picture) in pictures {
                if picture.root().is_none() {
                    return;
                }
                let cover = match covers.cached(&id) {
                    Some(cover) => cover,
                    None => covers.load(&id).await,
                };
                picture.set_paintable(cover.as_ref().or(covers.placeholder()));
            }
        });
    }

    /// The version stands out while the pointer or the focus is in its row.
    fn mark_with(&self, row: &gtk::Box, place: usize) {
        let page = &self.proton_page;
        let pointer = gtk::EventControllerMotion::new();
        pointer.connect_enter(glib::clone!(
            #[weak]
            page,
            move |_, _, _| page.mark(Some(place))
        ));
        pointer.connect_leave(glib::clone!(
            #[weak]
            page,
            move |_| page.unmark(place)
        ));
        row.add_controller(pointer);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak]
            page,
            move |_| page.mark(Some(place))
        ));
        focus.connect_leave(glib::clone!(
            #[weak]
            page,
            move |_| page.unmark(place)
        ));
        row.add_controller(focus);
    }

    /// The end of the list of games, which opens all of them.
    fn more_games(self: &Rc<Self>, one: &Installed, others: usize) -> gtk::Button {
        let more = gtk::Button::builder()
            .label(format!("and {others} more"))
            .valign(gtk::Align::Start)
            .css_classes(["more-games"])
            .build();
        let name = format!("All the games with {}", one.tool.name);
        more.set_tooltip_text(Some(&name));
        more.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            one,
            move |_| {
                let steam = one.apps.iter().map(|app| (Launcher::Steam, app.clone()));
                let heroic = one.heroic.iter().map(|app| (Launcher::Heroic, app.clone()));
                this.show_games_of_version(Only {
                    id: one.tool.id.clone(),
                    name: one.tool.name.clone(),
                    games: steam.chain(heroic).collect(),
                });
            }
        ));
        let mut all = self.proton_page.more_games.borrow_mut();
        all.push((one.tool.id.clone(), more.clone()));
        more
    }

    /// What can go without changing any game.
    fn add_left_over(self: &Rc<Self>, installed: &[Installed]) {
        let left: Vec<_> = installed.iter().filter(|one| one.is_left_over()).collect();
        let size = left.iter().map(|one| one.size).sum::<u64>();
        if size == 0 {
            return;
        }
        let free = button(&format!("Free Up {}…", glib::format_size(size)));
        free.add_css_class("strong");
        let left: Vec<Installed> = left.into_iter().cloned().collect();
        let names: Vec<_> = left.iter().map(|one| one.tool.name.as_str()).collect();
        let title = match left.len() {
            1 => "1 version that no game chose".to_owned(),
            many => format!("{many} versions that no game chose"),
        };
        let row = card(&title, &[&names.join(", ")], &[free.clone().upcast()]);
        free.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.ask_free_up(&left);
            }
        ));
        self.proton_page.add_group(None, vec![row]);
    }

    fn add_available(self: &Rc<Self>, installed: &[Installed], new: Option<&Version>) {
        let page = &self.proton_page;
        if !self.settings.borrow().online.ge_proton {
            let turn_on = button("Turn On");
            turn_on.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| {
                    this.settings.borrow_mut().online.ge_proton = true;
                    this.save_settings();
                    this.load_proton_versions(true);
                }
            ));
            let row = card(
                "Look for new versions",
                &[
                    "It asks GitHub for the list, every time you open this page. Nothing about you or your games is sent.",
                ],
                &[turn_on.upcast()],
            );
            page.add_group(Some("GE-Proton"), vec![row]);
        }
        if let Some((_, Ok(versions))) = &*page.versions.borrow() {
            let mut others: Vec<_> = versions
                .iter()
                .filter(|version| !has(installed, version))
                .collect();
            // The new one is the first
            others.sort_by_key(|version| Some(*version) != new);
            let shown = if page.show_all.get() {
                others.len()
            } else {
                FEW
            };
            let rows = others.iter().take(shown);
            let rows = rows.map(|version| self.version_card(version)).collect();
            page.add_group(Some("GE-Proton"), rows);
            if others.len() > shown {
                self.add_more(|page| &page.show_all);
            }
        }
        self.add_missing();
    }

    fn add_more(self: &Rc<Self>, all: fn(&ProtonPage) -> &Cell<bool>) {
        let more = button("Show More");
        more.set_halign(gtk::Align::Center);
        more.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                all(&this.proton_page).set(true);
                this.draw_proton_page();
            }
        ));
        self.proton_page.add(&more);
    }

    /// The names of the games, by how each launcher calls them.
    fn launcher_names(&self) -> HashMap<Launcher, Names> {
        let mut names = HashMap::from(Launcher::ALL.map(|launcher| (launcher, HashMap::new())));
        for item in self.all.iter::<GameItem>().flatten() {
            if let Some((launcher, id)) = launcher_of(&item) {
                let names = names.entry(launcher).or_default();
                names.insert(id, (item.game().name.clone(), item.id()));
            }
        }
        names
    }

    fn installed_card(
        self: &Rc<Self>,
        one: &Installed,
        color: (f64, f64, f64),
        is_newest: bool,
        names: &HashMap<Launcher, Names>,
        pictures: &mut Vec<(String, gtk::Image)>,
    ) -> gtk::Box {
        let mut facts = Vec::new();
        match one.tool.origin {
            Origin::User => {}
            Origin::System => facts.push("Installed in the system"),
            Origin::Valve => facts.push("From Valve"),
        }
        if !one.is_known {
            facts.push("Couldn't read which games use it");
        } else if !one.is_chosen() && !one.is_a_default() {
            facts.push("No game chose it");
        }
        let facts = facts.join(" · ");
        let used = [
            (Launcher::Steam, &one.apps),
            (Launcher::Heroic, &one.heroic),
        ];
        let covers = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .visible(!self.proton_page.is_narrow.get())
            .build();
        let ids = used
            .iter()
            .flat_map(|(launcher, apps)| shown_games(apps, &names[launcher]))
            .take(NAMES);
        for (_, id) in ids {
            let picture = gtk::Image::builder()
                .pixel_size(42)
                .css_classes(["small-cover"])
                .build();
            covers.append(&picture);
            pictures.push((id.clone(), picture));
        }
        let used: Vec<_> = used
            .into_iter()
            .filter_map(|(launcher, apps)| {
                Some((launcher, apps, used_by(apps, &names[&launcher])?))
            })
            .collect();
        let users: Vec<_> = used.iter().map(|(.., users)| users.as_str()).collect();
        let users = (!users.is_empty()).then(|| users.join(", "));

        let lines: &[&str] = if facts.is_empty() { &[] } else { &[&facts] };
        let card = card(&one.tool.name, lines, &[]);
        if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
            for (launcher, apps, users) in used {
                let line = gtk::Box::builder().spacing(7).build();
                let icon = launcher.icon();
                icon.set_valign(gtk::Align::Start);
                line.append(&icon);
                let shown = shown_games(apps, &names[&launcher]);
                let is_long = apps
                    .iter()
                    .filter(|app| names[&launcher].contains_key(*app));
                if is_long.count() > shown.len() {
                    let shown: Vec<_> = shown.iter().map(|(name, _)| name.as_str()).collect();
                    line.append(&label(&shown.join(", "), &["details"]));
                    line.append(&self.more_games(one, apps.len() - shown.len()));
                } else {
                    line.append(&label(&users, &["details"]));
                }
                text.append(&line);
            }
            let tags = [
                (is_newest, "Newest", "newest"),
                (one.is_default, "Default of Steam", "default"),
                (one.is_heroic_default, "Default of Heroic", "default"),
            ];
            let line = gtk::Box::builder().spacing(6).margin_top(3).build();
            for (_, name, class) in tags.into_iter().filter(|(is_so, ..)| *is_so) {
                let tag = gtk::Label::builder()
                    .label(name)
                    .css_classes(["tag", class])
                    .build();
                line.append(&tag);
            }
            if line.first_child().is_some() {
                text.append(&line);
            }
        }
        let dot = dot(Rc::new(Cell::new(Some(color))));
        card.prepend(&dot);
        if covers.first_child().is_some() {
            card.append(&covers);
            self.proton_page.covers.borrow_mut().push(covers);
        }
        if one.size > 0 {
            let size = gtk::Label::builder()
                .label(glib::format_size(one.size))
                .css_classes(["details"])
                .build();
            card.append(&size);
        }
        let app = one.removed_by_steam();
        if !one.can_remove && app.is_none() {
            // The sizes stay in one column
            card.append(&gtk::Box::builder().width_request(34).build());
            return card;
        }
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Remove…")
            .valign(gtk::Align::Center)
            .css_classes(["flat", "trash"])
            .build();
        let name = format!("Remove {}", one.tool.name);
        remove.update_property(&[gtk::accessible::Property::Label(&name)]);
        remove.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            one,
            move |_| match app {
                Some(app) => {
                    this.uninstall_in_steam(app);
                }
                None => {
                    this.ask_remove_proton(&one, users.as_deref());
                }
            }
        ));
        card.append(&remove);
        card
    }

    fn uninstall_in_steam(&self, app: &str) -> bool {
        let address = format!("steam://uninstall/{app}");
        self.open_in_steam(&address, "Confirm it in the window of Steam")
    }

    /// The versions of Valve that can be installed. Steam does it, after asking the user.
    fn add_missing(self: &Rc<Self>) {
        let page = &self.proton_page;
        let missing = page.missing.borrow().clone();
        let all = page.show_all_valve.get();
        let is_shown =
            |(place, one): &(usize, &Missing)| all || *place < VALVE || one.installing.is_some();
        let shown = missing.iter().enumerate().filter(is_shown);
        let rows: Vec<_> = shown.map(|(_, one)| self.missing_card(one)).collect();
        let is_all = rows.len() == missing.len();
        page.add_group(Some("Valve, through Steam"), rows);
        if !is_all {
            self.add_more(|page| &page.show_all_valve);
        }
    }

    fn missing_card(self: &Rc<Self>, one: &Missing) -> gtk::Box {
        let page = &self.proton_page;
        let (app, name) = (one.app, one.name);
        if let Some(part) = one.installing {
            page.asked.borrow_mut().remove(app);
            let card = card(name, &[], &[]);
            let text = label("", &["details"]);
            let bar = gtk::ProgressBar::builder().margin_top(6).build();
            sync_steam_download(&bar, &text, part);
            if let Some(place) = card.first_child().and_downcast::<gtk::Box>() {
                place.append(&text);
                place.append(&bar);
            }
            page.bars.borrow_mut().push((app, bar, text));
            return card;
        }
        let install = button("Install");
        let was_asked = page.asked.borrow().contains(app);
        let card = card(
            name,
            &[if was_asked {
                WAITING
            } else {
                "Downloaded and updated by Steam"
            }],
            &[install.clone().upcast()],
        );
        let details = card.first_child().and_then(|text| text.last_child());
        install.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let address = format!("steam://install/{app}");
                if this.open_in_steam(&address, "Confirm it in the window of Steam") {
                    this.proton_page.asked.borrow_mut().insert(app);
                    if let Some(details) = details.and_downcast_ref::<gtk::Label>() {
                        details.set_label(WAITING);
                    }
                }
            }
        ));
        card
    }

    /// Follow what Steam does, while the page is open.
    fn watch_steam(self: &Rc<Self>) {
        if self.proton_page.watching.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            loop {
                glib::timeout_future(LOOK_EVERY).await;
                let Some(steam) = this.upgrade().and_then(|this| {
                    let is_here = this.pages.visible_child_name().as_deref() == Some("proton");
                    this.proton_page.watching.set(is_here);
                    // Without Steam there was nothing to follow
                    is_here.then(|| this.steam_folder())
                }) else {
                    return;
                };
                let Some(steam) = steam else {
                    continue;
                };
                let now = gio::spawn_blocking(move || proton::missing(&steam)).await;
                if let (Some(this), Ok(now)) = (this.upgrade(), now) {
                    this.follow_steam(now);
                }
            }
        });
    }

    fn follow_steam(self: &Rc<Self>, now: Vec<Missing>) {
        let page = &self.proton_page;
        // A question is open, or the list is being read
        if page.is_loading() || self.window.visible_dialog().is_some() {
            return;
        }
        // The next one, when this one is gone
        let gone = page.leaving.borrow().front().copied();
        if gone.is_some_and(|app| now.iter().any(|one| one.app == app)) {
            page.leaving.borrow_mut().pop_front();
            self.remove_next_of_valve();
        }
        let place = |list: &[Missing]| -> Vec<_> {
            let places = list.iter();
            places
                .map(|one| (one.app, one.installing.is_some()))
                .collect()
        };
        let is_same = place(&page.missing.borrow()) == place(&now);
        if !is_same {
            self.load_proton_versions(false);
            return;
        }
        for (app, bar, text) in &*page.bars.borrow() {
            let part = now.iter().find(|one| one.app == *app);
            sync_steam_download(bar, text, part.and_then(|one| one.installing).flatten());
        }
        page.missing.replace(now);
    }

    fn version_card(self: &Rc<Self>, version: &Version) -> gtk::Box {
        let size = glib::format_size(version.file.size);
        let facts = format!("{} · {size} to download", dates::relative(version.date));
        if version.is_bad {
            let card = card(&version.tag, &[&facts], &[]);
            let warning = label("Its author says not to use this one", &["caution"]);
            if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
                text.append(&warning);
            }
            return card;
        }
        let current = self.proton_page.download.borrow().clone();
        if let Some(download) = current.as_ref().filter(|now| now.id == version.id) {
            for widget in [
                download.bar.upcast_ref::<gtk::Widget>(),
                download.label.upcast_ref(),
            ] {
                if let Some(old) = widget.parent().and_downcast::<gtk::Box>() {
                    old.remove(widget);
                }
            }
            let cancel = button("Cancel");
            cancel.connect_clicked(glib::clone!(
                #[strong]
                download,
                move |button| {
                    button.set_sensitive(false);
                    download.canceled.store(true, Ordering::Relaxed);
                }
            ));
            let card = card(&version.tag, &[], &[cancel.upcast()]);
            if let Some(text) = card.first_child().and_downcast::<gtk::Box>() {
                text.append(&download.label);
                text.append(&download.bar);
            }
            return card;
        }
        let install = button("Install");
        // One at a time
        install.set_sensitive(current.is_none());
        install.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            version,
            move |_| this.install_proton(&version)
        ));
        card(&version.tag, &[&facts], &[install.upcast()])
    }

    pub fn install_proton(self: &Rc<Self>, version: &Version) {
        let page = &self.proton_page;
        let Some(steam) = self.steam_folder().filter(|_| !page.is_downloading()) else {
            return;
        };
        let download = Rc::new(Download {
            id: version.id.clone(),
            canceled: Arc::default(),
            part: Cell::default(),
            unpacking: Cell::default(),
            bar: gtk::ProgressBar::builder().margin_top(6).build(),
            label: label("", &["details"]),
        });
        download.sync();
        page.download.replace(Some(download.clone()));
        self.load_proton_versions(false);

        let (sender, receiver) = async_channel::bounded(4);
        let canceled = download.canceled.clone();
        let (services, version) = (self.services.clone(), version.clone());
        let tag = version.tag.clone();
        let work = gio::spawn_blocking(move || {
            proton_files::install(&steam, &services, &version, |step| {
                let _ = match step {
                    // The next one says more
                    Step::Downloading(part) => sender.try_send(Some(part)),
                    Step::Unpacking => sender.try_send(None),
                };
                !canceled.load(Ordering::Relaxed)
            })
        });
        glib::spawn_future_local(glib::clone!(
            #[strong]
            download,
            async move {
                while let Ok(step) = receiver.recv().await {
                    match step {
                        Some(part) => download.part.set(part),
                        None => {
                            download.part.set(1.0);
                            download.unpacking.set(true);
                        }
                    }
                    download.sync();
                }
            }
        ));
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let done = work
                .await
                .unwrap_or_else(|_| Err("unexpected error".into()));
            let Some(this) = this.upgrade() else {
                return;
            };
            this.proton_page.download.take();
            match done {
                Ok(()) if (this.is_steam_running.get())() => {
                    this.toast(&format!("{tag} installed. Restart Steam to use it"));
                }
                Ok(()) => this.toast(&format!("{tag} installed")),
                Err(_) if download.canceled.load(Ordering::Relaxed) => {
                    this.toast("Download canceled");
                }
                Err(error) => this.toast(&format!("{tag} was not installed: {error}")),
            }
            this.load_proton_versions(false);
        });
    }

    fn ask_remove_proton(
        self: &Rc<Self>,
        one: &Installed,
        users: Option<&str>,
    ) -> Option<adw::AlertDialog> {
        if (self.is_steam_running.get())() {
            self.toast("Close Steam first: it may be using it");
            return None;
        }
        if !one.heroic.is_empty() && (self.is_heroic_running.get())() {
            self.toast("Close Heroic first: its games use it");
            return None;
        }
        let mut text = format!("It frees {}.", glib::format_size(one.size));
        if let Some(users) = users {
            text.push_str(&format!(
                "\n\nUsed by {users}. They will use the default of their launcher from now on."
            ));
        }
        let dialog =
            adw::AlertDialog::new(Some(&format!("Remove {}?", one.tool.name)), Some(&text));
        dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove")]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let (tool, games) = (one.tool.clone(), one.heroic.clone());
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response == "remove" {
                        this.remove_protons(vec![tool.clone()], games.clone());
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        Some(dialog)
    }

    fn ask_free_up(self: &Rc<Self>, left: &[Installed]) -> Option<adw::AlertDialog> {
        let (of_valve, own): (Vec<_>, Vec<_>) = left
            .iter()
            .cloned()
            .partition(|one| one.removed_by_steam().is_some());
        if !own.is_empty() && (self.is_steam_running.get())() {
            self.toast("Close Steam first: it may be using them");
            return None;
        }
        let size = |one: &Installed| format!("{}, {}", one.tool.name, glib::format_size(one.size));
        let mut text = left.iter().map(size).collect::<Vec<_>>().join("\n");
        text.push_str(
            "\n\nNo game of Steam or of Heroic chose them. Lambda can't see if another program uses them.",
        );
        if !of_valve.is_empty() {
            text.push_str(
                "\n\nThe ones from Valve are removed by Steam, which asks about each one. It may need \
                 them for games without a choice, and then downloads them again.",
            );
        }
        let total = left.iter().map(|one| one.size).sum();
        let title = format!("Free up {}?", glib::format_size(total));
        let dialog = adw::AlertDialog::new(Some(&title), Some(&text));
        dialog.add_responses(&[("cancel", "Cancel"), ("remove", "Remove")]);
        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        dialog.set_close_response("cancel");
        let tools: Vec<_> = own.into_iter().map(|one| one.tool).collect();
        let apps: VecDeque<_> = of_valve
            .iter()
            .filter_map(Installed::removed_by_steam)
            .collect();
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response != "remove" {
                        return;
                    }
                    this.proton_page.leaving.replace(apps.clone());
                    if tools.is_empty() {
                        this.remove_next_of_valve();
                    } else {
                        this.remove_protons(tools.clone(), Vec::new());
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        Some(dialog)
    }

    fn remove_next_of_valve(&self) {
        let next = self.proton_page.leaving.borrow().front().copied();
        if next.is_some_and(|app| !self.uninstall_in_steam(app)) {
            self.proton_page.leaving.take();
        }
    }

    /// The ones in the folder of Steam, and then the ones of Valve that wait for them.
    fn remove_protons(self: &Rc<Self>, tools: Vec<Tool>, games: Vec<String>) {
        // It may have been opened while the question was there
        if (self.is_steam_running.get())() {
            self.proton_page.leaving.take();
            self.toast("Close Steam first: it may be using it");
            return;
        }
        let Some(steam) = self
            .steam_folder()
            .filter(|_| !self.proton_page.is_downloading())
        else {
            self.proton_page.leaving.take();
            self.toast("Wait for the download to end");
            return;
        };
        // First these: a game must not be left with a version that is gone
        for id in &games {
            let written = self.write_heroic(|root| heroic_proton::write(root, id, None));
            if written.is_none() {
                return;
            }
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let name = match &tools[..] {
                [tool] => tool.name.clone(),
                tools => format!("{} versions", tools.len()),
            };
            let done = gio::spawn_blocking(move || {
                tools
                    .iter()
                    .try_for_each(|tool| proton_files::remove(&steam, tool))
            })
            .await
            .unwrap_or_else(|_| Err("unexpected error".into()));
            let Some(this) = this.upgrade() else {
                return;
            };
            match done {
                Ok(()) => {
                    this.toast(&format!("{name} removed"));
                    this.remove_next_of_valve();
                }
                Err(error) => {
                    this.proton_page.leaving.take();
                    this.toast(&format!("Couldn't remove {name}: {error}"));
                }
            }
            this.load_proton_versions(false);
        });
    }
}

const WAITING: &str = "Confirm it in the window of Steam. It continues here";

fn sync_steam_download(bar: &gtk::ProgressBar, text: &gtk::Label, part: Option<f64>) {
    bar.set_visible(part.is_some());
    bar.set_fraction(part.unwrap_or(0.0));
    text.set_label(&match part {
        Some(part) => format!("Steam is installing it… {:.0}%", part * 100.0),
        None => "Steam is installing it…".into(),
    });
}

/// The name of each game and its id in the library, by how its launcher calls it.
type Names = HashMap<String, (String, String)>;

/// The same version can have been installed with another name for its folder.
fn has(installed: &[Installed], version: &Version) -> bool {
    installed.iter().any(|one| {
        let folder = one.tool.folder.as_deref().and_then(|path| path.file_name());
        one.tool.id == version.id || folder.is_some_and(|name| *name == *version.id)
    })
}

fn shown_games<'a>(apps: &[String], names: &'a Names) -> Vec<&'a (String, String)> {
    let mut known: Vec<_> = apps.iter().filter_map(|app| names.get(app)).collect();
    known.sort_unstable();
    known.truncate(NAMES);
    known
}

/// "One, Two and 3 more". Games that are not in the library have no name here.
fn used_by(apps: &[String], names: &Names) -> Option<String> {
    let known: Vec<_> = shown_games(apps, names)
        .into_iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let others = apps.len() - known.len();
    let games = if others == 1 { "game" } else { "games" };
    match (known.is_empty(), others) {
        (true, 0) => None,
        (true, _) => Some(format!("{others} {games} not in your library")),
        (false, 0) => Some(known.join(", ")),
        (false, _) => Some(format!("{} and {others} more", known.join(", "))),
    }
}

/// The mark of a version, in its color. Without one it is empty.
pub(super) fn dot(color: Rc<Cell<Option<(f64, f64, f64)>>>) -> gtk::DrawingArea {
    let dot = gtk::DrawingArea::builder()
        .content_width(11)
        .content_height(11)
        .valign(gtk::Align::Center)
        .build();
    dot.set_draw_func(move |_, context, width, height| {
        if let Some(color) = color.get() {
            draw_parts(context, &[(1, color)], None, width.into(), height.into());
        }
    });
    dot
}

/// Side by side, each one as wide as its size.
fn draw_parts(
    context: &gtk::cairo::Context,
    parts: &[Part],
    marked: Option<usize>,
    width: f64,
    height: f64,
) {
    const GAP: f64 = 3.0;
    let parts = parts.iter().enumerate();
    let parts: Vec<_> = parts.filter(|(_, (size, _))| *size > 0).collect();
    let total: f64 = parts.iter().map(|(_, (size, _))| *size as f64).sum();
    let free = width - GAP * parts.len().saturating_sub(1) as f64;
    let mut x = 0.0;
    for (place, (size, (red, green, blue))) in parts {
        let part = (free * *size as f64 / total).max(1.0);
        let radius = 4.0_f64.min(part / 2.0).min(height / 2.0);
        let (right, bottom) = (x + part - radius, height - radius);
        context.new_sub_path();
        for (quarter, (x, y)) in [
            (right, radius),
            (right, bottom),
            (x + radius, bottom),
            (x + radius, radius),
        ]
        .into_iter()
        .enumerate()
        {
            let start = (quarter as f64 - 1.0) * std::f64::consts::FRAC_PI_2;
            context.arc(x, y, radius, start, start + std::f64::consts::FRAC_PI_2);
        }
        context.close_path();
        let is_dim = marked.is_some_and(|marked| marked != place);
        context.set_source_rgba(*red, *green, *blue, if is_dim { 0.2 } else { 1.0 });
        let _ = context.fill();
        x += part + GAP;
    }
}

fn card(title: &str, lines: &[&str], buttons: &[gtk::Widget]) -> gtk::Box {
    let text = column(3);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&label(title, &["with"]));
    for line in lines {
        text.append(&label(line, &["details"]));
    }
    let card = gtk::Box::builder()
        .spacing(12)
        .css_classes(["version"])
        .build();
    card.append(&text);
    for button in buttons {
        card.append(button);
    }
    card
}

fn button(text: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(text)
        .valign(gtk::Align::Center)
        .build()
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(spacing)
        .build()
}

fn label(text: &str, classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .css_classes(classes.to_vec())
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_uses_a_version() {
        let names = ["b", "a", "d", "c"]
            .map(|name| (name.to_owned(), (name.to_uppercase(), name.to_owned())));
        let names = HashMap::from(names);
        let used = |apps: &[&str]| {
            let apps: Vec<_> = apps.iter().map(|app| app.to_string()).collect();
            used_by(&apps, &names).unwrap_or_default()
        };
        assert_eq!(used(&[]), "");
        assert_eq!(used(&["b", "a"]), "A, B");
        assert_eq!(used(&["x"]), "1 game not in your library");
        assert_eq!(used(&["a", "b", "c", "d", "x"]), "A, B, C and 2 more");
    }
}
