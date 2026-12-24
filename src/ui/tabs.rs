//! What the library can show: all games, the favorites, the collections, and the sources.

use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::game::Game;
use crate::platform::{base_source, source_name};
use crate::ui::games::scroll_with_wheel;

/// Which games the library shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    All,
    Favorites,
    Collection(String),
    /// The first part of the source of the games: "heroic"
    Source(String),
    Hidden,
}

impl Shown {
    pub fn has(&self, game: &Game) -> bool {
        if game.hidden != (*self == Self::Hidden) {
            return false;
        }
        match self {
            Self::All | Self::Hidden => true,
            Self::Favorites => game.favorite,
            Self::Collection(name) => game.collections.contains(name),
            Self::Source(source) => source == base_source(&game.source),
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::All => "All Games",
            Self::Favorites => "Favorites",
            Self::Collection(name) => name,
            Self::Source(source) => source_name(source),
            Self::Hidden => "Hidden Games",
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::All => "All",
            Self::Hidden => "Hidden",
            other => other.title(),
        }
    }
}

type Callback = Box<dyn Fn(Shown)>;

pub struct Tabs {
    pub widget: gtk::ScrolledWindow,
    row: gtk::Box,
    view: gtk::Viewport,
    /// What each tab shows and how many games it has.
    tabs: RefCell<Vec<(Shown, usize, gtk::ToggleButton)>>,
    selected: RefCell<Shown>,
    callback: RefCell<Option<Callback>>,
    rebuilding: Cell<bool>,
}

impl Tabs {
    pub fn new() -> Rc<Self> {
        let row = gtk::Box::builder()
            .spacing(6)
            .valign(gtk::Align::Center)
            .css_classes(["tabs"])
            .build();
        let view = gtk::Viewport::builder()
            .child(&row)
            .scroll_to_focus(true)
            .build();
        let widget = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .child(&view)
            .build();
        scroll_with_wheel(&widget);
        Rc::new(Self {
            widget,
            row,
            view,
            tabs: RefCell::default(),
            selected: RefCell::default(),
            callback: RefCell::default(),
            rebuilding: Cell::default(),
        })
    }

    /// Called with what the user chose.
    pub fn connect_selected(&self, callback: impl Fn(Shown) + 'static) {
        self.callback.replace(Some(Box::new(callback)));
    }

    /// Show what these games have. The biggest sources go first.
    pub fn update<'a>(self: &Rc<Self>, games: impl Iterator<Item = Ref<'a, Game>>) {
        let (mut all, mut favorites, mut hidden) = (0, 0, 0);
        let mut collections = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for game in games {
            if game.hidden {
                hidden += 1;
                continue;
            }
            all += 1;
            favorites += usize::from(game.favorite);
            for name in &game.collections {
                // The name as it is breaks the tie between "RPG" and "rpg"
                let key = (name.to_lowercase(), name.clone());
                *collections.entry(key).or_insert(0) += 1;
            }
            *sources
                .entry(base_source(&game.source).to_owned())
                .or_insert(0) += 1;
        }
        let mut sources: Vec<_> = sources.into_iter().collect();
        sources.sort_by_key(|(source, count)| (source != "imported", std::cmp::Reverse(*count)));

        let mut rows = vec![(Shown::All, all)];
        rows.extend((favorites > 0).then_some((Shown::Favorites, favorites)));
        let collections = collections.into_iter();
        rows.extend(collections.map(|((_, name), count)| (Shown::Collection(name), count)));
        rows.extend(
            sources
                .into_iter()
                .map(|(source, count)| (Shown::Source(source), count)),
        );
        // Only while it is open
        let selected = self.selected();
        rows.extend((selected == Shown::Hidden).then_some((Shown::Hidden, hidden)));
        let known = self.rows();
        if known == rows {
            return;
        }

        let is_there = rows.iter().any(|(shown, _)| *shown == selected);
        self.rebuilding.set(true);
        while let Some(child) = self.row.first_child() {
            self.row.remove(&child);
        }
        let mut first: Option<gtk::ToggleButton> = None;
        let mut tabs = Vec::new();
        for (shown, count) in rows {
            let games = if count == 1 { "game" } else { "games" };
            let tab = gtk::ToggleButton::builder()
                .label(shown.label())
                .tooltip_text(format!("{count} {games}"))
                .css_classes(["flat", "tab"])
                .active(shown == selected)
                .build();
            tab.set_group(first.as_ref());
            first.get_or_insert_with(|| tab.clone());
            tab.connect_toggled(glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[strong]
                shown,
                move |tab| {
                    if tab.is_active() && !this.rebuilding.get() {
                        this.choose(&shown);
                    }
                }
            ));
            self.row.append(&tab);
            tabs.push((shown, count, tab));
        }
        self.tabs.replace(tabs);
        self.rebuilding.set(false);
        if !is_there {
            // The last game of what was shown is gone: back to all games
            self.select(&Shown::All);
        }
    }

    fn choose(&self, shown: &Shown) {
        self.selected.replace(shown.clone());
        let tab = self.tab(shown);
        if let Some(tab) = &tab {
            // After it has a place, if it is new
            glib::idle_add_local_once(glib::clone!(
                #[weak(rename_to = view)]
                self.view,
                #[weak]
                tab,
                move || {
                    if tab.is_ancestor(&view) {
                        view.scroll_to(&tab, None);
                    }
                }
            ));
        }
        if let Some(callback) = self.callback.borrow().as_ref() {
            callback(shown.clone());
        }
    }

    fn tab(&self, shown: &Shown) -> Option<gtk::ToggleButton> {
        let tabs = self.tabs.borrow();
        let tab = tabs.iter().find(|(known, ..)| known == shown);
        tab.map(|(.., tab)| tab.clone())
    }

    pub fn rows(&self) -> Vec<(Shown, usize)> {
        let tabs = self.tabs.borrow();
        tabs.iter()
            .map(|(shown, count, _)| (shown.clone(), *count))
            .collect()
    }

    pub fn selected(&self) -> Shown {
        self.selected.borrow().clone()
    }

    /// The names of the collections, in order.
    pub fn collections(&self) -> Vec<String> {
        let names = self
            .rows()
            .into_iter()
            .filter_map(|(shown, _)| match shown {
                Shown::Collection(name) => Some(name),
                _ => None,
            });
        names.collect()
    }

    pub fn select(&self, shown: &Shown) {
        if let Some(tab) = self.tab(shown) {
            if tab.is_active() {
                self.choose(shown);
            } else {
                tab.set_active(true);
            }
        }
    }

    /// The tab of the hidden games exists while it is open. `update` has to follow.
    pub fn open_hidden(&self) {
        self.selected.replace(Shown::Hidden);
    }

    /// Go to the next tab, or to the previous one with -1.
    pub fn step(&self, step: i32) {
        let selected = self.selected();
        let rows = self.rows();
        let current = rows.iter().position(|(shown, _)| *shown == selected);
        let next = current.and_then(|current| current.checked_add_signed(step as isize));
        if let Some((shown, _)) = next.and_then(|next| rows.get(next)) {
            self.select(shown);
        }
    }

    pub fn grab_focus(&self) -> bool {
        self.tab(&self.selected())
            .is_some_and(|tab| tab.grab_focus())
    }
}
