//! The page of the preferences about what uses the internet.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::online::OnlineSettings;

pub struct OnlinePage {
    pub page: adw::PreferencesPage,
    pub protondb: adw::SwitchRow,
    pub steam: adw::SwitchRow,
    pub ge_proton: adw::SwitchRow,
    pub key: adw::PasswordEntryRow,
    pub sgdb: adw::SwitchRow,
    pub prefer: adw::SwitchRow,
    pub animated: adw::SwitchRow,
    /// Downloads the covers of the games that are already in the library.
    pub update: gtk::Button,
    spinner: adw::Spinner,
}

impl OnlinePage {
    pub fn new(settings: OnlineSettings, on_change: impl Fn(OnlineSettings) + 'static) -> Self {
        let has_key = !settings.sgdb_key.is_empty();
        let uses_sgdb = settings.uses_sgdb();
        let current = settings.clone();
        let settings = Rc::new(RefCell::new(settings));
        let on_change = Rc::new(on_change);
        let change = move |change: &dyn Fn(&mut OnlineSettings)| {
            change(&mut settings.borrow_mut());
            let settings = settings.borrow().clone();
            on_change(settings);
        };

        let switch = |title: &str, subtitle: &str| {
            adw::SwitchRow::builder()
                .title(title)
                .subtitle(subtitle)
                .build()
        };
        let protondb = switch(
            "ProtonDB",
            "Shows how well games run on Linux. Sends the Steam ID or the title of your games to \
             Steam and ProtonDB, and to GitHub when you open the reports of one",
        );
        let steam = switch(
            "Steam Game Data",
            "Completes the developer of your Steam games. Sends their Steam ID to Steam",
        );
        let ge_proton = switch(
            "GE-Proton Versions",
            "Looks for new ones when you open Proton Versions. Sends nothing about you or your games \
             to GitHub",
        );
        let data = adw::PreferencesGroup::builder()
            .title("Game Data")
            .description("Everything in this page is off until you turn it on")
            .build();
        data.add(&protondb);
        data.add(&steam);
        data.add(&ge_proton);

        let key = adw::PasswordEntryRow::builder().title("API Key").build();
        let sgdb = switch(
            "Download Covers and Backgrounds",
            "For the games you import. Sends their Steam ID or title to SteamGridDB",
        );
        let prefer = switch(
            "Prefer Over Official Covers",
            "Covers you chose are never replaced",
        );
        let animated = switch(
            "Prefer Animated Covers",
            "The one of the game that is chosen moves",
        );
        let update = gtk::Button::builder()
            .label("Update")
            .valign(gtk::Align::Center)
            .build();
        let spinner = adw::Spinner::builder().visible(false).build();
        let update_row = adw::ActionRow::builder()
            .title("Update Covers")
            .subtitle("Download covers and backgrounds for the games already in your library")
            .build();
        update_row.add_suffix(&spinner);
        update_row.add_suffix(&update);
        let covers = adw::PreferencesGroup::builder()
            .title("SteamGridDB")
            .description(
                "It needs a free key, which you can get \
                 <a href=\"https://www.steamgriddb.com/profile/preferences/api\">here</a>. \
                 It is kept in this computer, in a file only you can read.",
            )
            .build();
        covers.add(&key);
        for row in [&sgdb, &prefer, &animated] {
            covers.add(row);
        }
        covers.add(&update_row);

        sgdb.set_sensitive(has_key);
        for row in [
            prefer.upcast_ref::<gtk::Widget>(),
            animated.upcast_ref(),
            update_row.upcast_ref(),
        ] {
            row.set_sensitive(uses_sgdb);
            sgdb.bind_property("active", row, "sensitive").build();
        }

        let page = adw::PreferencesPage::builder()
            .title("Online")
            .icon_name("network-workgroup-symbolic")
            .build();
        page.add(&data);
        page.add(&covers);
        let this = Self {
            page,
            protondb,
            steam,
            ge_proton,
            key,
            sgdb,
            prefer,
            animated,
            update,
            spinner,
        };
        this.protondb.set_active(current.protondb);
        this.steam.set_active(current.steam);
        this.ge_proton.set_active(current.ge_proton);
        this.key.set_text(&current.sgdb_key);
        this.sgdb.set_active(current.sgdb);
        this.prefer.set_active(current.sgdb_prefer);
        this.animated.set_active(current.sgdb_animated);
        // After showing the values, which are not changes
        this.connect(change);
        this
    }

    fn connect(&self, change: impl Fn(&dyn Fn(&mut OnlineSettings)) + Clone + 'static) {
        type Field = fn(&mut OnlineSettings) -> &mut bool;
        let rows: [(&adw::SwitchRow, Field); 6] = [
            (&self.protondb, |s| &mut s.protondb),
            (&self.steam, |s| &mut s.steam),
            (&self.ge_proton, |s| &mut s.ge_proton),
            (&self.sgdb, |s| &mut s.sgdb),
            (&self.prefer, |s| &mut s.sgdb_prefer),
            (&self.animated, |s| &mut s.sgdb_animated),
        ];
        for (row, field) in rows {
            let change = change.clone();
            row.connect_active_notify(move |row| {
                change(&|settings| *field(settings) = row.is_active());
            });
        }
        let sgdb = self.sgdb.downgrade();
        self.key.connect_changed(move |row| {
            let key = row.text().trim().to_owned();
            change(&|settings| settings.sgdb_key.clone_from(&key));
            // Replacing the text passes through an empty one: the switch stays as it is
            if let Some(sgdb) = sgdb.upgrade() {
                sgdb.set_sensitive(!key.is_empty());
            }
        });
    }

    pub fn set_updating(&self, updating: bool) {
        self.spinner.set_visible(updating);
        self.update.set_visible(!updating);
    }
}
