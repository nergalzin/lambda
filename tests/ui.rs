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
use gtk::{gdk, graphene};
use lambda::import::{Places, Source};
use lambda::library::Library;
use lambda::online::Services;
use lambda::settings::Settings;
use lambda::ui::card::Card;
use lambda::ui::item::GameItem;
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
    ui.sidebar.select(Some("heroic"));
    assert_eq!(names(ui), ["The Beta", "Corrupt"]);

    // Hiding the games of a source one by one: its row goes away, and with it the filter
    action(ui, "hide", Some("beta"));
    assert_eq!(names(ui), ["Corrupt"]);
    assert_eq!(ui.sidebar.selected().as_deref(), Some("heroic"));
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
    ui.sidebar.select(Some("steam"));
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
    assert_eq!(ui.sidebar.selected().as_deref(), Some("imported"));
    assert!(names(ui).contains(&"New Game".into()));
    pump(500);
    shot(ui, "added");
    ui.navigation.pop();
    ui.sidebar.select(None);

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

/// The columns with a card, which can be fewer than the grid is allowed to have.
fn columns_shown(ui: &Rc<MainWindow>) -> usize {
    let grid = &ui.shelf.grid;
    cards(grid.upcast_ref())
        .iter()
        .filter(|card| card.is_mapped())
        .filter_map(|card| card.compute_bounds(grid))
        .map(|bounds| bounds.x() as i32)
        .collect::<BTreeSet<_>>()
        .len()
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
