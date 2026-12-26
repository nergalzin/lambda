//! Makes the pictures of the README with the real window and a library of made-up games:
//! `screenshots LIBRARY FOLDER`. Run it with scripts/screenshots.sh.

#[path = "../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};

use adw::prelude::*;
use common::{pump, wait};
use gilrs::Button;
use gtk::graphene;
use lambda::gamepad::{Event, Family};
use lambda::import::Places;
use lambda::library::Library;
use lambda::online::Services;
use lambda::settings::{Layout, Settings};
use lambda::ui::tabs::Shown;
use lambda::ui::window::MainWindow;

fn main() {
    let mut arguments = std::env::args_os().skip(1).map(PathBuf::from);
    let root = arguments.next().expect("the library");
    let folder = arguments.next().expect("a folder for the pictures");

    let app = adw::Application::builder()
        .application_id("io.github.nergalzin.Lambda.Screenshots")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    let mut settings = Settings::load(root.join("settings.json"));
    (settings.width, settings.height) = (1440, 900);
    settings.online.protondb = true;
    // Nothing of the computer is read, and nothing is asked to the internet
    let home = root.join("home");
    let places = Places {
        data: home.join(".local/share"),
        config: home.join(".config"),
        system_data: vec![],
        system_flatpak: home.join("flatpak"),
        programs: vec![],
        home,
    };
    let nowhere = "http://127.0.0.1:1".to_owned();
    let services = Services {
        steam: nowhere.clone(),
        protondb: nowhere.clone(),
        protondb_reports: nowhere.clone(),
        sgdb: nowhere.clone(),
        releases: nowhere.clone(),
        downloads: nowhere,
        cache: root.join("cache"),
    };
    lambda::fonts::load(&root.join("cache"));
    let ui = MainWindow::new(&app, Library::new(root), settings, places, services);
    let style = adw::StyleManager::default();
    style.set_color_scheme(adw::ColorScheme::ForceDark);
    ui.present();
    pump(1500);

    let act = |name: &str, target: Option<&str>| {
        let target = target.map(|target| target.to_variant());
        WidgetExt::activate_action(&ui.window, name, target.as_ref()).unwrap();
    };
    let press = |pad, button| {
        ui.on_pad(Event::Button(pad, button, true));
        ui.on_pad(Event::Button(pad, button, false));
        pump(300);
    };
    let shot = |name: &str| {
        // The mark of the focus is only for the pictures with a controller
        if ui.window.visible_dialog().is_some() {
            gtk::prelude::GtkWindowExt::set_focus_visible(&ui.window, false);
        }
        pump(900);
        picture(&ui, &folder.join(format!("{name}.png")));
    };

    // The library, with a controller
    ui.on_pad(Event::Connected(0, Family::Xbox));
    press(0, Button::DPadRight);
    press(0, Button::DPadLeft);
    shot("stage");
    ui.leave_controller();

    ui.set_layout(Layout::Split);
    act("win.select", Some("heroic_gog_regent"));
    shot("split");
    ui.set_layout(Layout::Scroll);
    act("win.select", Some("steam_9000003"));
    shot("scroll");
    ui.set_layout(Layout::Stage);

    let dialog = ui.choose_collections(&ui.find("steam_9000003").unwrap());
    shot("collections");
    dialog.dialog.force_close();
    wait("the dialog to close", || {
        ui.window.visible_dialog().is_none()
    });

    let preferences = ui.preferences();
    preferences
        .dialog
        .set_visible_page(&preferences.import.page);
    shot("import");
    preferences
        .dialog
        .set_visible_page(&preferences.online.page);
    shot("online");
    preferences.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });

    // A collection, with the other symbols
    ui.top
        .tabs
        .select(&Shown::Collection("Cozy Evenings".into()));
    ui.on_pad(Event::Connected(1, Family::Playstation));
    press(1, Button::DPadRight);
    shot("collection");
}

fn picture(ui: &MainWindow, file: &Path) {
    let (width, height) = (ui.window.width(), ui.window.height());
    let snapshot = gtk::Snapshot::new();
    let window = gtk::WidgetPaintable::new(Some(&ui.window));
    window.snapshot(&snapshot, width.into(), height.into());
    let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let node = snapshot.to_node().expect("the window is drawn");
    let renderer = ui.window.renderer().unwrap();
    let texture = renderer.render_texture(node, Some(&area));
    texture.save_to_png(file).unwrap();
}
