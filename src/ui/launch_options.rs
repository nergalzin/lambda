//! Giving launch options to a game of Steam.

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::import::Source;
use crate::launch;
use crate::launch_options;
use crate::online::steam_id;
use crate::ui::item::GameItem;
use crate::ui::window::{MainWindow, Undo};

impl MainWindow {
    pub(super) fn steam_folder(&self) -> Option<PathBuf> {
        self.places
            .locate(Source::Steam, &self.settings.borrow().import)
    }

    /// Ask first, with what the game has now. Returns the dialog and where the new ones can be
    /// changed, when they can be applied.
    pub fn ask_launch_options(
        self: &Rc<Self>,
        item: &GameItem,
        new: &str,
    ) -> Option<(adw::AlertDialog, adw::EntryRow)> {
        let game = item.game().clone();
        let id = steam_id(&game)?.to_owned();
        if (self.is_steam_running.get())() {
            self.show_steam_is_open(&id, new);
            return None;
        }
        let Some(folder) = self.steam_folder() else {
            self.toast("The library of Steam was not found");
            return None;
        };
        let now = match launch_options::read(&folder, &id) {
            Ok(now) => now.unwrap_or_default(),
            Err(error) => {
                self.toast(&format!("Couldn't read the launch options: {error}"));
                return None;
            }
        };
        if now == new {
            self.toast(&format!("{} already has them", game.name));
            return None;
        }

        let current = adw::ActionRow::builder()
            .title("Now")
            .subtitle(if now.is_empty() { "None" } else { &now })
            .use_markup(false)
            .css_classes(["property"])
            .build();
        let entry = adw::EntryRow::builder().title("New").text(new).build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        // They are long, but a small window has no room
        list.set_width_request((self.window.width() - 120).clamp(240, 560));
        list.append(&current);
        list.append(&entry);
        let text = if now.is_empty() {
            "Steam will use them every time it starts the game."
        } else {
            "The new ones take the place of the ones the game has. To keep some, add them to the new ones."
        };
        let dialog = adw::AlertDialog::new(
            Some(&format!("Launch Options of {}", game.name)),
            Some(text),
        );
        dialog.set_extra_child(Some(&list));
        dialog.set_prefer_wide_layout(true);
        dialog.add_responses(&[("cancel", "Cancel"), ("apply", "Apply")]);
        dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("apply"));
        dialog.set_close_response("cancel");
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                entry,
                move |_, response| {
                    if response == "apply" {
                        let new = entry.text();
                        let new = Some(new.trim()).filter(|new| !new.is_empty());
                        if let Some(old) = this.write_launch_options(&id, new) {
                            this.toast_undo(
                                &format!("Launch options of {} changed", game.name),
                                Undo::LaunchOptions(id.clone(), old),
                            );
                        }
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        Some((dialog, entry))
    }

    /// Returns what there was, when it was saved.
    pub(super) fn write_launch_options(
        &self,
        id: &str,
        options: Option<&str>,
    ) -> Option<Option<String>> {
        // It may have been opened while the question was there
        if (self.is_steam_running.get())() {
            self.toast("Close Steam first: it would undo the change");
            return None;
        }
        let written = self
            .steam_folder()
            .ok_or_else(|| std::io::Error::other("the library of Steam was not found"))
            .and_then(|folder| launch_options::write(&folder, id, options));
        written
            .inspect_err(|error| {
                self.toast(&format!("Couldn't change the launch options: {error}"))
            })
            .ok()
    }

    fn show_steam_is_open(self: &Rc<Self>, id: &str, new: &str) {
        let dialog = adw::AlertDialog::new(
            Some("Steam Is Open"),
            Some(
                "It would undo the change when it closes. Close Steam and try again, or copy the \
                 launch options and paste them in the properties of the game.",
            ),
        );
        dialog.add_responses(&[("cancel", "Cancel"), ("copy", "Copy and Open Properties")]);
        dialog.set_response_appearance("copy", adw::ResponseAppearance::Suggested);
        dialog.set_close_response("cancel");
        let (id, new) = (id.to_owned(), new.to_owned());
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response != "copy" {
                        return;
                    }
                    this.window.clipboard().set_text(&new);
                    this.open_steam_properties(&id, "Copied. Paste them in Launch Options");
                }
            ),
        );
        dialog.present(Some(&self.window));
    }

    /// `next` is what the user has to do there.
    pub(super) fn open_steam_properties(&self, id: &str, next: &str) {
        self.open_in_steam(&format!("steam://gameproperties/{id}"), next);
    }

    /// Open one of the addresses of Steam, which starts it, and say what to do there. Returns
    /// whether it could.
    pub(super) fn open_in_steam(&self, address: &str, next: &str) -> bool {
        let result = (self.open_address.get())(address);
        match &result {
            Ok(()) => self.toast(next),
            Err(error) => self.toast(&format!("Couldn't open Steam: {error}")),
        }
        result.is_ok()
    }

    /// The reports or the versions of Proton are in the place of the library.
    pub(super) fn in_other_page(&self) -> bool {
        self.pages.visible_child_name().as_deref() != Some("library")
    }
}

pub(super) fn open_address(address: &str) -> std::io::Result<()> {
    launch::run(&format!("xdg-open {address}"), &glib::home_dir())
}
