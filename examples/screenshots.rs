//! Makes the pictures of the README with the real window and a library of made-up games:
//! `screenshots LIBRARY FOLDER`. Run it with scripts/screenshots.sh.

#[path = "../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};

use adw::prelude::*;
use common::server::Server;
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
use serde_json::json;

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
    let server = Server::new(|path, _, _| {
        if path.starts_with("/reports/") {
            (200, reports(path).to_string().into_bytes())
        } else {
            (404, vec![])
        }
    });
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
        protondb_reports: format!("{}/reports", server.address),
        sgdb: nowhere.clone(),
        releases: nowhere.clone(),
        downloads: nowhere.clone(),
        ge_proton: nowhere.clone(),
        ge_downloads: nowhere,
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

    // The main menu is another surface, with its own picture
    for (style, name) in [(1, "menu-compact"), (0, "menu-panel")] {
        let preferences = ui.preferences();
        preferences.menu.set_selected(style);
        act("win.back-to-library", None);
        ui.top.menu.popup();
        pump(600);
        gtk::prelude::GtkWindowExt::set_focus_visible(&ui.window, false);
        pump(300);
        let menu = ui.top.menu.popover().unwrap();
        let (width, height) = (menu.width(), menu.height());
        let snapshot = gtk::Snapshot::new();
        let paintable = gtk::WidgetPaintable::new(Some(&menu));
        paintable.snapshot(&snapshot, width.into(), height.into());
        let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
        let node = snapshot.to_node().expect("the menu is drawn");
        let texture = menu.renderer().unwrap().render_texture(node, Some(&area));
        texture
            .save_to_png(folder.join(format!("{name}.png")))
            .unwrap();
        menu.popdown();
        pump(300);
    }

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

    act("win.protondb", Some("steam_9000003"));
    pump(1500);
    shot("reports");
    act("win.back-to-library", None);
    ui.is_steam_running.set(|| false);
    ui.is_heroic_running.set(|| false);
    protons(&ui.places.home, &ui.places.config);
    ui.show_proton_games(None);
    pump(800);
    shot("proton");
    ui.show_proton_versions();
    wait("the versions", || !ui.proton_page.is_loading());
    shot("versions");
    act("win.back-to-library", None);

    let preferences = ui.preferences();
    pump(500);
    shot("preferences");
    preferences.show(&preferences.import.page);
    shot("import");
    preferences.show(&preferences.online.page);
    shot("online");
    preferences.show(&preferences.import.page);
    preferences.pages.set_visible_child_name("General");
    preferences.categories[0].set_active(true);
    preferences.place.set_selected(1);
    pump(800);
    shot("panel");
    act("win.back-to-library", None);

    // A collection, with the other symbols
    ui.top
        .tabs
        .select(&Shown::Collection("Cozy Evenings".into()));
    ui.on_pad(Event::Connected(1, Family::Playstation));
    press(1, Button::DPadRight);
    shot("collection");
}

/// Steam and Heroic with some versions of Proton, which are empty.
fn protons(home: &Path, config: &Path) {
    let write = |path: PathBuf, text: String| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let steam = home.join(".steam/steam");
    for id in ["GE-Proton11-20", "GE-Proton11-15", "GE-Proton11-9"] {
        let folder = steam.join("compatibilitytools.d").join(id);
        let text = format!(
            "\"compatibilitytools\" {{ \"compat_tools\" {{ \"{id}\" {{ \"from_oslist\" \"windows\" }} }} }}"
        );
        write(folder.join("compatibilitytool.vdf"), text);
        write(folder.join("proton"), String::new());
        // It takes no room in the disk
        let file = std::fs::File::create(folder.join("files")).unwrap();
        file.set_len(1_640_000_000).unwrap();
    }
    write(
        steam.join("steamapps/libraryfolders.vdf"),
        format!("\"path\" \"{}\"", steam.display()),
    );
    write(
        steam.join("steamapps/appmanifest_1493710.acf"),
        "\"StateFlags\" \"4\"\n\"installdir\" \"Proton - Experimental\"".into(),
    );
    let names = [
        "InstallConfigStore",
        "Software",
        "Valve",
        "Steam",
        "CompatToolMapping",
    ];
    let game = |id: &str, tool: &str| format!("\"{id}\"\n{{\n\"name\" \"{tool}\"\n}}\n");
    let text = format!(
        "{}{}{}{}",
        names.map(|name| format!("\"{name}\"\n{{\n")).concat(),
        game("0", "proton_experimental"),
        game("9000003", "GE-Proton11-20"),
        "}\n".repeat(names.len())
    );
    write(steam.join("config/config.vdf"), text);
    let heroic = config.join("heroic");
    let version = |id: &str| {
        let bin = steam.join("compatibilitytools.d").join(id).join("proton");
        json!({"bin": bin, "name": id, "type": "proton"})
    };
    let settings = json!({"defaultSettings": {"wineVersion": version("GE-Proton11-20")}});
    write(heroic.join("config.json"), settings.to_string());
    let game = json!({"regent": {"wineVersion": version("GE-Proton11-9")}});
    write(heroic.join("GamesConfig/regent.json"), game.to_string());
}

/// Made up, as the games.
fn reports(path: &str) -> serde_json::Value {
    let id = path
        .trim_start_matches("/reports/")
        .trim_end_matches(".json");
    json!({
        "app_id": id, "title": "", "total": 48, "works": 45,
        "launch_options": [
            {"text": "gamemoderun mangohud %command%", "problems": [], "reports": 14, "works": 14},
            {"text": "PROTON_ENABLE_WAYLAND=1 %command%", "problems": [], "reports": 6, "works": 5}
        ],
        "reports": [
            {"time": 1_795_000_000, "works": true, "variant": "ge", "proton": "GE-Proton11-9",
                "launch_options": "gamemoderun mangohud %command%", "device": "steam_deck",
                "summary": "Perfect from the first minute",
                "notes": "The controller worked without changing anything, and the text is easy to read.",
                "os": "SteamOS", "cpu": "AMD Custom APU 0405", "ram": "15 GB"},
            {"time": 1_792_000_000, "works": true, "variant": "experimental",
                "summary": "Good, after a small change",
                "faults": {"audio": "It crackled until I changed the output in the game"},
                "os": "Fedora Linux", "cpu": "AMD Ryzen 5 5600", "gpu": "AMD Radeon RX 6600", "ram": "16 GB"}
        ]
    })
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
