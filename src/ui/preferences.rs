//! The preferences.

use adw::prelude::*;

pub struct Preferences {
    pub dialog: adw::PreferencesDialog,
    pub exit_after_launch: adw::SwitchRow,
    pub cover_launches_game: adw::SwitchRow,
    pub remove_all: adw::ButtonRow,
}

impl Preferences {
    pub fn new() -> Self {
        let exit_after_launch = adw::SwitchRow::builder()
            .title("Exit After Launching Games")
            .build();
        let cover_launches_game = adw::SwitchRow::builder()
            .title("Cover Image Launches Game")
            .subtitle("Swaps the behavior of the cover image and the play button")
            .build();
        let behavior = adw::PreferencesGroup::builder().title("Behavior").build();
        behavior.add(&exit_after_launch);
        behavior.add(&cover_launches_game);

        let remove_all = adw::ButtonRow::builder().title("Remove All Games").build();
        // Not in the builder: that would replace the classes of the row
        remove_all.add_css_class("destructive-action");
        let danger = adw::PreferencesGroup::builder()
            .title("Danger Zone")
            .build();
        danger.add(&remove_all);

        let page = adw::PreferencesPage::builder()
            .title("General")
            .icon_name("user-home-symbolic")
            .build();
        page.add(&behavior);
        page.add(&danger);
        let dialog = adw::PreferencesDialog::new();
        dialog.add(&page);
        Self {
            dialog,
            exit_after_launch,
            cover_launches_game,
            remove_all,
        }
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self::new()
    }
}
