use std::sync::Once;

use gtk::{gdk, gio};

use crate::update;

pub mod collections;
mod controller;
mod current;
pub mod directions;
pub mod editor;
pub mod explain;
pub mod game_menu;
pub mod games;
pub mod hero;
pub mod hints;
pub mod images;
pub mod import_page;
pub mod item;
mod launch_options;
pub mod main_menu;
mod online;
pub mod online_page;
pub mod preferences;
pub mod proton;
pub mod proton_games;
pub mod proton_page;
pub mod protondb_page;
pub mod stage;
pub mod tabs;
pub mod tile;
pub mod top;
pub mod updates;
pub mod window;

/// Icons and style, for the whole process.
fn load_resources() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        gio::resources_register_include!("lambda.gresource").expect("built into the program");
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let icons = gtk::IconTheme::for_display(&display);
        icons.add_resource_path("/io/github/nergalzin/Lambda/icons");
        if let Some(folder) = update::appimage_icons() {
            icons.add_search_path(folder);
        }
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("../../data/style.css"));
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            // Themes of the user are for common windows: they would break this page
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    });
}
