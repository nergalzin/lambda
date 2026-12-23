//! Favorites, and the collections of the user. A collection is a name that its games have: it
//! appears with its first game and goes away with the last one.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::game::Game;
use crate::ui::item::GameItem;
use crate::ui::sidebar::Shown;
use crate::ui::window::{MainWindow, Undo};

type Change = Box<dyn Fn(&str, bool)>;

/// The collections of one game.
pub struct CollectionsDialog {
    pub dialog: adw::Dialog,
    pub new: adw::EntryRow,
    pub rows: RefCell<Vec<adw::SwitchRow>>,
    group: adw::PreferencesGroup,
    /// Called with a name and whether the game is in it
    change: Change,
}

impl CollectionsDialog {
    fn new(title: &str, change: impl Fn(&str, bool) + 'static) -> Rc<Self> {
        let new = adw::EntryRow::builder()
            .title("New Collection")
            .show_apply_button(true)
            .build();
        let add = adw::PreferencesGroup::new();
        add.add(&new);
        let group = adw::PreferencesGroup::builder().visible(false).build();
        let page = adw::PreferencesPage::new();
        page.add(&group);
        page.add(&add);
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("Collections", title))
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title("Collections")
            .content_width(420)
            .content_height(460)
            .child(&view)
            .build();
        let this = Rc::new(Self {
            dialog,
            new,
            rows: RefCell::default(),
            group,
            change: Box::new(change),
        });
        this.new.connect_apply(glib::clone!(
            #[weak]
            this,
            move |entry| {
                let name = entry.text().trim().to_owned();
                entry.set_text("");
                if !name.is_empty() {
                    this.add_new(&name);
                }
            }
        ));
        // The dialog owns its state until it closes
        let owner = RefCell::new(Some(this.clone()));
        this.dialog.connect_closed(move |_| {
            owner.take();
        });
        this
    }

    fn add_new(self: &Rc<Self>, name: &str) {
        let known = self
            .rows
            .borrow()
            .iter()
            .find(|row| same(&row.title(), name))
            .cloned();
        match known {
            Some(row) => row.set_active(true),
            None => {
                self.add_row(name, true);
                (self.change)(name, true);
            }
        }
    }

    fn add_row(self: &Rc<Self>, name: &str, active: bool) {
        let row = adw::SwitchRow::builder()
            .title(name)
            .use_markup(false)
            .active(active)
            .build();
        row.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |row| (this.change)(&row.title(), row.is_active())
        ));
        self.group.add(&row);
        self.group.set_visible(true);
        self.rows.borrow_mut().push(row);
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl MainWindow {
    pub(super) fn toggle_favorite(self: &Rc<Self>, item: &GameItem) {
        let mut game = item.game().clone();
        game.favorite = !game.favorite;
        let text = if game.favorite {
            "added to"
        } else {
            "removed from"
        };
        let text = format!("{} {text} the favorites", game.name);
        if self.update(item, game) {
            self.toast(&text);
        }
    }

    pub fn choose_collections(self: &Rc<Self>, item: &GameItem) -> Rc<CollectionsDialog> {
        let game = item.game().clone();
        let change = glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[strong]
            item,
            move |name: &str, is_in: bool| {
                let mut game = item.game().clone();
                game.collections.retain(|known| known != name);
                if is_in {
                    game.collections.push(name.into());
                }
                this.update(&item, game);
            }
        );
        let dialog = CollectionsDialog::new(&game.name, change);
        for name in self.collections() {
            dialog.add_row(&name, game.collections.contains(&name));
        }
        dialog.dialog.present(Some(&self.window));
        dialog
    }

    /// Every collection, also the ones that only have hidden games.
    fn collections(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .games
            .iter::<GameItem>()
            .flatten()
            .flat_map(|item| item.game().collections.clone())
            .collect();
        names.sort_by_key(|name| (name.to_lowercase(), name.clone()));
        names.dedup();
        names
    }

    /// Rename or delete the collection that is shown.
    pub fn edit_collection(self: &Rc<Self>) -> Option<(adw::AlertDialog, gtk::Entry)> {
        let Shown::Collection(name) = self.sidebar.selected() else {
            return None;
        };
        let entry = gtk::Entry::builder()
            .text(&name)
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::new(
            Some("Edit Collection"),
            Some("Deleting a collection does not remove its games."),
        );
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[
            ("cancel", "Cancel"),
            ("delete", "Delete"),
            ("rename", "Rename"),
        ]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        entry.connect_changed(glib::clone!(
            #[weak]
            dialog,
            move |entry| {
                dialog.set_response_enabled("rename", !entry.text().trim().is_empty());
            }
        ));
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                entry,
                move |_, response| match response {
                    "delete" => this.replace_collection(&name, None),
                    "rename" => this.replace_collection(&name, Some(entry.text().trim())),
                    _ => {}
                }
            ),
        );
        dialog.present(Some(&self.window));
        Some((dialog, entry))
    }

    fn replace_collection(self: &Rc<Self>, old: &str, new: Option<&str>) {
        let new = new.filter(|new| !new.is_empty());
        if new == Some(old) {
            return;
        }
        // One that exists already, maybe with other capitals, gets the games
        let names = self.collections();
        let known = names
            .iter()
            .find(|name| *name != old && new.is_some_and(|new| same(name, new)));
        let new = known.map(String::as_str).or(new);
        let items: Vec<_> = self.games.iter::<GameItem>().flatten().collect();
        let mut before = Vec::new();
        for item in items {
            let game = item.game().clone();
            if !game.collections.iter().any(|name| name == old) {
                continue;
            }
            let mut collections = game.collections.clone();
            collections.retain(|name| name != old && Some(name.as_str()) != new);
            collections.extend(new.map(str::to_owned));
            before.push((game.game_id.clone(), game.collections.clone()));
            self.update(
                &item,
                Game {
                    collections,
                    ..game
                },
            );
        }
        let text = match new {
            Some(new) => {
                self.sidebar.select(&Shown::Collection(new.into()));
                format!("{old} renamed to {new}")
            }
            None => format!("{old} deleted"),
        };
        self.toast_undo(&text, Undo::Collections(before));
    }
}
