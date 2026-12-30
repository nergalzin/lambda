//! The version of Proton of every game, of Steam and of Heroic, in one page.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::heroic_proton::{self, Version, heroic_id};
use crate::import::Source;
use crate::online::steam_id;
use crate::proton;
use crate::ui::game_menu;
use crate::ui::item::GameItem;
use crate::ui::window::{MainWindow, Undo};

const NARROW: i32 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Launcher {
    Steam,
    Heroic,
}

impl Launcher {
    pub const ALL: [Self; 2] = [Self::Steam, Self::Heroic];

    pub fn name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Heroic => "Heroic",
        }
    }

    pub fn icon(self) -> gtk::Image {
        let icon = gtk::Image::from_icon_name(match self {
            Self::Steam => "steam-source-symbolic",
            Self::Heroic => "heroic-source-symbolic",
        });
        icon.set_tooltip_text(Some(self.name()));
        icon
    }
}

/// The launcher whose settings have the Proton of this game, and how it calls the game.
pub fn launcher_of(item: &GameItem) -> Option<(Launcher, String)> {
    let game = item.game();
    let steam = steam_id(&game).map(|id| (Launcher::Steam, id.to_owned()));
    steam.or_else(|| Some((Launcher::Heroic, heroic_id(&game)?.to_owned())))
}

#[derive(Clone)]
enum Tool {
    Steam(String),
    Heroic(Version),
}

/// What a launcher has now.
#[derive(Clone, Default)]
struct State {
    is_open: bool,
    problem: Option<String>,
    default: String,
    tools: Vec<(Tool, String)>,
    /// By game: its version, when it is one of `tools`, and its name
    chosen: HashMap<String, (Option<usize>, String)>,
    /// Games that do not use any
    native: HashSet<String>,
}

struct Row {
    item: GameItem,
    launcher: Launcher,
    id: String,
    widget: gtk::Box,
    button: gtk::MenuButton,
    label: gtk::Label,
}

pub struct ProtonGames {
    pub widget: adw::ToolbarView,
    pub about: gtk::Label,
    pub filters: Vec<(Option<Launcher>, gtk::ToggleButton)>,
    pub manage: gtk::Button,
    list: gtk::Box,
    back: gtk::Button,
    rows: RefCell<Vec<Row>>,
    states: RefCell<HashMap<Launcher, State>>,
    shown: Cell<Option<Launcher>>,
    generation: Cell<u64>,
    /// The game that gets the focus when the page is ready
    wanted: RefCell<Option<String>>,
}

impl ProtonGames {
    pub fn new() -> Rc<Self> {
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .action_name("win.go-back")
            .build();
        let manage = gtk::Button::builder()
            .label("Manage Versions…")
            .action_name("win.proton-versions")
            .build();
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("", ""))
            .build();
        header.pack_start(&back);
        let title = label("Proton of Your Games", &["game-title"]);
        let about = label("", &["about"]);
        for label in [&title, &about] {
            label.set_wrap(true);
            label.set_xalign(0.5);
            label.set_justify(gtk::Justification::Center);
        }
        let tools = gtk::Box::builder().spacing(4).build();
        let mut filters: Vec<(Option<Launcher>, gtk::ToggleButton)> = Vec::new();
        for launcher in [None, Some(Launcher::Steam), Some(Launcher::Heroic)] {
            let content = gtk::Box::builder().spacing(7).build();
            if let Some(launcher) = launcher {
                content.append(&launcher.icon());
            }
            content.append(&gtk::Label::new(Some(
                launcher.map_or("All", Launcher::name),
            )));
            let button = gtk::ToggleButton::builder()
                .child(&content)
                .css_classes(["filter"])
                .active(launcher.is_none())
                .build();
            if let Some((_, first)) = filters.first() {
                button.set_group(Some(first));
            }
            tools.append(&button);
            filters.push((launcher, button));
        }
        header.pack_end(&manage);
        let list = column(0);
        let body = column(18);
        body.add_css_class("body");
        body.append(&title);
        body.append(&about);
        body.append(&tools);
        body.append(&list);
        let clamp = adw::Clamp::builder().maximum_size(820).child(&body).build();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let widget = adw::ToolbarView::new();
        widget.add_css_class("reports");
        widget.add_top_bar(&header);
        widget.set_content(Some(&scrolled));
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
            filters,
            manage,
            list,
            back,
            rows: RefCell::default(),
            states: RefCell::default(),
            shown: Cell::default(),
            generation: Cell::default(),
            wanted: RefCell::default(),
        });
        for (launcher, button) in &this.filters {
            let launcher = *launcher;
            button.connect_toggled(glib::clone!(
                #[weak]
                this,
                move |button| {
                    if button.is_active() {
                        this.shown.set(launcher);
                        this.sync();
                    }
                }
            ));
        }
        this
    }

    /// The button of a game, and what it says.
    pub fn button(&self, name: &str) -> Option<(gtk::MenuButton, String)> {
        let rows = self.rows.borrow();
        let row = rows
            .iter()
            .find(|row| row.item.game().name == name && row.widget.get_visible())?;
        Some((row.button.clone(), row.label.label().into()))
    }

    fn set_width(&self, width: i32) {
        for row in &*self.rows.borrow() {
            row.widget.set_orientation(if width < NARROW {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            });
        }
    }

    fn text(&self, launcher: Launcher, id: &str) -> String {
        let states = self.states.borrow();
        let Some(state) = states.get(&launcher) else {
            return String::new();
        };
        match state.chosen.get(id) {
            Some((Some(_), name)) => name.clone(),
            Some((None, name)) => format!("{name} (not found)"),
            None => state.default.clone(),
        }
    }

    /// Show what the launchers have.
    fn sync(&self) {
        let mut visible = 0;
        for row in &*self.rows.borrow() {
            let states = self.states.borrow();
            let state = states.get(&row.launcher);
            let is_native = state.is_none_or(|state| state.native.contains(&row.id));
            let is_shown = self.shown.get().is_none_or(|shown| shown == row.launcher);
            row.widget.set_visible(is_shown && !is_native);
            visible += u32::from(is_shown && !is_native);
            let is_ready = state.is_some_and(|state| !state.is_open && state.problem.is_none());
            row.button.set_sensitive(is_ready);
            let is_lost = state
                .and_then(|state| state.chosen.get(&row.id))
                .is_some_and(|(tool, _)| tool.is_none());
            if is_lost {
                row.label.add_css_class("caution");
            } else {
                row.label.remove_css_class("caution");
            }
            drop(states);
            let text = self.text(row.launcher, &row.id);
            row.label.set_label(&text);
            row.button.set_tooltip_text(Some(&text));
        }
        let states = self.states.borrow();
        let known = Launcher::ALL
            .into_iter()
            .filter_map(|launcher| Some((launcher, states.get(&launcher)?)))
            .filter(|(launcher, _)| self.shown.get().is_none_or(|shown| shown == *launcher));
        let mut problems: Vec<String> = Vec::new();
        for (launcher, state) in known {
            let name = launcher.name();
            if let Some(problem) = &state.problem {
                problems.push(format!("Couldn't read the settings of {name}: {problem}."));
            } else if state.is_open {
                problems.push(format!(
                    "{name} is open and would undo the changes. Close it to choose for its games."
                ));
            }
        }
        self.about.set_label(&if !problems.is_empty() {
            problems.join("\n")
        } else if visible == 0 {
            let name = self.shown.get().map_or("Steam or Heroic", Launcher::name);
            format!("There are no games of {name} that use Proton in your library.")
        } else {
            "Choose the version each game uses.".into()
        });
    }
}

impl MainWindow {
    /// Every game, with the focus in one of them if it is said.
    pub fn show_proton_games(self: &Rc<Self>, game_id: Option<&str>) {
        let page = &self.proton_games;
        page.wanted.replace(game_id.map(str::to_owned));
        if game_id.is_some() {
            page.filters[0].1.set_active(true);
        }
        self.pages.set_visible_child_name("proton-games");
        page.back.grab_focus();
        self.update_hints();
        self.load_proton_games();
    }

    /// The launchers may have changed something while this window was behind.
    pub(super) fn reload_proton_games(self: &Rc<Self>) {
        if self.pages.visible_child_name().as_deref() == Some("proton-games") {
            self.load_proton_games();
        }
    }

    pub(super) fn heroic_folder(&self) -> Option<PathBuf> {
        self.places
            .locate(Source::Heroic, &self.settings.borrow().import)
    }

    fn load_proton_games(self: &Rc<Self>) {
        self.add_proton_rows();
        let page = &self.proton_games;
        let generation = page.generation.get().wrapping_add(1);
        page.generation.set(generation);
        let (steam, heroic) = (self.steam_folder(), self.heroic_folder());
        for (launcher, button) in &page.filters {
            button.set_visible(match launcher {
                None => steam.is_some() && heroic.is_some(),
                Some(Launcher::Steam) => steam.is_some(),
                Some(Launcher::Heroic) => heroic.is_some(),
            });
        }
        let system = self.places.system_data.clone();
        let rows = page.rows.borrow();
        let heroic_rows = rows.iter().filter(|row| row.launcher == Launcher::Heroic);
        let ids: Vec<_> = heroic_rows.map(|row| row.id.clone()).collect();
        drop(rows);
        let is_steam_open = self.is_steam_running.get();
        let is_heroic_open = self.is_heroic_running.get();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let states = gio::spawn_blocking(move || {
                let mut states = HashMap::new();
                let tools = steam
                    .as_deref()
                    .map(|steam| proton::installed(steam, &system))
                    .unwrap_or_default();
                if let Some(steam) = steam {
                    states.insert(
                        Launcher::Steam,
                        steam_state(&steam, &tools, is_steam_open()),
                    );
                }
                if let Some(root) = heroic {
                    let mut state = heroic_state(&root, &tools, is_heroic_open());
                    let native = ids.into_iter();
                    let native = native.filter(|id| !heroic_proton::is_for_windows(&root, id));
                    state.native = native.collect();
                    states.insert(Launcher::Heroic, state);
                }
                states
            })
            .await
            .unwrap_or_default();
            let Some(this) = this.upgrade() else {
                return;
            };
            let page = &this.proton_games;
            if page.generation.get() != generation {
                return;
            }
            page.states.replace(states);
            page.sync();
            if let Some(wanted) = page.wanted.take() {
                let rows = page.rows.borrow();
                let row = rows.iter().find(|row| row.item.id() == wanted);
                if let Some(row) = row.filter(|row| row.button.is_sensitive()) {
                    row.button.grab_focus();
                }
            }
        });
    }

    /// A row for each game. They stay when the games are the same, with their focus.
    fn add_proton_rows(self: &Rc<Self>) {
        let page = &self.proton_games;
        let items = self.all.iter::<GameItem>().flatten();
        let mut games: Vec<_> = items
            .filter(|item| !item.game().hidden)
            .filter_map(|item| {
                let (launcher, id) = launcher_of(&item)?;
                let name = item.game().name.to_lowercase();
                Some((name, item, launcher, id))
            })
            .collect();
        games.sort_by(|a, b| a.0.cmp(&b.0));
        let is_same = {
            let rows = page.rows.borrow();
            let old = rows.iter().map(|row| (&row.item, row.widget.widget_name()));
            let new = games
                .iter()
                .map(|(name, item, ..)| (item, name.as_str().into()));
            old.eq(new)
        };
        if is_same {
            return;
        }
        while let Some(child) = page.list.first_child() {
            page.list.remove(&child);
        }
        let mut pictures = Vec::new();
        let mut rows = Vec::new();
        let same_width = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        for (sorted, item, launcher, id) in games {
            let (row, picture) = self.proton_row(item, launcher, id);
            // To notice another name
            row.widget.set_widget_name(&sorted);
            page.list.append(&row.widget);
            same_width.add_widget(&row.button);
            pictures.push((row.item.id(), picture));
            rows.push(row);
        }
        page.rows.replace(rows);
        page.set_width(self.window.default_width());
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

    fn proton_row(
        self: &Rc<Self>,
        item: GameItem,
        launcher: Launcher,
        id: String,
    ) -> (Row, gtk::Image) {
        let picture = gtk::Image::builder().pixel_size(48).build();
        let name = label(&item.game().name, &["with"]);
        let place = gtk::Box::builder().spacing(6).build();
        place.append(&launcher.icon());
        place.append(&label(launcher.name(), &["details"]));
        let text = column(4);
        text.set_valign(gtk::Align::Center);
        text.set_hexpand(true);
        text.append(&name);
        text.append(&place);
        let game = gtk::Box::builder().spacing(12).hexpand(true).build();
        game.append(&picture);
        game.append(&text);

        let current = label("", &[]);
        current.set_hexpand(true);
        current.set_width_chars(20);
        current.set_max_width_chars(36);
        let button = gtk::MenuButton::builder()
            .child(&current)
            .always_show_arrow(true)
            .valign(gtk::Align::Center)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(&format!(
            "Proton of {}",
            item.game().name
        ))]);
        button.set_create_popup_func(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            item,
            #[strong]
            id,
            move |button| {
                let menu = this.proton_choices(&item, launcher, &id);
                button.set_popover(menu.as_ref());
            }
        ));
        let widget = gtk::Box::builder()
            .spacing(10)
            .css_classes(["proton-game"])
            .build();
        widget.append(&game);
        widget.append(&button);
        let row = Row {
            item,
            launcher,
            id,
            widget,
            button,
            label: current,
        };
        (row, picture)
    }

    fn proton_choices(
        self: &Rc<Self>,
        item: &GameItem,
        launcher: Launcher,
        id: &str,
    ) -> Option<gtk::Popover> {
        let states = self.proton_games.states.borrow();
        let state = states.get(&launcher)?;
        let mut options = vec![state.default.clone()];
        options.extend(state.tools.iter().map(|(_, name)| name.clone()));
        let current = match state.chosen.get(id) {
            None => Some(0),
            Some((tool, _)) => tool.map(|position| position + 1),
        };
        let menu = game_menu::choices(
            &options,
            current,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                item,
                #[to_owned]
                id,
                move |position| {
                    if current != Some(position) {
                        this.set_proton(&item, launcher, &id, position.checked_sub(1));
                    }
                }
            ),
        );
        Some(menu)
    }

    /// With the position of a version, or the default.
    fn set_proton(
        self: &Rc<Self>,
        item: &GameItem,
        launcher: Launcher,
        id: &str,
        position: Option<usize>,
    ) {
        let tool = position.and_then(|position| {
            let states = self.proton_games.states.borrow();
            states.get(&launcher)?.tools.get(position).cloned()
        });
        let undo = match (launcher, tool.as_ref().map(|(tool, _)| tool)) {
            (Launcher::Steam, tool) => {
                let tool = match tool {
                    Some(Tool::Steam(tool)) => Some(tool.as_str()),
                    _ => None,
                };
                self.write_proton(id, tool)
                    .map(|old| Undo::Proton(id.into(), old))
            }
            (Launcher::Heroic, tool) => {
                let version = match tool {
                    Some(Tool::Heroic(version)) => Some(version),
                    _ => None,
                };
                self.write_heroic(|root| heroic_proton::write(root, id, version))
                    .map(|old| Undo::HeroicProton(id.into(), old))
            }
        };
        if let Some(undo) = undo {
            let game = &item.game().name;
            let text = match &tool {
                Some((_, name)) => format!("{game} will use {name}"),
                None => format!("{game} will use the default of {}", launcher.name()),
            };
            self.toast_undo(&text, undo);
        }
        self.load_proton_games();
    }

    pub(super) fn write_heroic<T>(
        &self,
        write: impl FnOnce(&std::path::Path) -> std::io::Result<T>,
    ) -> Option<T> {
        // It may have been opened meanwhile
        if (self.is_heroic_running.get())() {
            self.toast("Close Heroic first: it would undo the change");
            return None;
        }
        self.heroic_folder()
            .ok_or_else(|| std::io::Error::other("the library of Heroic was not found"))
            .and_then(|root| write(&root))
            .inspect_err(|error| self.toast(&format!("Couldn't change the Proton: {error}")))
            .ok()
    }

    pub(super) fn connect_proton_games(self: &Rc<Self>) {
        self.window.connect_is_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |window| {
                if window.is_active() {
                    this.reload_proton_games();
                }
            }
        ));
        self.window.connect_default_width_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |window| this.proton_games.set_width(window.default_width())
        ));
    }
}

fn steam_state(steam: &std::path::Path, tools: &[proton::Tool], is_open: bool) -> State {
    let (games, default) = match proton::choices(steam) {
        Ok(choices) => choices,
        Err(error) => {
            return State {
                problem: Some(error.to_string()),
                ..State::default()
            };
        }
    };
    let chosen = games.into_iter().map(|(app, id)| {
        let position = tools.iter().position(|tool| tool.id == id);
        (app, (position, proton::name(&id, tools).to_owned()))
    });
    State {
        is_open,
        default: default_name(default.as_deref().map(|id| proton::name(id, tools))),
        chosen: chosen.collect(),
        tools: tools
            .iter()
            .map(|tool| (Tool::Steam(tool.id.clone()), tool.name.clone()))
            .collect(),
        ..State::default()
    }
}

fn heroic_state(root: &std::path::Path, tools: &[proton::Tool], is_open: bool) -> State {
    let mut versions = heroic_proton::installed(root, tools);
    let games = heroic_proton::choices(root);
    // Like the Wine of the system, which Heroic also offers
    for one in games.values().chain(&heroic_proton::default(root)) {
        if one.bin.is_file() && !versions.iter().any(|version| version.is_same(one)) {
            versions.push(one.clone());
        }
    }
    let chosen = games.into_iter().map(|(id, one)| {
        let position = versions.iter().position(|version| version.is_same(&one));
        (id, (position, one.name))
    });
    let default = heroic_proton::default(root);
    State {
        is_open,
        default: default_name(default.as_ref().map(|version| version.name.as_str())),
        chosen: chosen.collect(),
        tools: versions
            .iter()
            .map(|version| (Tool::Heroic(version.clone()), version.name.clone()))
            .collect(),
        ..State::default()
    }
}

fn default_name(name: Option<&str>) -> String {
    name.map_or("Default".into(), |name| format!("Default ({name})"))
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
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(classes.to_vec())
        .build()
}
