//! The real window on a virtual display (see scripts/test.sh).
//! `LAMBDA_SHOTS=folder` also saves pictures of the window, rendered by the app
//! itself: the screen of the user is never captured.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use common::server::Server;
use common::{pump, wait};
use gilrs::{Axis, Button};
use gtk::{gdk, graphene};
use lambda::gamepad::{Event, Family};
use lambda::import::{Places, Source};
use lambda::library::Library;
use lambda::online::Services;
use lambda::settings::{HintStyle, Settings};
use lambda::ui::card::Card;
use lambda::ui::item::GameItem;
use lambda::ui::sidebar::Shown;
use lambda::ui::window::MainWindow;
use serde_json::{Value, json};

fn main() {
    if std::env::var_os("LAMBDA_VIRTUAL_DISPLAY").is_none() {
        println!("skipped: run scripts/test.sh, which starts a virtual display");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write_library(dir.path());

    let app = adw::Application::builder()
        .application_id("io.github.nergalzin.Lambda.Test")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    let server = Server::new(web);
    let services = server.services(&dir.path().join("cache"));
    let ui = open(&app, dir.path(), services.clone());

    library(&ui, dir.path());
    sidebar(&ui);
    details(&ui, dir.path());
    hide_and_remove(&ui, dir.path());
    edit(&ui, dir.path());
    add(&ui, dir.path());
    import(&ui, dir.path());
    layout(&ui);
    assert!(
        server.asked().is_empty(),
        "nothing is sent until the user wants it"
    );
    online(&ui, dir.path(), &server);
    home(&ui, dir.path());
    controller(&ui, dir.path());
    collections(&ui, dir.path());
    preferences(&app, ui, dir.path(), services);
    println!("ui: ok");
}

fn open(app: &adw::Application, root: &Path, services: Services) -> Rc<MainWindow> {
    let ui = MainWindow::new(
        app,
        Library::new(root.into()),
        Settings::load(root.join("settings.json")),
        Places {
            home: root.join("home"),
            data: root.join("home/data"),
            config: root.join("home/config"),
            system_data: vec![],
            system_flatpak: root.join("home/flatpak"),
            programs: vec![],
        },
        services,
    );
    ui.present();
    wait("cards", || !cards(ui.shelf.grid.upcast_ref()).is_empty());
    pump(300);
    ui
}

fn library(ui: &Rc<MainWindow>, root: &Path) {
    // Last played first, then by name; hidden games are not shown
    assert_eq!(
        names(ui),
        ["Played", "Alpha", "The Beta", "Corrupt", "No Cover"]
    );
    // A corrupt and a missing cover are both looked up and harmless
    wait("covers", || ui.covers.stats().0 == 5);
    shot(ui, "library");

    let shelf = &ui.shelf;
    action(ui, "search", None);
    shelf.search.set_text("STUDIO");
    wait("search by developer", || names(ui) == ["Alpha"]);
    wait("the search bar", || {
        shelf.search.is_mapped() && shelf.search.height() > 20
    });
    // Enter in the search goes to the first result
    shelf.search.emit_activate();
    wait("focus on a result", || {
        focus(ui).is_some_and(|w| w.is_ancestor(&shelf.grid))
    });
    shelf.search.set_text("nothing like this");
    wait("no results", || {
        shelf.stack.visible_child_name().as_deref() == Some("no-results")
    });
    shelf.search.set_text("");
    wait("search cleared", || shelf.shown.n_items() == 5);
    action(ui, "search", None);

    action(ui, "sort", Some("z-a"));
    assert_eq!(
        names(ui),
        ["Played", "No Cover", "Corrupt", "The Beta", "Alpha"]
    );
    assert_eq!(Settings::load(root.join("settings.json")).sort, "z-a");
    action(ui, "sort", Some("last_played"));
}

fn sidebar(ui: &Rc<MainWindow>) {
    action(ui, "sidebar", None);
    assert!(ui.split.shows_sidebar());
    pump(400);
    // All, added by hand, then the sources from the biggest
    assert_eq!(rows(ui), ["All Games 5", "Added 2", "Heroic 2", "Steam 1"]);
    shot(ui, "sidebar");
    ui.sidebar.select(&source("heroic"));
    assert_eq!(names(ui), ["The Beta", "Corrupt"]);

    // Hiding the games of a source one by one: its row goes away, and with it the filter
    action(ui, "hide", Some("beta"));
    assert_eq!(names(ui), ["Corrupt"]);
    assert_eq!(ui.sidebar.selected(), source("heroic"));
    action(ui, "hide", Some("corrupt"));
    assert_eq!(rows(ui), ["All Games 3", "Added 2", "Steam 1"]);
    assert_eq!(names(ui).len(), 3);
    action(ui, "undo", None);
    action(ui, "undo", None);
    assert_eq!(rows(ui), ["All Games 5", "Added 2", "Heroic 2", "Steam 1"]);
}

fn details(ui: &Rc<MainWindow>, root: &Path) {
    // A click or Enter on a card opens the page
    click(ui, "Played");
    wait("the page", || {
        ui.details.title.is_mapped() && ui.details.title.width() > 0
    });
    assert_eq!(ui.details.title.label(), "Played");
    assert!(
        ui.details.dates.label().contains("Last played: 1970"),
        "{}",
        ui.details.dates.label()
    );
    assert!(ui.details.client.is_visible());
    wait("focus on Play", || {
        focus(ui).as_ref() == Some(ui.details.play.upcast_ref())
    });
    wait("the backdrop", || ui.details.backdrop.paintable().is_some());
    pump(400);
    let style = adw::StyleManager::default();
    for (scheme, name) in [
        (adw::ColorScheme::ForceLight, "details"),
        (adw::ColorScheme::ForceDark, "details-dark"),
    ] {
        style.set_color_scheme(scheme);
        pump(400);
        shot(ui, name);
    }
    ui.navigation.pop();

    // A corrupt cover does not keep the page from opening
    action(ui, "details", Some("corrupt"));
    pump(300);
    assert_eq!(ui.details.title.label(), "Corrupt");
    assert!(ui.details.backdrop.paintable().is_none());

    // Play runs the game, saves the date and sorts again
    action(ui, "details", Some("alpha"));
    assert!(!ui.details.client.is_visible());
    ui.details.play.emit_clicked();
    wait("the game to run", || root.join("ran").exists());
    assert!(ui.details.dates.label().ends_with("Last played: Today"));
    assert!(file(root, "alpha")["last_played"].as_i64() > Some(0));
    assert_eq!(names(ui)[0], "Alpha");
    ui.navigation.pop();
}

fn hide_and_remove(ui: &Rc<MainWindow>, root: &Path) {
    action(ui, "details", Some("none"));
    assert_eq!(ui.details.title.label(), "No Cover");
    ui.details.hide.emit_clicked();
    // The page of a game that left the library closes
    wait("the library", || ui.shelf.grid.is_mapped());
    assert!(!names(ui).contains(&"No Cover".into()));
    assert_eq!(file(root, "none")["hidden"], true);

    action(ui, "show-hidden", None);
    wait("the hidden games", || ui.hidden_shelf.grid.is_mapped());
    pump(400);
    assert_eq!(ui.hidden_shelf.shown.n_items(), 2);
    shot(ui, "hidden");
    ui.navigation.pop();
    action(ui, "undo", None);
    assert_eq!(file(root, "none")["hidden"], false);
    assert_eq!(names(ui).len(), 5);

    let before = names(ui);
    action(ui, "remove", Some("alpha"));
    assert!(!names(ui).contains(&"Alpha".into()));
    // Marked, not deleted
    assert_eq!(file(root, "alpha")["removed"], true);
    assert!(root.join("covers/alpha.tiff").exists());
    pump(400);
    shot(ui, "removed");
    action(ui, "undo", None);
    assert_eq!(names(ui), before);
    assert_eq!(file(root, "alpha")["removed"], false);

    pump(600);
    assert!(
        !labels(ui.window.upcast_ref())
            .iter()
            .any(|text| text.ends_with("removed"))
    );

    // Nothing left to undo is not an error
    action(ui, "undo", None);
    assert_eq!(names(ui), before);

    // A game that can't be saved stays as it was
    let games = root.join("games");
    fs::rename(&games, root.join("away")).unwrap();
    fs::write(&games, "not a folder").unwrap();
    action(ui, "remove", Some("alpha"));
    action(ui, "hide", Some("beta"));
    assert_eq!(names(ui), before);
    fs::remove_file(&games).unwrap();
    fs::rename(root.join("away"), &games).unwrap();
}

fn edit(ui: &Rc<MainWindow>, root: &Path) {
    let editor = ui.editor(&ui.find("beta").unwrap());
    wait("the editor", || {
        editor.dialog.is_mapped() && editor.remove_cover.is_visible()
    });
    assert_eq!(editor.name.text(), "The Beta");
    editor.name.set_text("  ");
    assert!(!editor.apply.is_sensitive(), "a game needs a title");
    editor.name.set_text("Gamma");
    editor.developer.set_text("Someone");
    pump(400);
    shot(ui, "edit");
    editor.apply.emit_clicked();
    wait("the editor to close", || !editor.dialog.is_mapped());
    let saved = file(root, "beta");
    assert_eq!(
        (&saved["name"], &saved["developer"]),
        (&json!("Gamma"), &json!("Someone"))
    );
    assert_eq!(saved["emulator"], "kept", "keys this version does not know");
    assert!(names(ui).contains(&"Gamma".into()));
    // The card shows it without being scrolled away and back
    wait("the card", || {
        labels(ui.shelf.grid.upcast_ref()).contains(&"Gamma".into())
    });

    let editor = ui.editor(&ui.find("beta").unwrap());
    wait("the cover", || editor.remove_cover.is_visible());
    editor.remove_cover.emit_clicked();
    assert!(
        root.join("covers/beta.tiff").exists(),
        "nothing changes before Apply"
    );
    editor.apply.emit_clicked();
    wait("the editor to close", || !editor.dialog.is_mapped());
    assert!(!root.join("covers/beta.tiff").exists());
    assert!(ui.covers.cached("beta").is_none_or(|cover| cover.is_none()));
}

fn add(ui: &Rc<MainWindow>, root: &Path) {
    ui.sidebar.select(&source("steam"));
    let editor = ui.add();
    wait("the editor", || editor.dialog.is_mapped());
    assert!(!editor.apply.is_sensitive());
    editor.name.set_text("New Game");
    editor.executable.set_text("true");

    fs::write(root.join("bad.png"), "garbage").unwrap();
    editor.set_cover(root.join("bad.png"));
    assert!(!editor.apply.is_sensitive(), "wait for the image");
    wait("the error", || editor.apply.is_sensitive());
    assert!(!editor.remove_cover.is_visible());
    let alert = ui
        .window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>();
    let alert = alert.expect("an explanation");
    pump(300);
    shot(ui, "bad-image");
    alert.force_close();

    let wide = root.join("wide.png");
    picture([200, 140, 40], 460, 215)
        .save_to_png(&wide)
        .unwrap();
    editor.set_cover(wide);
    wait("the cover", || editor.remove_cover.is_visible());
    editor.apply.emit_clicked();
    wait("its page", || ui.details.title.is_mapped());
    assert_eq!(ui.details.title.label(), "New Game");
    assert_eq!(file(root, "imported_1")["source"], "imported");
    assert!(root.join("covers/imported_1.tiff").exists());
    // The library was showing Steam: it changes to where the game is
    assert_eq!(ui.sidebar.selected(), source("imported"));
    assert!(names(ui).contains(&"New Game".into()));
    pump(500);
    shot(ui, "added");
    ui.navigation.pop();
    ui.sidebar.select(&Shown::All);

    let temporary = fs::read_dir(root.join("covers")).unwrap().flatten();
    let temporary: Vec<_> = temporary
        .filter(|e| e.path().extension().unwrap() == "tmp")
        .collect();
    assert!(temporary.is_empty(), "{temporary:?}");
}

fn import(ui: &Rc<MainWindow>, root: &Path) {
    let before = names(ui);
    let faugus = root.join("home/data/faugus-launcher");
    let set = |games: &[&str]| {
        let games: Vec<_> = games
            .iter()
            .map(|id| json!({"gameid": id, "title": id}))
            .collect();
        fs::create_dir_all(faugus.join("icons")).unwrap();
        fs::write(faugus.join("games.json"), json!(games).to_string()).unwrap();
    };
    let done = || ui.window.lookup_action("import").unwrap().is_enabled();
    let import = |title: &str| {
        action(ui, "import", None);
        assert!(!done(), "one at a time");
        wait("the import", done);
        let shown = || {
            labels(ui.window.upcast_ref())
                .iter()
                .any(|text| text == title)
        };
        wait(title, shown);
    };
    let has = |name: &str| names(ui).contains(&name.to_owned());

    set(&["Hades", "Celeste"]);
    picture([90, 60, 160], 256, 256)
        .save_to_png(faugus.join("icons/Hades.png"))
        .unwrap();
    import("2 games imported");
    assert!(has("Hades") && has("Celeste"));
    // Its cover is made after it is shown
    wait("the cover", || {
        root.join("covers/faugus_Hades.tiff").exists()
    });
    // Games of launchers that are not here were left alone
    assert_eq!(names(ui).len(), before.len() + 2);
    pump(500);
    shot(ui, "imported");
    import("No new games found");

    action(ui, "launch", Some("faugus_Hades"));
    let played = file(root, "faugus_Hades")["last_played"].clone();
    set(&["Celeste"]);
    import("1 game removed");
    assert!(!has("Hades"));
    action(ui, "undo", None);
    assert!(has("Hades"));
    import("1 game removed");
    set(&["Hades", "Celeste"]);
    import("1 game imported");
    assert_eq!(
        file(root, "faugus_Hades")["last_played"],
        played,
        "it came back as it was"
    );

    // A cover the user deleted does not come back
    let editor = ui.editor(&ui.find("faugus_Hades").unwrap());
    wait("the cover", || editor.remove_cover.is_visible());
    editor.remove_cover.emit_clicked();
    editor.apply.emit_clicked();
    wait("the editor to close", || !editor.dialog.is_mapped());
    // And neither does a game the user removed
    action(ui, "remove", Some("faugus_Celeste"));
    import("No new games found");
    pump(300);
    assert!(!root.join("covers/faugus_Hades.tiff").exists());
    assert!(!has("Celeste"));

    let preferences = ui.preferences();
    preferences
        .dialog
        .set_visible_page(&preferences.import.page);
    wait("the preferences", || preferences.dialog.is_mapped());
    pump(500);
    shot(ui, "import-preferences");
    let removed = &preferences.import.removed;
    removed.emit_by_name::<()>("activated", &[]);
    pump(600);
    shot(ui, "removed-games");
    let buttons = preferences.show_removed(ui.removed_games(), {
        let ui = Rc::downgrade(ui);
        move |game| ui.upgrade().is_some_and(|ui| ui.restore(game))
    });
    assert_eq!(buttons.len(), 1);
    buttons[0].emit_clicked();
    assert!(has("Celeste") && !buttons[0].is_sensitive());

    let page = &preferences.import;
    assert!(
        !page.set_location(Source::Steam, root.to_owned()),
        "not a library of Steam"
    );
    assert!(page.set_location(Source::Faugus, faugus.clone()));
    page.automatic.set_active(true);
    let (_, row) = page
        .sources
        .iter()
        .find(|(source, _)| *source == Source::Heroic)
        .unwrap();
    row.downcast_ref::<adw::ExpanderRow>()
        .unwrap()
        .set_enable_expansion(false);
    let saved = Settings::load(root.join("settings.json")).import;
    assert!(saved.automatic && !saved.is_enabled(Source::Heroic));
    assert_eq!(saved.locations["faugus"], faugus);
    page.automatic.set_active(false);
    preferences.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });

    // The launcher is not there anymore: its games stay, and the user is told
    fs::remove_dir_all(&faugus).unwrap();
    import("No new games found");
    assert!(has("Hades") && has("Celeste"));
    let alert = ui
        .window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>();
    let alert = alert.expect("an explanation");
    pump(400);
    shot(ui, "import-problem");
    alert.force_close();
    wait("the alert to close", || {
        ui.window.visible_dialog().is_none()
    });
}

/// How many columns have a card, after checking that they are together and centered.
fn columns_shown(ui: &Rc<MainWindow>) -> usize {
    let grid = &ui.shelf.grid;
    let room = grid.parent().unwrap();
    let left: BTreeSet<_> = cards(grid.upcast_ref())
        .iter()
        .filter(|card| card.is_mapped())
        .filter_map(|card| card.compute_bounds(&room))
        .map(|bounds| bounds.x() as i32)
        .collect();
    let left: Vec<_> = left.into_iter().collect();
    let is_full = left.len() == grid.max_columns() as usize;
    let together = left.windows(2).all(|pair| pair[1] - pair[0] == 212);
    let margins = left.first().zip(left.last());
    let centered =
        margins.is_some_and(|(first, last)| (first - (room.width() - last - 200)).abs() <= 1);
    if is_full && together && centered {
        left.len()
    } else {
        0
    }
}

fn layout(ui: &Rc<MainWindow>) {
    action(ui, "sidebar", None);
    pump(400);
    for (width, columns) in [(500, 2), (700, 3), (900, 4), (1170, 5)] {
        ui.window.set_default_size(width, 795);
        wait("columns to fit", || columns_shown(ui) == columns);
    }
    // While it slides, the width and the padding change in the same frame
    for _ in 0..6 {
        action(ui, "sidebar", None);
        pump(500);
        let columns = if ui.split.shows_sidebar() { 4 } else { 5 };
        assert_eq!(columns_shown(ui), columns);
    }
    ui.window.set_default_size(420, 795);
    wait("a narrow window", || ui.split.is_collapsed());
    action(ui, "details", Some("played"));
    pump(600);
    assert!(ui.details.title.width() <= 420 && ui.window.width() <= 420);
    shot(ui, "narrow");
    ui.navigation.pop();
    ui.window.set_default_size(1170, 795);
    wait("a wide window", || !ui.split.is_collapsed());
    assert!(!ui.split.shows_sidebar(), "it was closed before");
}

const MOVING: &[u8] = include_bytes!("data/moving.webp");

/// Portal 2 (620), a tool (7), and a store that knows Hades.
fn web(path: &str, key: Option<&str>, address: &str) -> (u16, Vec<u8>) {
    let json = |value: Value| (200, value.to_string().into_bytes());
    let app = |id: &str, kind: &str, developer: &str| {
        json(json!({id: {"success": true, "data": {"type": kind, "developers": [developer]}}}))
    };
    match path {
        "/cdn/moving" => (200, MOVING.into()),
        path if path.starts_with("/sgdb/") && key != Some("good") => (401, vec![]),
        path if path.starts_with("/sgdb/grids/steam/620") => {
            json(json!({"data": [{"url": format!("{address}/cdn/moving")}]}))
        }
        path if path.starts_with("/steam/appdetails?appids=620&") => app("620", "game", "Valve"),
        path if path.starts_with("/steam/appdetails?appids=7&") => app("7", "tool", "Someone"),
        path if path.starts_with("/steam/storesearch/?term=Hades&") => {
            json(json!({"items": [{"id": 1, "type": "app", "name": "Hades"}]}))
        }
        "/protondb/1.json" => json(json!({"tier": "gold", "total": 12})),
        "/protondb/620.json" => json(json!({"tier": "platinum", "total": 1})),
        _ => (404, vec![]),
    }
}

fn online(ui: &Rc<MainWindow>, root: &Path, server: &Server) {
    // The launcher that was gone is back
    let faugus = root.join("home/data/faugus-launcher");
    fs::create_dir_all(&faugus).unwrap();
    let games =
        json!([{"gameid": "Hades", "title": "Hades"}, {"gameid": "Celeste", "title": "Celeste"}]);
    fs::write(faugus.join("games.json"), games.to_string()).unwrap();

    // Steam, with a game and something that is not one
    let steam = root.join("home/.steam/steam");
    let write = |path: &str, text: String| {
        let path = steam.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write(
        "steamapps/libraryfolders.vdf",
        format!("\"path\" \"{}\"", steam.display()),
    );
    for (id, name) in [(620, "Portal 2"), (7, "Some Tool")] {
        let text = format!("\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"StateFlags\" \"4\"");
        write(&format!("steamapps/appmanifest_{id}.acf"), text);
    }
    let preferences = ui.preferences();
    let page = &preferences.online;
    preferences.dialog.set_visible_page(&page.page);
    wait("the preferences", || preferences.dialog.is_mapped());
    assert!(
        ![&page.protondb, &page.steam, &page.sgdb]
            .iter()
            .any(|row| row.is_active())
    );
    assert!(!page.sgdb.is_sensitive() && !page.update.is_sensitive());
    page.protondb.set_active(true);
    page.steam.set_active(true);
    page.key.set_text("bad");
    page.sgdb.set_active(true);
    page.animated.set_active(true);
    assert!(page.update.is_sensitive());
    pump(500);
    shot(ui, "online-preferences");

    let file_mode = fs::metadata(root.join("settings.json"))
        .unwrap()
        .permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&file_mode) & 0o077,
        0,
        "it has the key"
    );

    // The key is wrong: the user is told, and nothing else is asked with it
    page.update.emit_clicked();
    let alert = || {
        ui.window
            .visible_dialog()
            .and_downcast::<adw::AlertDialog>()
    };
    wait("the alert", || alert().is_some());
    pump(400);
    shot(ui, "online-denied");
    alert().unwrap().force_close();
    wait("the alert to close", || alert().is_none());
    page.key.set_text("good");
    preferences.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });
    assert!(
        server
            .asked()
            .iter()
            .filter(|asked| asked.key.is_some())
            .count()
            <= 4
    );

    action(ui, "import", None);
    let cover = root.join("covers/steam_620.webp");
    wait("the cover", || cover.exists());
    wait("the developer", || {
        file(root, "steam_620")["developer"] == "Valve"
    });
    wait("the tool to go", || {
        !names(ui).contains(&"Some Tool".to_owned())
    });
    assert!(names(ui).contains(&"Portal 2".to_owned()));
    let card = |id: &str| {
        let cards = cards(ui.shelf.grid.upcast_ref());
        cards
            .into_iter()
            .find(|card| card.item().is_some_and(|item| item.id() == id))
            .unwrap()
    };
    let rating = |id: &str| {
        let button = card(id).rating();
        button
            .is_visible()
            .then(|| button.label().unwrap().to_string())
    };
    wait("the rating of a Steam game", || {
        rating("steam_620").as_deref() == Some("Platinum")
    });
    wait("the rating found by title", || {
        rating("faugus_Hades").as_deref() == Some("Gold")
    });
    assert_eq!(rating("alpha"), None);
    pump(300);
    shot(ui, "online");

    // Only the card under the pointer moves
    let picture = card("steam_620").cover();
    let still = picture.paintable();
    pump(200);
    assert_eq!(picture.paintable(), still);
    card("steam_620").set_playing(true);
    let mut seen = BTreeSet::new();
    wait("three frames", || {
        seen.insert(picture.paintable().unwrap().as_ptr() as usize);
        seen.len() > 3
    });
    card("steam_620").set_playing(false);
    wait("the first frame", || picture.paintable() == still);

    action(ui, "details", Some("steam_620"));
    let mut seen = BTreeSet::new();
    wait("the cover of the page to move", || {
        seen.insert(ui.details.cover.paintable().unwrap().as_ptr() as usize);
        seen.len() > 4
    });
    assert_eq!(
        ui.details.rating.tooltip_text().unwrap(),
        "ProtonDB: Platinum · 1 report"
    );
    pump(400);
    shot(ui, "online-details");
    ui.navigation.pop();
    pump(500);
    let stopped = ui.details.cover.paintable();
    pump(200);
    assert_eq!(ui.details.cover.paintable(), stopped);

    // The answers are known: nothing is asked again
    server.asked();
    action(ui, "import", None);
    wait("the import", || {
        ui.window.lookup_action("import").unwrap().is_enabled()
    });
    pump(500);
    let asked: Vec<_> = server.asked().into_iter().map(|asked| asked.path).collect();
    assert!(asked.is_empty(), "{asked:?}");

    // Off again: the badges go away
    let preferences = ui.preferences();
    preferences.online.protondb.set_active(false);
    wait("no ratings", || rating("steam_620").is_none());
    preferences.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });
}

fn home(ui: &Rc<MainWindow>, root: &Path) {
    ui.window.set_default_size(1170, 880);
    let games = names(ui);
    let recent = || -> Vec<String> {
        let buttons = ui.rail.buttons();
        buttons
            .iter()
            .map(|button| button.tooltip_text().unwrap().to_string())
            .collect()
    };
    wait("the row of recent games", || {
        ui.rail_revealer.is_child_revealed()
    });
    // Only the ones that were played, in their order
    assert!(!recent().is_empty() && recent().len() < games.len());
    assert_eq!(recent()[..], games[..recent().len()]);

    // Side by side, from the left
    let width: i32 = ui.rail.buttons().iter().map(|button| button.width()).sum();
    assert!(width <= 110 * recent().len() as i32, "{width}");

    // The banner follows what is pointed at, and stays on it
    action(ui, "point-at", Some("alpha"));
    action(ui, "point-at", Some("beta"));
    wait("the banner", || ui.banner.title.label() == "Gamma");
    pump(400);
    shot(ui, "home");
    ui.rail.buttons()[0].grab_focus();
    let first = recent()[0].clone();
    wait("the banner to follow the focus", || {
        ui.banner.title.label() == first
    });

    // Playing from the row moves the game to the front, and the focus goes with it
    let last = ui.rail.buttons().pop().unwrap();
    let name = last.tooltip_text().unwrap().to_string();
    last.grab_focus();
    last.emit_clicked();
    wait("the game to be the first", || recent()[0] == name);
    assert_eq!(focus(ui), Some(last.upcast()));

    // The buttons of the banner act on its game
    action(ui, "point-at", Some("beta"));
    wait("the banner", || ui.banner.title.label() == "Gamma");
    // As a click does
    ui.banner.details.grab_focus();
    ui.banner.details.emit_clicked();
    wait("the page of the game", || {
        ui.details.title.label() == "Gamma" && ui.details.title.is_mapped()
    });
    ui.navigation.pop();
    // Dates are in seconds
    pump(1100);
    ui.banner.play.emit_clicked();
    wait("the game to be played", || {
        file(root, "beta")["last_played"] != json!(0) && recent()[0] == "Gamma"
    });

    // A hidden game leaves both
    action(ui, "hide", Some("beta"));
    wait("another game", || {
        recent()[0] != "Gamma" && ui.banner.title.label() != "Gamma"
    });
    action(ui, "undo", None);

    // A search needs the room, and so does a window that is small
    action(ui, "search", None);
    wait("no banner", || !ui.home.is_child_revealed());
    action(ui, "search", None);
    wait("the banner again", || ui.home.is_child_revealed());
    ui.window.set_default_size(1170, 700);
    // Everything goes away for a frame when a breakpoint applies: wait for both
    wait("the banner without the row in a short window", || {
        ui.banner.widget.is_mapped() && !ui.rail.widget.is_mapped()
    });
    ui.window.set_default_size(400, 880);
    wait("a narrow window", || {
        ui.window.width() == 400 && !ui.rail.widget.is_mapped()
    });
    pump(400);
    shot(ui, "home-narrow");
    ui.window.set_default_size(1170, 880);
    wait("the row again", || ui.rail.widget.is_mapped());
}

fn controller(ui: &Rc<MainWindow>, root: &Path) {
    let press = |button| {
        ui.on_pad(Event::Button(1, button, true));
        ui.on_pad(Event::Button(1, button, false));
        pump(80);
    };
    let legend = || ui.hint_bar.text();
    let is_shown = || ui.hint_bar.widget.reveals_child();
    let card = || {
        focus(ui)
            .and_then(|focus| focus.first_child())
            .and_downcast::<Card>()
    };
    let name = || {
        card()
            .and_then(|card| card.item())
            .map(|item| item.game().name.clone())
    };
    let in_sidebar = || focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.sidebar.list));
    let columns = columns_shown(ui);
    let games = names(ui);
    assert!(ui.window.is_active() && columns > 2 && games.len() > columns + 1);
    if !ui.split.shows_sidebar() {
        action(ui, "sidebar", None);
        pump(500);
    }
    let columns = columns_shown(ui).min(columns);

    // Being connected is not being used
    ui.on_pad(Event::Connected(0, Family::Xbox));
    ui.on_pad(Event::Connected(1, Family::Playstation));
    assert!(!is_shown());

    ui.shelf
        .grid
        .scroll_to(0, gtk::ListScrollFlags::FOCUS, None);
    ui.shelf.grid.grab_focus();
    wait("the first card", || name().as_ref() == Some(&games[0]));
    press(Button::DPadRight);
    assert_eq!(name().as_ref(), Some(&games[1]));
    assert!(is_shown());
    assert_eq!(
        legend(),
        [
            "Cross Play",
            "Square Menu",
            "Triangle Search",
            "L1 R1 Sources",
            "OPTIONS Sidebar"
        ]
    );
    wait("the banner to follow", || {
        ui.banner.title.label() == games[1]
    });
    pump(300);
    shot(ui, "controller-playstation");
    press(Button::DPadDown);
    assert_eq!(name().as_ref(), games.get(columns + 1));
    press(Button::DPadUp);
    press(Button::DPadLeft);
    assert_eq!(name().as_ref(), Some(&games[0]));

    // The stick, with the other controller, whose symbols are shown
    ui.on_pad(Event::Stick(0, Axis::LeftStickX, 1.0));
    assert_eq!(name().as_ref(), Some(&games[1]));
    assert_eq!(legend()[0], "A Play");
    wait("a held direction to repeat", || {
        name().is_some() && name().as_ref() != Some(&games[1])
    });
    ui.on_pad(Event::Stick(0, Axis::LeftStickX, 0.0));
    let stopped = name();
    pump(600);
    assert_eq!(name(), stopped);
    shot(ui, "controller-xbox");

    // Up from the first row: recent games, banner, and back
    ui.shelf
        .grid
        .scroll_to(0, gtk::ListScrollFlags::FOCUS, None);
    ui.shelf.grid.grab_focus();
    press(Button::DPadUp);
    let in_rail = || focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.rail.widget));
    assert!(in_rail());
    assert_eq!(legend()[..2], ["Cross Play", "Triangle Search"]);
    press(Button::DPadUp);
    assert!(focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.banner.widget)));
    assert_eq!(legend()[0], "Cross Select");
    press(Button::DPadDown);
    assert!(in_rail());
    press(Button::DPadDown);
    assert!(name().is_some());

    // The sidebar is to the left of the first column
    ui.shelf
        .grid
        .scroll_to(0, gtk::ListScrollFlags::FOCUS, None);
    ui.shelf.grid.grab_focus();
    press(Button::DPadLeft);
    assert!(in_sidebar());
    assert_eq!(
        legend(),
        ["Cross Select", "L1 R1 Sources", "OPTIONS Sidebar"]
    );
    press(Button::DPadRight);
    assert!(name().is_some() && !in_sidebar());
    press(Button::RightTrigger);
    assert_ne!(ui.sidebar.selected(), Shown::All);
    press(Button::LeftTrigger);
    press(Button::LeftTrigger);
    assert_eq!(ui.sidebar.selected(), Shown::All);
    press(Button::Start);
    assert!(!ui.split.shows_sidebar());
    press(Button::Start);
    assert!(ui.split.shows_sidebar() && in_sidebar());
    press(Button::DPadRight);

    // The menu of a game, and its page
    pump(500);
    ui.shelf
        .grid
        .scroll_to(0, gtk::ListScrollFlags::FOCUS, None);
    ui.shelf.grid.grab_focus();
    press(Button::DPadRight);
    let game = name().unwrap();
    press(Button::West);
    wait("the menu", || legend() == ["Cross Select", "Circle Close"]);
    // Nothing behind the menu reacts
    press(Button::North);
    assert!(!ui.shelf.search_bar.is_search_mode());
    press(Button::East);
    wait("the menu to close", || legend().len() > 2);
    assert_eq!(name().as_ref(), Some(&game));
    press(Button::West);
    wait("the menu", || legend().len() == 2);
    pump(200);
    press(Button::South);
    wait("the page of the game", || {
        ui.details.title.is_mapped() && ui.details.title.label() == game
    });
    pump(500);
    assert_eq!(legend(), ["Cross Select", "Circle Back"]);
    let play = focus(ui);
    press(Button::DPadRight);
    assert_ne!(focus(ui), play);
    press(Button::East);
    wait("the library", || !ui.details.title.is_mapped());
    pump(500);
    assert_eq!(name().as_ref(), Some(&game), "the focus is where it was");

    // Searching
    press(Button::North);
    assert!(ui.shelf.search_bar.is_search_mode());
    assert_eq!(legend(), ["Circle Close Search"]);
    pump(400);
    press(Button::DPadDown);
    assert!(name().is_some(), "from the search to its results");
    assert_eq!(
        legend(),
        ["Cross Play", "Square Menu", "Circle Close Search"]
    );
    press(Button::East);
    assert!(!ui.shelf.search_bar.is_search_mode());
    pump(500);

    // A dialog
    let dialog = ui.preferences();
    wait("the preferences", || {
        dialog.dialog.is_mapped() && legend().len() == 2
    });
    pump(400);
    let before = focus(ui);
    press(Button::DPadDown);
    press(Button::DPadDown);
    assert_ne!(focus(ui), before);
    assert!(focus(ui).unwrap().is_ancestor(&dialog.dialog));
    press(Button::East);
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });
    pump(400);

    // Cross on a card plays it, also when a click shows the details
    fs::remove_file(root.join("ran")).unwrap();
    let position = names(ui).iter().position(|name| name == "Alpha").unwrap() as u32;
    ui.shelf
        .grid
        .scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
    ui.shelf.grid.grab_focus();
    wait("Alpha", || name().as_deref() == Some("Alpha"));
    press(Button::South);
    wait("the game to run", || root.join("ran").exists());

    // Back to the mouse or the keyboard
    ui.leave_controller();
    assert!(!is_shown());
    press(Button::DPadRight);
    assert!(is_shown());
    ui.on_pad(Event::Disconnected(1));
    assert!(is_shown(), "the other one is still there");
    ui.on_pad(Event::Disconnected(0));
    assert!(!is_shown());

    let dialog = ui.preferences();
    wait("the preferences", || dialog.dialog.is_mapped());
    dialog.hint_mode.set_selected(1);
    assert!(is_shown());
    dialog.hint_style.set_selected(2);
    assert_eq!(legend()[0], "Cross Select");
    dialog.show_continue_playing.set_active(false);
    wait("no row of recent games", || {
        !ui.rail_revealer.reveals_child()
    });
    pump(400);
    shot(ui, "controller-preferences");
    dialog.hint_mode.set_selected(0);
    dialog.show_continue_playing.set_active(true);
    let saved = Settings::load(root.join("settings.json"));
    assert!(saved.show_continue_playing && saved.hint_style == HintStyle::Playstation);
    dialog.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });
}

fn collections(ui: &Rc<MainWindow>, root: &Path) {
    ui.window.set_default_size(1170, 880);
    let collection = |name: &str| Shown::Collection(name.into());
    let before = rows(ui);
    action(ui, "favorite", Some("alpha"));
    assert_eq!(file(root, "alpha")["favorite"], true);
    assert_eq!(rows(ui)[1], "Favorites 1");
    ui.sidebar.select(&Shown::Favorites);
    assert_eq!(names(ui), ["Alpha"]);

    // Creating one with a game, and adding another game to it
    let dialog = ui.choose_collections(&ui.find("alpha").unwrap());
    wait("the dialog", || dialog.dialog.is_mapped());
    for name in ["Finish in 2027", "  ", "With Friends", "finish IN 2027"] {
        dialog.new.set_text(name);
        dialog.new.emit_by_name::<()>("apply", &[]);
    }
    assert_eq!(
        dialog.rows.borrow().len(),
        2,
        "no empty names, and no twins"
    );
    pump(400);
    shot(ui, "collections-dialog");
    dialog.dialog.force_close();
    wait("the dialog to close", || {
        ui.window.visible_dialog().is_none()
    });
    let dialog = ui.choose_collections(&ui.find("beta").unwrap());
    dialog.rows.borrow()[0].set_active(true);
    dialog.dialog.force_close();
    wait("the dialog to close", || {
        ui.window.visible_dialog().is_none()
    });
    assert_eq!(
        rows(ui)[1..4],
        ["Favorites 1", "Finish in 2027 2", "With Friends 1"]
    );
    ui.sidebar.select(&collection("Finish in 2027"));
    let shown: BTreeSet<_> = names(ui).into_iter().collect();
    assert_eq!(
        shown,
        BTreeSet::from(["Alpha".to_owned(), "Gamma".to_owned()])
    );

    // The time Lambda counted
    let line = json!({"game_id": "alpha", "start": 1, "seconds": 30_000});
    fs::write(root.join("playtime.jsonl"), format!("{line}\n")).unwrap();
    ui.refresh_playtime();
    wait("the play time", || {
        ui.find("alpha").unwrap().playtime() == 500
    });
    action(ui, "sort", Some("most_played"));
    assert_eq!(names(ui)[0], "Alpha");
    action(ui, "sort", Some("z-a"));
    assert_eq!(names(ui)[0], "Gamma");
    action(ui, "sort", Some("last_played"));
    pump(500);
    shot(ui, "collection");
    action(ui, "details", Some("alpha"));
    assert!(ui.details.dates.label().contains("Play time: 8 h 20 min"));
    pump(600);
    shot(ui, "collection-details");
    ui.navigation.pop();
    pump(500);

    // Renaming and deleting, with undo
    let (dialog, entry) = ui.edit_collection().unwrap();
    wait("the dialog", || entry.is_mapped());
    pump(400);
    shot(ui, "collection-edit");
    entry.set_text(" Someday ");
    dialog.emit_by_name::<()>("response", &[&"rename"]);
    dialog.force_close();
    assert_eq!(ui.sidebar.selected(), collection("Someday"));
    assert_eq!(names(ui).len(), 2);
    assert_eq!(file(root, "beta")["collections"], json!(["Someday"]));
    wait("the dialog to close", || {
        ui.window.visible_dialog().is_none()
    });
    let (dialog, _) = ui.edit_collection().unwrap();
    dialog.emit_by_name::<()>("response", &[&"delete"]);
    dialog.force_close();
    assert_eq!(ui.sidebar.collections(), ["With Friends"]);
    assert_eq!(ui.sidebar.selected(), Shown::All);
    assert!(file(root, "beta").get("collections").is_none());
    action(ui, "undo", None);
    assert_eq!(ui.sidebar.collections(), ["Someday", "With Friends"]);

    // As it was
    for id in ["alpha", "beta"] {
        let dialog = ui.choose_collections(&ui.find(id).unwrap());
        dialog
            .rows
            .borrow()
            .iter()
            .for_each(|row| row.set_active(false));
        dialog.dialog.force_close();
        wait("the dialog to close", || {
            ui.window.visible_dialog().is_none()
        });
    }
    action(ui, "favorite", Some("alpha"));
    assert_eq!(rows(ui), before);
}

fn preferences(app: &adw::Application, ui: Rc<MainWindow>, root: &Path, services: Services) {
    let dialog = ui.preferences();
    wait("the preferences", || dialog.dialog.is_mapped());
    pump(400);
    shot(&ui, "preferences");
    dialog.cover_launches_game.set_active(true);
    assert!(Settings::load(root.join("settings.json")).cover_launches_game);
    fs::remove_file(root.join("ran")).unwrap();
    pump(200);
    click(&ui, "Alpha");
    wait("a click to play", || root.join("ran").exists());

    let before = names(&ui);
    dialog.remove_all.emit_by_name::<()>("activated", &[]);
    wait("an empty library", || {
        ui.shelf.stack.visible_child_name().as_deref() == Some("empty")
            && !dialog.dialog.is_mapped()
    });
    pump(300);
    shot(&ui, "empty");
    action(&ui, "undo", None);
    assert_eq!(names(&ui), before);

    // Another window finds everything as it was left
    let window = ui.window.clone();
    window.close();
    let weak = Rc::downgrade(&ui);
    drop(ui);
    pump(300);
    assert!(weak.upgrade().is_none(), "the closed window leaks");
    let ui = open(app, root, services);
    assert_eq!(names(&ui), before);

    let dialog = ui.preferences();
    dialog.exit_after_launch.set_active(true);
    dialog.dialog.force_close();
    wait("the preferences to close", || {
        ui.window.visible_dialog().is_none()
    });
    action(&ui, "launch", Some("none"));
    wait("the window to close", || !ui.window.is_visible());
}

fn source(name: &str) -> Shown {
    Shown::Source(name.into())
}

fn action(ui: &MainWindow, name: &str, target: Option<&str>) {
    let target = target.map(|target| target.to_variant());
    WidgetExt::activate_action(&ui.window, &format!("win.{name}"), target.as_ref()).unwrap();
}

fn click(ui: &MainWindow, name: &str) {
    let position = names(ui).iter().position(|shown| shown == name).unwrap() as u32;
    ui.shelf.grid.emit_by_name::<()>("activate", &[&position]);
}

fn focus(ui: &MainWindow) -> Option<gtk::Widget> {
    GtkWindowExt::focus(&ui.window)
}

fn file(root: &Path, id: &str) -> Value {
    let text = fs::read(root.join(format!("games/{id}.json"))).unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn rows(ui: &MainWindow) -> Vec<String> {
    let texts = labels(ui.sidebar.list.upcast_ref());
    texts.chunks(2).map(|row| row.join(" ")).collect()
}

fn labels(widget: &gtk::Widget) -> Vec<String> {
    descendants::<gtk::Label>(widget)
        .iter()
        .map(|label| label.label().into())
        .collect()
}

fn cards(widget: &gtk::Widget) -> Vec<Card> {
    descendants(widget)
}

fn descendants<T: IsA<gtk::Widget>>(widget: &gtk::Widget) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        match widget.clone().downcast::<T>() {
            Ok(widget) => found.push(widget),
            Err(other) => found.extend(descendants(&other)),
        }
        child = widget.next_sibling();
    }
    found
}

fn picture(color: [u8; 3], width: i32, height: i32) -> gdk::Texture {
    let pixels = color
        .iter()
        .copied()
        .cycle()
        .take((width * height * 3) as usize)
        .collect::<Vec<_>>();
    let bytes = gtk::glib::Bytes::from_owned(pixels);
    let format = gdk::MemoryFormat::R8g8b8;
    gdk::MemoryTexture::new(width, height, format, &bytes, width as usize * 3).upcast()
}

fn write_library(root: &Path) {
    fs::create_dir_all(root.join("games")).unwrap();
    fs::create_dir_all(root.join("covers")).unwrap();
    let run = format!("touch '{}'", root.join("ran").display());
    for (id, name, source, extra) in [
        (
            "alpha",
            "Alpha",
            "imported",
            json!({"developer": "Studio", "executable": run}),
        ),
        (
            "beta",
            "The Beta",
            "heroic_gog",
            json!({"emulator": "kept"}),
        ),
        ("corrupt", "Corrupt", "heroic_epic", json!({})),
        ("none", "No Cover", "imported", json!({})),
        (
            "played",
            "Played",
            "steam",
            json!({"last_played": 1_000_000, "developer": "Another Team"}),
        ),
        ("hidden", "Hidden", "imported", json!({"hidden": true})),
    ] {
        let mut game = json!({"game_id": id, "source": source, "name": name, "executable": "true", "added": 1_790_000_000});
        game.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        fs::write(root.join(format!("games/{id}.json")), game.to_string()).unwrap();
    }
    for (id, color) in [
        ("alpha", [190, 60, 60]),
        ("beta", [60, 130, 190]),
        ("played", [70, 160, 90]),
    ] {
        let path = root.join(format!("covers/{id}.tiff"));
        picture(color, 200, 300).save_to_tiff(path).unwrap();
    }
    fs::write(root.join("covers/corrupt.tiff"), "garbage").unwrap();
}

fn names(ui: &MainWindow) -> Vec<String> {
    let items = ui.shelf.shown.iter::<gtk::glib::Object>();
    items
        .map(|item| {
            item.unwrap()
                .downcast::<GameItem>()
                .unwrap()
                .game()
                .name
                .clone()
        })
        .collect()
}

fn shot(ui: &MainWindow, name: &str) {
    let Some(folder) = std::env::var_os("LAMBDA_SHOTS") else {
        return;
    };
    let (width, height) = (ui.window.width(), ui.window.height());
    let paintable = gtk::WidgetPaintable::new(Some(&ui.window));
    for _ in 0..50 {
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, width.into(), height.into());
        if let Some(node) = snapshot.to_node() {
            let area = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
            let texture = ui
                .window
                .renderer()
                .unwrap()
                .render_texture(node, Some(&area));
            texture
                .save_to_png(Path::new(&folder).join(format!("{name}.png")))
                .unwrap();
            return;
        }
        pump(50);
    }
    panic!("nothing to render for {name}");
}
