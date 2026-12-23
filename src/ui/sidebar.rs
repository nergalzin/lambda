//! What the library can show: all games, the favorites, the collections, and the sources.

use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{glib, pango};

use crate::game::Game;
use crate::platform::{base_source, source_icon, source_name};

/// Which games the library shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    All,
    Favorites,
    Collection(String),
    /// The first part of the source of the games: "heroic"
    Source(String),
}

impl Shown {
    pub fn has(&self, game: &Game) -> bool {
        match self {
            Self::All => true,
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
        }
    }

    fn icon(&self) -> String {
        match self {
            Self::All => "view-grid-symbolic".into(),
            Self::Favorites => "starred-symbolic".into(),
            Self::Collection(_) => "user-bookmarks-symbolic".into(),
            Self::Source(source) => source_icon(source),
        }
    }
}

pub struct Sidebar {
    pub page: adw::NavigationPage,
    pub list: gtk::ListBox,
    /// What each row shows and how many games it has.
    rows: RefCell<Vec<(Shown, usize)>>,
    rebuilding: Cell<bool>,
}

impl Sidebar {
    pub fn new() -> Rc<Self> {
        let list = gtk::ListBox::builder()
            .css_classes(["navigation-sidebar"])
            .build();
        let header = adw::HeaderBar::new();
        header.pack_start(
            &gtk::Button::builder()
                .icon_name("sidebar-show-symbolic")
                .tooltip_text("Toggle Sidebar")
                .action_name("win.sidebar")
                .build(),
        );
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&list)
                .build(),
        ));
        let this = Rc::new(Self {
            page: adw::NavigationPage::new(&view, "Lambda"),
            list,
            rows: RefCell::default(),
            rebuilding: Cell::new(false),
        });
        // A line before the sources
        this.list.set_header_func(glib::clone!(
            #[weak]
            this,
            move |row, before| {
                let rows = this.rows.borrow();
                let is_source = |row: &gtk::ListBoxRow| {
                    let shown = rows.get(row.index() as usize);
                    shown.is_some_and(|(shown, _)| matches!(shown, Shown::Source(_)))
                };
                let starts = is_source(row) && before.is_some_and(|before| !is_source(before));
                let line = starts.then(|| gtk::Separator::new(gtk::Orientation::Horizontal));
                row.set_header(line.as_ref());
            }
        ));
        this
    }

    /// Called with what the user chose.
    pub fn connect_selected(self: &Rc<Self>, callback: impl Fn(Shown) + 'static) {
        self.list.connect_row_selected(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _| {
                if this.rebuilding.get() {
                    return;
                }
                callback(this.selected());
            }
        ));
    }

    /// Show what these games have. The biggest sources go first.
    pub fn update<'a>(&self, games: impl Iterator<Item = Ref<'a, Game>>) {
        let (mut all, mut favorites) = (0, 0);
        let mut collections = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for game in games {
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
        if *self.rows.borrow() == rows {
            return;
        }

        let selected = self.selected();
        self.rebuilding.set(true);
        self.list.remove_all();
        let position = rows.iter().position(|(shown, _)| *shown == selected);
        let widgets: Vec<_> = rows
            .iter()
            .map(|(shown, count)| row(shown, *count))
            .collect();
        // Before the rows, whose headers look at it
        self.rows.replace(rows);
        for widget in widgets {
            self.list.append(&widget);
        }
        if let Some(position) = position {
            self.select_position(position);
        }
        self.rebuilding.set(false);
        if position.is_none() {
            // The last game of what was shown is gone: back to all games
            self.select_position(0);
        }
    }

    pub fn selected(&self) -> Shown {
        let row = self.list.selected_row();
        let rows = self.rows.borrow();
        row.and_then(|row| rows.get(row.index() as usize))
            .map_or(Shown::All, |(shown, _)| shown.clone())
    }

    /// The names of the collections, in order.
    pub fn collections(&self) -> Vec<String> {
        let rows = self.rows.borrow();
        let names = rows.iter().filter_map(|(shown, _)| match shown {
            Shown::Collection(name) => Some(name.clone()),
            _ => None,
        });
        names.collect()
    }

    pub fn select(&self, shown: &Shown) {
        let position = self
            .rows
            .borrow()
            .iter()
            .position(|(known, _)| known == shown);
        if let Some(position) = position {
            self.select_position(position);
        }
    }

    /// Go to the next source, or to the previous one with -1.
    pub fn step(&self, step: i32) {
        let current = self.list.selected_row().map_or(0, |row| row.index());
        if let Some(row) = self
            .list
            .row_at_index(current + step)
            .filter(|_| current + step >= 0)
        {
            self.list.select_row(Some(&row));
        }
    }

    fn select_position(&self, position: usize) {
        self.list
            .select_row(self.list.row_at_index(position as i32).as_ref());
    }
}

fn row(shown: &Shown, count: usize) -> gtk::Box {
    let row = gtk::Box::builder()
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(6)
        .margin_end(6)
        .build();
    row.append(&gtk::Image::from_icon_name(&shown.icon()));
    row.append(
        &gtk::Label::builder()
            .label(shown.title())
            .hexpand(true)
            .xalign(0.0)
            .ellipsize(pango::EllipsizeMode::End)
            .build(),
    );
    row.append(
        &gtk::Label::builder()
            .label(count.to_string())
            .css_classes(["dim-label"])
            .build(),
    );
    row
}
