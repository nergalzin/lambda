//! The list of sources: all games, the ones added by hand, Steam, Heroic...

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{glib, pango};

use crate::platform::{source_icon, source_name};

pub struct Sidebar {
    pub page: adw::NavigationPage,
    pub list: gtk::ListBox,
    /// The source of each row and how many games it has. `None` is all games.
    rows: RefCell<Vec<(Option<String>, usize)>>,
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
        Rc::new(Self {
            page: adw::NavigationPage::new(&view, "Lambda"),
            list,
            rows: RefCell::default(),
            rebuilding: Cell::new(false),
        })
    }

    /// Called with the chosen source, or `None` for all games.
    pub fn connect_selected(self: &Rc<Self>, callback: impl Fn(Option<&str>) + 'static) {
        self.list.connect_row_selected(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, row| {
                if this.rebuilding.get() {
                    return;
                }
                let source =
                    row.and_then(|row| this.rows.borrow().get(row.index() as usize)?.0.clone());
                callback(source.as_deref());
            }
        ));
    }

    /// Show the sources that have games, the biggest first.
    pub fn update(&self, counts: &BTreeMap<String, usize>) {
        let mut sources: Vec<_> = counts
            .iter()
            .map(|(source, count)| (Some(source.clone()), *count))
            .collect();
        sources.sort_by_key(|(source, count)| {
            (
                source.as_deref() != Some("imported"),
                std::cmp::Reverse(*count),
            )
        });
        let mut rows = vec![(None, counts.values().sum())];
        rows.append(&mut sources);
        if *self.rows.borrow() == rows {
            return;
        }

        let selected = self.selected();
        self.rebuilding.set(true);
        self.list.remove_all();
        for (source, count) in &rows {
            self.list.append(&row(source.as_deref(), *count));
        }
        let position = rows.iter().position(|(source, _)| *source == selected);
        self.rows.replace(rows);
        if let Some(position) = position {
            self.select_position(position);
        }
        self.rebuilding.set(false);
        if position.is_none() {
            // The last game of the source is gone: back to all games
            self.select_position(0);
        }
    }

    pub fn selected(&self) -> Option<String> {
        let row = self.list.selected_row()?;
        self.rows.borrow().get(row.index() as usize)?.0.clone()
    }

    pub fn select(&self, source: Option<&str>) {
        let position = self
            .rows
            .borrow()
            .iter()
            .position(|(known, _)| known.as_deref() == source);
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

fn row(source: Option<&str>, count: usize) -> gtk::Box {
    let (icon, name) = match source {
        Some(source) => (source_icon(source), source_name(source)),
        None => ("view-grid-symbolic".into(), "All Games"),
    };
    let row = gtk::Box::builder()
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(6)
        .margin_end(6)
        .build();
    row.append(&gtk::Image::from_icon_name(&icon));
    row.append(
        &gtk::Label::builder()
            .label(name)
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
