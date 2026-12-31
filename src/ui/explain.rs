//! What each part of the launch options of a report does.

use std::rc::Rc;

use adw::prelude::*;
use gtk::pango;

use crate::explain::{Entry, Part, State, explain};
use crate::ui::window::MainWindow;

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
    /// Only the parts of this line, in its order.
    pub fn explain(self: &Rc<Self>, line: &str) -> adw::Dialog {
        let group = adw::PreferencesGroup::new();
        for Part { text, entry } in explain(line) {
            group.add(&row(&text, entry));
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title("What These Do")
            .content_width(620)
            .content_height(520)
            .child(&view)
            .build();
        dialog.present(Some(&self.window));
        dialog
    }
}
