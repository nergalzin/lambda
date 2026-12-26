//! The guide of launch options: all of them, or the parts of the ones of a report.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{glib, pango};

use crate::explain::{ENTRIES, Entry, Part, State, explain};
use crate::ui::window::MainWindow;

pub struct Guide {
    pub dialog: adw::Dialog,
    pub search: gtk::SearchEntry,
    pages: gtk::Stack,
    groups: Vec<(adw::PreferencesGroup, Vec<(adw::ActionRow, String)>)>,
}

impl Guide {
    fn new() -> Rc<Self> {
        let page = adw::PreferencesPage::new();
        let intro = adw::PreferencesGroup::builder()
            .description(
                "They go in the properties of a game in Steam, before %command%, or in the reports \
                 of ProtonDB with Apply. Use only the ones that solve a problem you have: more is \
                 not better.",
            )
            .build();
        page.add(&intro);
        let mut groups: Vec<(adw::PreferencesGroup, Vec<_>)> = Vec::new();
        for entry in ENTRIES {
            if groups
                .last()
                .is_none_or(|(group, _)| group.title() != entry.group)
            {
                let group = adw::PreferencesGroup::builder().title(entry.group).build();
                page.add(&group);
                groups.push((group, Vec::new()));
            }
            if let Some((group, rows)) = groups.last_mut() {
                let row = row(entry.names[0], Some(entry));
                group.add(&row);
                let words = format!("{} {}", entry.names.join(" "), entry.text).to_lowercase();
                rows.push((row, words));
            }
        }
        let none = adw::StatusPage::builder()
            .icon_name("system-search-symbolic")
            .title("Nothing Found")
            .description("Lambda explains the ones that are used the most.")
            .build();
        let pages = gtk::Stack::new();
        pages.add_named(&page, Some("all"));
        pages.add_named(&none, Some("none"));
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Name, or what it does")
            .hexpand(true)
            .build();
        let bar = adw::Clamp::builder()
            .maximum_size(560)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(6)
            .child(&search)
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.add_top_bar(&bar);
        view.set_content(Some(&pages));
        let dialog = adw::Dialog::builder()
            .title("Launch Options Guide")
            .content_width(700)
            .content_height(720)
            .child(&view)
            .build();
        let this = Rc::new(Self {
            dialog,
            search,
            pages,
            groups,
        });
        this.search.connect_search_changed(glib::clone!(
            #[weak]
            this,
            move |_| this.filter()
        ));
        // The dialog owns its state until it closes
        let owner = std::cell::RefCell::new(Some(this.clone()));
        this.dialog.connect_closed(move |_| {
            owner.take();
        });
        this
    }

    fn filter(&self) {
        let text = self.search.text().to_lowercase();
        let words: Vec<_> = text.split_whitespace().collect();
        let mut any = false;
        for (group, rows) in &self.groups {
            let mut some = false;
            for (row, about) in rows {
                let is_shown = words.iter().all(|word| about.contains(word));
                row.set_visible(is_shown);
                some |= is_shown;
            }
            group.set_visible(some);
            any |= some;
        }
        self.pages
            .set_visible_child_name(if any { "all" } else { "none" });
    }
}

fn row(title: &str, entry: Option<&'static Entry>) -> adw::ActionRow {
    let text = entry.map_or(
        "Lambda does not know this one. Look for it before you use it.",
        |entry| entry.text,
    );
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(title)
        .subtitle(text)
        .title_lines(0)
        .subtitle_lines(0)
        .build();
    let state = match entry.map(|entry| entry.state) {
        Some(State::Old) => "Not needed today".to_owned(),
        Some(State::Only(versions)) => format!("Only in {versions}"),
        _ => return row,
    };
    let state = gtk::Label::builder()
        .label(state)
        .wrap(true)
        .wrap_mode(pango::WrapMode::Word)
        .max_width_chars(14)
        .xalign(1.0)
        .justify(gtk::Justification::Right)
        .css_classes(["caption", "dim-label"])
        .build();
    row.add_suffix(&state);
    row
}

impl MainWindow {
    pub fn show_guide(self: &Rc<Self>) -> Rc<Guide> {
        let guide = Guide::new();
        guide.dialog.present(Some(&self.window));
        guide
    }

    /// Only the parts of this line, in its order.
    pub fn explain(self: &Rc<Self>, line: &str) -> adw::Dialog {
        let group = adw::PreferencesGroup::new();
        for Part { text, entry } in explain(line) {
            group.add(&row(&text, entry));
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let all = gtk::Button::builder()
            .label("All Launch Options")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        let more = adw::PreferencesGroup::new();
        more.add(&all);
        page.add(&more);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title("What These Do")
            .content_width(620)
            .content_height(520)
            .child(&view)
            .build();
        all.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            dialog,
            move |_| {
                dialog.close();
                this.show_guide();
            }
        ));
        dialog.present(Some(&self.window));
        dialog
    }
}
