//! The preferences.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::game::Game;
use crate::platform::{base_source, source_name};
use crate::ui::import_page::ImportPage;
use crate::ui::online_page::OnlinePage;

pub struct Preferences {
    pub dialog: adw::PreferencesDialog,
    pub exit_after_launch: adw::SwitchRow,
    pub cover_launches_game: adw::SwitchRow,
    pub show_continue_playing: adw::SwitchRow,
    pub hint_mode: adw::ComboRow,
    pub hint_style: adw::ComboRow,
    pub remove_all: adw::ButtonRow,
    pub import: ImportPage,
    pub online: Rc<OnlinePage>,
}

impl Preferences {
    pub fn new(import: ImportPage, online: Rc<OnlinePage>) -> Self {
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
        let show_continue_playing = adw::SwitchRow::builder()
            .title("Continue Playing")
            .subtitle("The games played last, above the library. Needs a tall window")
            .build();
        behavior.add(&show_continue_playing);

        let choice = |title: &str, subtitle: &str, choices: &[&str]| {
            adw::ComboRow::builder()
                .title(title)
                .subtitle(subtitle)
                .model(&gtk::StringList::new(choices))
                .build()
        };
        let hint_mode = choice(
            "Button Hints",
            "What each button does, at the bottom of the window",
            &["While Using a Controller", "Always", "Never"],
        );
        let hint_style = choice(
            "Button Symbols",
            "",
            &["Same as the Controller", "Xbox", "PlayStation"],
        );
        let controller = adw::PreferencesGroup::builder().title("Controller").build();
        controller.add(&hint_mode);
        controller.add(&hint_style);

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
        page.add(&controller);
        page.add(&danger);
        let dialog = adw::PreferencesDialog::new();
        dialog.add(&page);
        dialog.add(&import.page);
        dialog.add(&online.page);
        Self {
            dialog,
            exit_after_launch,
            cover_launches_game,
            show_continue_playing,
            hint_mode,
            hint_style,
            remove_all,
            import,
            online,
        }
    }

    /// Open the list of the games the user removed. `restore` returns whether it worked.
    pub fn show_removed(
        &self,
        games: Vec<Game>,
        restore: impl Fn(Game) -> bool + Clone + 'static,
    ) -> Vec<gtk::Button> {
        let group = adw::PreferencesGroup::new();
        let mut buttons = Vec::new();
        if games.is_empty() {
            group.set_description(Some("There are no removed games"));
        }
        for game in games {
            let row = adw::ActionRow::builder()
                .title(&game.name)
                .use_markup(false)
                .subtitle(source_name(base_source(&game.source)))
                .build();
            let button = gtk::Button::builder()
                .label("Restore")
                .valign(gtk::Align::Center)
                .build();
            button.connect_clicked(glib::clone!(
                #[weak]
                row,
                #[strong]
                restore,
                move |button| {
                    if restore(game.clone()) {
                        button.set_sensitive(false);
                        row.set_subtitle("Restored");
                    }
                }
            ));
            row.add_suffix(&button);
            group.add(&row);
            buttons.push(button);
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&adw::HeaderBar::new());
        view.set_content(Some(&page));
        self.dialog
            .push_subpage(&adw::NavigationPage::new(&view, "Removed Games"));
        buttons
    }
}
