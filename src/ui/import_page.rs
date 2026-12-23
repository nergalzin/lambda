//! The page of the preferences about importing.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::import::{ImportSettings, Places, Source, is_library};
use crate::platform::{source_icon, source_name};

pub struct ImportPage {
    pub page: adw::PreferencesPage,
    pub automatic: adw::SwitchRow,
    pub remove_missing: adw::SwitchRow,
    /// Opens the list of removed games.
    pub removed: adw::ActionRow,
    /// The row that turns each source on.
    pub sources: Vec<(Source, gtk::Widget)>,
    state: Rc<State>,
}

struct State {
    settings: RefCell<ImportSettings>,
    places: Places,
    on_change: Box<dyn Fn(ImportSettings)>,
    locations: RefCell<Vec<(Source, adw::ActionRow, gtk::Button)>>,
}

impl ImportPage {
    pub fn new(
        settings: ImportSettings,
        places: Places,
        on_change: impl Fn(ImportSettings) + 'static,
    ) -> Self {
        let state = Rc::new(State {
            settings: RefCell::new(settings.clone()),
            places,
            on_change: Box::new(on_change),
            locations: RefCell::default(),
        });

        let automatic = state.switch("Import Games Automatically", |s| &mut s.automatic);
        automatic.set_subtitle("When Lambda starts");
        let remove_missing = state.switch("Remove Uninstalled Games", |s| &mut s.remove_missing);
        remove_missing.set_subtitle("They come back as they were when you install them again");
        let removed = adw::ActionRow::builder()
            .title("Removed Games")
            .subtitle("Games you removed are not imported again")
            .activatable(true)
            .build();
        removed.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let behavior = adw::PreferencesGroup::builder().title("Behavior").build();
        behavior.add(&automatic);
        behavior.add(&remove_missing);
        behavior.add(&removed);

        let group = adw::PreferencesGroup::builder().title("Sources").build();
        let sources = Source::ALL
            .into_iter()
            .map(|source| {
                let row = state.source_row(source, settings.is_enabled(source));
                group.add(&row);
                (source, row)
            })
            .collect();
        state.show_locations();

        let page = adw::PreferencesPage::builder()
            .title("Import")
            .icon_name("document-save-symbolic")
            .build();
        page.add(&behavior);
        page.add(&group);
        Self {
            page,
            automatic,
            remove_missing,
            removed,
            sources,
            state,
        }
    }

    /// Use the library in this folder. Returns whether there is one.
    pub fn set_location(&self, source: Source, folder: PathBuf) -> bool {
        self.state.set_location(source, folder)
    }
}

impl State {
    fn change(&self, change: impl FnOnce(&mut ImportSettings)) {
        change(&mut self.settings.borrow_mut());
        let settings = self.settings.borrow().clone();
        (self.on_change)(settings);
    }

    fn switch(
        self: &Rc<Self>,
        title: &str,
        field: fn(&mut ImportSettings) -> &mut bool,
    ) -> adw::SwitchRow {
        let active = *field(&mut self.settings.borrow_mut());
        let row = adw::SwitchRow::builder()
            .title(title)
            .active(active)
            .build();
        let this = self.clone();
        row.connect_active_notify(move |row| {
            this.change(|settings| *field(settings) = row.is_active());
        });
        row
    }

    fn source_row(self: &Rc<Self>, source: Source, enabled: bool) -> gtk::Widget {
        let icon = gtk::Image::from_icon_name(&source_icon(source.id()));
        let this = self.clone();
        let set_enabled = move |enabled| {
            this.change(|settings| {
                if enabled {
                    settings.disabled.remove(source.id());
                } else {
                    settings.disabled.insert(source.id().into());
                }
            });
        };
        let title = source_name(source.id());
        if source == Source::Desktop {
            // Nothing to set up
            let row = adw::SwitchRow::builder()
                .title(title)
                .active(enabled)
                .build();
            row.add_prefix(&icon);
            row.connect_active_notify(move |row| set_enabled(row.is_active()));
            return row.upcast();
        }

        let row = adw::ExpanderRow::builder()
            .title(title)
            .show_enable_switch(true)
            .enable_expansion(enabled)
            .build();
        row.add_prefix(&icon);
        row.connect_enable_expansion_notify(move |row| set_enabled(row.enables_expansion()));
        if source != Source::Flatpak {
            row.add_row(&self.location_row(source));
        }
        for (label, field) in source.options() {
            row.add_row(&self.switch(label, *field));
        }
        row.upcast()
    }

    fn location_row(self: &Rc<Self>, source: Source) -> adw::ActionRow {
        let button = |icon: &str, tooltip: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build()
        };
        let row = adw::ActionRow::builder()
            .title("Library Location")
            .css_classes(["property"])
            .build();
        let reset = button("edit-undo-symbolic", "Find It Automatically");
        reset.connect_clicked(glib::clone!(
            #[strong(rename_to = this)]
            self,
            move |_| {
                this.change(|settings| {
                    settings.locations.remove(source.id());
                });
                this.show_locations();
            }
        ));
        let choose = button("folder-symbolic", "Choose a Folder");
        choose.connect_clicked(glib::clone!(
            #[strong(rename_to = this)]
            self,
            move |button| {
                let window = button.root().and_downcast::<gtk::Window>();
                let (this, button) = (this.clone(), button.clone());
                gtk::FileDialog::new().select_folder(
                    window.as_ref(),
                    gio::Cancellable::NONE,
                    move |folder| {
                        // An error is the user closing the chooser
                        if let Some(folder) = folder.ok().and_then(|folder| folder.path())
                            && !this.set_location(source, folder)
                        {
                            let name = source_name(source.id());
                            let alert = adw::AlertDialog::new(
                                Some("Library Not Found"),
                                Some(&format!(
                                    "This folder is not the one of the {name} library."
                                )),
                            );
                            alert.add_response("close", "Close");
                            alert.present(Some(&button));
                        }
                    },
                );
            }
        ));
        row.add_suffix(&reset);
        row.add_suffix(&choose);
        self.locations
            .borrow_mut()
            .push((source, row.clone(), reset));
        row
    }

    fn set_location(&self, source: Source, folder: PathBuf) -> bool {
        if !is_library(source, &folder) {
            return false;
        }
        self.change(|settings| {
            settings.locations.insert(source.id().into(), folder);
        });
        self.show_locations();
        true
    }

    fn show_locations(&self) {
        let settings = self.settings.borrow();
        for (source, row, reset) in self.locations.borrow().iter() {
            let chosen = settings.locations.get(source.id());
            reset.set_visible(chosen.is_some());
            let text = match (self.places.locate(*source, &settings), chosen) {
                (Some(folder), _) => match folder.strip_prefix(&self.places.home) {
                    Ok(inside) => format!("~/{}", inside.display()),
                    Err(_) => folder.display().to_string(),
                },
                (None, Some(chosen)) => format!("{} (not available)", chosen.display()),
                (None, None) => "Not found".into(),
            };
            row.set_subtitle(&glib::markup_escape_text(&text));
        }
    }
}
