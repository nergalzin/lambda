use std::sync::Once;

use gtk::{gdk, gio};

pub mod banner;
pub mod card;
pub mod collections;
mod controller;
pub mod details;
pub mod editor;
pub mod hints;
mod home;
pub mod import_page;
pub mod item;
mod online;
pub mod online_page;
pub mod preferences;
pub mod rail;
pub mod shelf;
pub mod sidebar;
pub mod window;

/// Icons and style, for the whole process.
fn load_resources() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        gio::resources_register_include!("lambda.gresource").expect("built into the program");
        let Some(display) = gdk::Display::default() else {
            return;
        };
        gtk::IconTheme::for_display(&display)
            .add_resource_path("/io/github/nergalzin/Lambda/icons");
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("../../data/style.css"));
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}
