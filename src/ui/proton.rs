//! Choosing the version of Proton of a game of Steam.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::online::steam_id;
use crate::proton::{self, Choice, Origin, Tool};
use crate::ui::item::GameItem;
use crate::ui::window::{MainWindow, Undo};

pub struct ProtonDialog {
    pub dialog: adw::Dialog,
    /// Each version, and first none, for the one Steam chooses
    pub rows: Vec<(Option<String>, adw::ActionRow)>,
    /// Shown while Steam is open
    pub banner: adw::Banner,
}

impl MainWindow {
    pub fn choose_proton(self: &Rc<Self>, item: &GameItem) -> Option<ProtonDialog> {
        let game = item.game().clone();
        let id = steam_id(&game)?.to_owned();
        let Some(folder) = self.steam_folder() else {
            self.toast("The library of Steam was not found");
            return None;
        };
        let choice = match proton::read(&folder, &id) {
            Ok(choice) => choice,
            Err(error) => {
                self.toast(&format!("Couldn't read the settings of Steam: {error}"));
                return None;
            }
        };
        let tools = proton::installed(&folder, &self.places.system_data);
        let is_open = (self.is_steam_running.get())();

        let group = adw::PreferencesGroup::builder()
            .description("With one of these, a game made for Linux uses its version for Windows.")
            .build();
        let automatic = adw::PreferencesGroup::new();
        let page = adw::PreferencesPage::new();
        page.add(&automatic);
        page.add(&group);
        let banner = adw::Banner::builder()
            .title("Steam is open and would undo the change. Close it and come back.")
            .button_label("Open Properties")
            .revealed(is_open)
            .build();
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("Proton", &game.name))
            .build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&banner);
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title("Proton")
            .content_width(460)
            .content_height(520)
            .child(&view)
            .build();
        banner.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            dialog,
            #[strong]
            id,
            move |_| {
                dialog.close();
                this.open_steam_properties(&id, "Choose it in Compatibility");
            }
        ));

        let mut rows = Vec::new();
        for (tool, title, subtitle) in versions(&choice, &tools) {
            let row = adw::ActionRow::builder()
                .title(&title)
                .subtitle(&subtitle)
                .use_markup(false)
                .build();
            let is_current = tool == choice.game;
            let is_installed = tool
                .as_ref()
                .is_none_or(|tool| tools.iter().any(|known| known.id == *tool));
            if is_current {
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_tooltip_text(Some("In use"));
                row.add_suffix(&mark);
            }
            if !is_installed {
                row.add_css_class("warning");
            }
            row.set_activatable(!is_open && is_installed);
            row.set_sensitive(!is_open || is_current);
            row.connect_activated(glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[weak]
                dialog,
                #[strong]
                tool,
                #[strong]
                id,
                #[strong(rename_to = name)]
                game.name,
                move |_| {
                    // What happens is said in the window
                    dialog.close();
                    if is_current {
                        return;
                    }
                    if let Some(old) = this.write_proton(&id, tool.as_deref()) {
                        let text = match &tool {
                            Some(_) => format!("{name} will use {title}"),
                            None => format!("Steam will choose the Proton of {name}"),
                        };
                        this.toast_undo(&text, Undo::Proton(id.clone(), old));
                    }
                }
            ));
            if tool.is_none() {
                automatic.add(&row);
            } else {
                group.add(&row);
            }
            rows.push((tool, row));
        }
        group.set_visible(rows.len() > 1);
        let manage = gtk::Button::builder()
            .label("Manage Versions")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        manage.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[weak]
            dialog,
            move |_| {
                dialog.close();
                this.show_proton_versions();
            }
        ));
        let more = adw::PreferencesGroup::new();
        more.add(&manage);
        page.add(&more);
        dialog.present(Some(&self.window));
        Some(ProtonDialog {
            dialog,
            rows,
            banner,
        })
    }

    /// Returns what there was, when it was saved.
    pub(super) fn write_proton(&self, id: &str, tool: Option<&str>) -> Option<Option<String>> {
        // It may have been opened while the dialog was there
        if (self.is_steam_running.get())() {
            self.toast("Close Steam first: it would undo the change");
            return None;
        }
        self.steam_folder()
            .ok_or_else(|| std::io::Error::other("the library of Steam was not found"))
            .and_then(|folder| proton::write(&folder, id, tool))
            .inspect_err(|error| self.toast(&format!("Couldn't change the Proton: {error}")))
            .ok()
    }
}

/// The versions with their title and subtitle. The one in use is there also when it is not
/// installed anymore.
fn versions(choice: &Choice, tools: &[Tool]) -> Vec<(Option<String>, String, String)> {
    let default = match &choice.default {
        Some(id) => format!(
            "The one Valve chose for this game, or {}",
            proton::name(id, tools)
        ),
        None => "The one Valve chose for this game, if there is one".into(),
    };
    let mut rows = vec![(None, "Default of Steam".to_owned(), default)];
    if let Some(id) = &choice.game
        && !tools.iter().any(|tool| tool.id == *id)
    {
        let text = "Not found in this computer. Choose another one";
        let name = proton::name(id, tools).to_owned();
        rows.push((Some(id.clone()), name, text.into()));
    }
    rows.extend(tools.iter().map(|tool| {
        let origin = match tool.origin {
            Origin::User => "In the folder of Steam",
            Origin::System => "Installed in the system",
            Origin::Valve => "From Valve",
        };
        (Some(tool.id.clone()), tool.name.clone(), origin.to_owned())
    }));
    rows
}
