//! The real window on a virtual display (see scripts/test.sh).
//! `LAMBDA_SHOTS=folder` also saves pictures of the window, rendered by the app
//! itself: the screen of the user is never captured.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;

use adw::prelude::*;
use common::server::Server;
use common::{proton_archive, proton_release, pump, wait};
use gilrs::{Axis, Button};
use gtk::{gdk, graphene};
use lambda::gamepad::{Event, Family};
use lambda::import::{Places, Source};
use lambda::library::Library;
use lambda::online::Services;
use lambda::online::steamgriddb::Kind;
use lambda::settings::{HintStyle, Layout, MainMenu, PreferencesPlace, Settings};
use lambda::ui::game_menu;
use lambda::ui::item::GameItem;
use lambda::ui::preferences::Preferences;
use lambda::ui::tabs::Shown;
use lambda::ui::tile::Tile;
use lambda::ui::window::MainWindow;
use lambda::update::Install;
use serde_json::{Value, json};

fn main() {
    if std::env::var_os("LAMBDA_VIRTUAL_DISPLAY").is_none() {
        println!("skipped: run scripts/test.sh, which starts a virtual display");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write_library(dir.path());

    lambda::fonts::load(&dir.path().join("cache"));
    let app = adw::Application::builder()
        .application_id("io.github.nergalzin.Lambda.Test")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    let server = Server::new(web);
    let services = server.services(&dir.path().join("cache"));
    let ui = open(&app, dir.path(), services.clone());

    library(&ui, dir.path());
    tabs(&ui);
    hero(&ui, dir.path());
    hide_and_remove(&ui, dir.path());
    edit(&ui, dir.path());
    add(&ui, dir.path());
    import(&ui, dir.path());
    layouts(&ui);
    own_background(&ui, dir.path());
    assert!(
        server.asked().is_empty(),
        "nothing is sent until the user wants it"
    );
    updates(&ui, dir.path(), &server);
    online(&ui, dir.path(), &server);
    background(&ui, dir.path(), &server);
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
        places(root),
        services,
    );
    ui.present();
    wait("tiles", || !ui.games.tiles().is_empty());
    pump(300);
    ui
}

fn places(root: &Path) -> Places {
    Places {
        home: root.join("home"),
        data: root.join("home/data"),
        config: root.join("home/config"),
        system_data: vec![],
        system_flatpak: root.join("home/flatpak"),
        programs: vec![],
    }
}

fn library(ui: &Rc<MainWindow>, root: &Path) {
    // Last played first, then by name; hidden games are not shown
    assert_eq!(
        names(ui),
        ["Played", "Alpha", "The Beta", "Corrupt", "No Cover"]
    );
    assert_eq!(ui.stage.layout(), Layout::Stage);
    assert_eq!(ui.hero.title.label(), "Played");
    // A corrupt and a missing cover are both looked up and harmless
    wait("covers", || ui.covers.stats().0 == 5);
    wait("the image", || ui.stage.art().is_some());
    pump(400);
    shot(ui, "library");

    action(ui, "search", None);
    ui.top.search.set_text("STUDIO");
    wait("search by developer", || names(ui) == ["Alpha"]);
    wait("the game that was found", || {
        ui.hero.title.label() == "Alpha"
    });
    wait("the search", || {
        ui.top.search.is_mapped() && ui.top.search.height() > 20
    });
    pump(300);
    shot(ui, "search");
    // Enter in the search goes to the first result
    ui.top.search.emit_activate();
    wait("focus on a result", || in_games(ui));
    ui.top.search.set_text("nothing like this");
    wait("no results", || {
        ui.stage.is_empty() && ui.empty.title() == "No Games Found"
    });
    pump(200);
    shot(ui, "no-results");
    action(ui, "search", None);
    wait("search cleared", || {
        names(ui).len() == 5 && !ui.stage.is_empty()
    });
    assert!(!ui.top.is_searching() && in_games(ui));

    action(ui, "sort", Some("z-a"));
    assert_eq!(
        names(ui),
        ["Played", "No Cover", "Corrupt", "The Beta", "Alpha"]
    );
    assert_eq!(Settings::load(root.join("settings.json")).sort, "z-a");
    action(ui, "sort", Some("last_played"));
}

fn tabs(ui: &Rc<MainWindow>) {
    let tabs = &ui.top.tabs;
    // All, added by hand, then the sources from the biggest
    assert_eq!(rows(ui), ["All Games 5", "Added 2", "Heroic 2", "Steam 1"]);
    tabs.select(&source("heroic"));
    assert_eq!(names(ui), ["The Beta", "Corrupt"]);
    assert_eq!(ui.hero.title.label(), "The Beta");

    // Hiding the games of a source one by one: its tab goes away, and with it the filter
    action(ui, "hide", Some("beta"));
    assert_eq!(names(ui), ["Corrupt"]);
    assert_eq!(tabs.selected(), source("heroic"));
    action(ui, "hide", Some("corrupt"));
    assert_eq!(rows(ui), ["All Games 3", "Added 2", "Steam 1"]);
    assert_eq!(names(ui).len(), 3);
    action(ui, "undo", None);
    action(ui, "undo", None);
    assert_eq!(rows(ui), ["All Games 5", "Added 2", "Heroic 2", "Steam 1"]);
}

fn hero(ui: &Rc<MainWindow>, root: &Path) {
    let hero = &ui.hero;
    choose(ui, "played");
    assert_eq!(hero.title.label(), "Played");
    let facts = hero.facts.label().replace('\u{a0}', " ");
    assert!(
        facts.contains("Another Team") && facts.contains("Last played <b>1970</b>"),
        "{facts}"
    );
    assert!(hero.client.is_visible());

    // Its image follows, and the color of the page with it
    let green = ui.stage.art().unwrap().tint;
    choose(ui, "alpha");
    wait("the image of the game", || {
        ui.stage.art().is_some_and(|art| art.tint != green)
    });
    let red = ui.stage.art().unwrap().tint;
    assert!(red.red() > red.green() && green.green() > green.red());
    assert!(!hero.client.is_visible());
    // A corrupt cover is no cover
    choose(ui, "corrupt");
    wait("no image", || ui.stage.art().is_none());
    pump(400);
    shot(ui, "no-cover");

    // Going over many games only gets the image of the last one
    choose(ui, "played");
    choose(ui, "corrupt");
    choose(ui, "alpha");
    wait("the last image", || {
        ui.stage.art().is_some_and(|art| art.tint == red)
    });

    // The image Steam has is better than the cover
    let hero_of_steam =
        root.join("home/.steam/steam/appcache/librarycache/10/abc/library_hero.jpg");
    fs::create_dir_all(hero_of_steam.parent().unwrap()).unwrap();
    picture([20, 60, 200], 960, 310)
        .save_to_png(&hero_of_steam)
        .unwrap();
    let game = lambda::game::Game::new("steam_10".into(), "steam", "X", String::new(), 0);
    let places = places(root);
    let find = |shape| lambda::art::find(root, &places, &Default::default(), &game, shape);
    assert_eq!(
        find(lambda::art::Shape::Wide),
        None,
        "not a library of Steam"
    );
    let apps = root.join("home/.steam/steam/steamapps");
    fs::create_dir_all(&apps).unwrap();
    fs::write(apps.join("libraryfolders.vdf"), "").unwrap();
    assert_eq!(find(lambda::art::Shape::Wide), Some(hero_of_steam));
    fs::remove_dir_all(root.join("home/.steam")).unwrap();

    // Play runs the game, saves the date and sorts again, and the game is still the one chosen
    choose(ui, "alpha");
    hero.play.emit_clicked();
    wait("the game to run", || root.join("ran").exists());
    assert!(hero.facts.label().contains("Today"));
    assert!(file(root, "alpha")["last_played"].as_i64() > Some(0));
    assert_eq!(names(ui)[0], "Alpha");
    assert_eq!(current(ui), "Alpha");

    // Enter and two clicks do the same
    fs::remove_file(root.join("ran")).unwrap();
    activate(ui, "Alpha");
    wait("the game to run", || root.join("ran").exists());
}

fn hide_and_remove(ui: &Rc<MainWindow>, root: &Path) {
    choose(ui, "none");
    // Its menu does not repeat the buttons of the page, unless there is no room for them
    let menu = || -> Vec<String> {
        let tile = ui.games.current_tile().unwrap();
        tile.open_menu(None);
        let menu = descendants::<gtk::Popover>(tile.upcast_ref()).remove(0);
        let labels = game_menu::texts(&menu);
        pump(400);
        menu.popdown();
        pump(300);
        labels
    };
    let all = [
        "Play",
        "Search on the Web",
        "Edit",
        "Cover…",
        "Background…",
        "Hide",
        "Remove",
    ];
    assert_eq!(menu(), all);
    ui.hero.set_few_buttons(true);
    assert_eq!(menu()[1..3], ["Add to Favorites", "Collections…"]);
    ui.hero.set_few_buttons(false);
    let tile = ui.games.current_tile().unwrap();
    tile.open_menu(None);
    let menu = descendants::<gtk::Popover>(tile.upcast_ref()).remove(0);
    let buttons = descendants::<gtk::Button>(menu.upcast_ref());
    let hide = buttons
        .iter()
        .find(|row| labels(row.upcast_ref()) == ["Hide"])
        .unwrap();
    hide.emit_clicked();
    assert!(!menu.is_visible());
    pump(300);
    assert!(in_games(ui), "the focus is back in the games");
    assert!(!names(ui).contains(&"No Cover".into()));
    assert_eq!(file(root, "none")["hidden"], true);
    // The game that took its place is shown
    wait("the next game", || ui.hero.title.label() == current(ui));

    action(ui, "show-hidden", None);
    assert_eq!(names(ui).len(), 2);
    assert_eq!(rows(ui).last().unwrap(), "Hidden Games 2");
    pump(400);
    shot(ui, "hidden");
    action(ui, "show-hidden", None);
    wait("the tab of the hidden games to go", || {
        !rows(ui).iter().any(|row| row.starts_with("Hidden"))
    });
    assert_eq!(ui.top.tabs.selected(), Shown::All);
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
    // The tile shows it without being scrolled away and back
    wait("the tile", || {
        let tile = tile(ui, "beta");
        tile.is_some_and(|tile| tile.tooltip_text().as_deref() == Some("Gamma"))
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
    ui.top.tabs.select(&source("steam"));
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
    wait("the game", || ui.hero.title.label() == "New Game");
    assert_eq!(file(root, "imported_1")["source"], "imported");
    assert!(root.join("covers/imported_1.tiff").exists());
    // The library was showing Steam: it changes to where the game is
    assert_eq!(ui.top.tabs.selected(), Shown::All);
    assert_eq!(current(ui), "New Game");
    pump(500);
    shot(ui, "added");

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
    preferences.show(&preferences.import.page);
    wait("the preferences", || preferences.widget.is_mapped());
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
    close_preferences(ui, &preferences);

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

/// How many covers are side by side, after checking that they are together and centered.
fn columns_shown(ui: &Rc<MainWindow>) -> usize {
    let bounds: Vec<_> = ui
        .games
        .tiles()
        .iter()
        .filter(|tile| tile.is_mapped())
        .filter_map(|tile| tile.place_in(&ui.games.view))
        .collect();
    let left: BTreeSet<_> = bounds
        .iter()
        .map(|bounds| bounds.x().round() as i32)
        .collect();
    let left: Vec<_> = left.into_iter().collect();
    let Some(width) = bounds.first().map(|bounds| bounds.width().round() as i32) else {
        return 0;
    };
    let columns = ui.games.grid.max_columns() as usize;
    // A library smaller than a row does not reach the other side
    let is_full = left.len() == columns.min(names(ui).len());
    let together = left
        .windows(2)
        .all(|pair| (pair[1] - pair[0] - width - 14).abs() <= 1);
    let (first, last) = (left[0], left[left.len() - 1]);
    // Dividing the width leaves up to a pixel for each column
    let centered = left.len() < columns
        || (first - (ui.games.view.width() - last - width)).abs() <= columns as i32;
    let has_shape = bounds
        .iter()
        .all(|bounds| (bounds.height() - bounds.width() * 1.5).abs() <= 2.0);
    if is_full && together && centered && has_shape {
        left.len()
    } else {
        0
    }
}

/// The parts of the page are inside of it, and not one over another.
fn check_places(ui: &Rc<MainWindow>) {
    let place = |widget: &gtk::Widget| widget.compute_bounds(&ui.stage).unwrap();
    let (top, hero) = (
        place(ui.top.widget.upcast_ref()),
        place(ui.hero.widget.upcast_ref()),
    );
    let games = place(ui.games.view.upcast_ref());
    let what = format!(
        "{:?} {}x{}: {top:?} {hero:?} {games:?}",
        ui.stage.layout(),
        ui.stage.width(),
        ui.stage.height()
    );
    let page = graphene::Rect::new(0.0, 0.0, ui.stage.width() as f32, ui.stage.height() as f32);
    let mut seen = games;
    if ui.stage.layout() != Layout::Stage {
        // The grid goes on below the window until it is scrolled
        seen = seen.intersection(&page).unwrap();
    }
    for part in [&top, &hero, &seen] {
        assert!(page.contains_rect(&part.inset_r(1.0, 1.0)), "{what}");
    }
    for (a, b) in [(&top, &hero), (&hero, &games), (&top, &games)] {
        let over = a.inset_r(1.0, 1.0).intersection(&b.inset_r(1.0, 1.0));
        assert!(over.is_none_or(|over| over.area() < 1.0), "{what}");
    }
}

fn layouts(ui: &Rc<MainWindow>) {
    // The last one, at the edge
    choose(ui, "none");
    let sizes = [
        (1380, 880),
        (1170, 795),
        (900, 600),
        (640, 800),
        (380, 700),
        (1000, 400),
    ];
    for (layout, id, name) in Layout::ALL {
        action(ui, "layout", Some(id));
        assert_eq!(ui.stage.layout(), layout);
        for (width, height) in sizes {
            ui.window.set_default_size(width, height);
            wait("the size", || {
                (ui.window.width(), ui.window.height()) == (width, height)
            });
            pump(350);
            check_places(ui);
            let place = tile(ui, "none").unwrap().place_in(&ui.stage).unwrap();
            let right = place.x() + place.width();
            if layout == Layout::Stage {
                assert!(
                    place.x() >= 20.0 && right <= width as f32 - 20.0,
                    "{width}: {place:?}"
                );
            } else {
                assert!(right <= width as f32);
                assert!(
                    ui.hero.title.width() > 60,
                    "{id} {width}: {}",
                    ui.hero.title.width()
                );
            }
            if layout != Layout::Stage {
                assert!(columns_shown(ui) >= 2, "{name} {width}");
            }
            shot(ui, &format!("{id}-{width}"));
        }
    }
    ui.window.set_default_size(1170, 795);
    pump(400);
    let columns = columns_shown(ui);
    assert!(columns >= 6);

    // The game on top gets small when the grid is scrolled, and big again at the start
    ui.window.set_default_size(900, 500);
    ui.games.select(0);
    let from_top = || ui.games.view.compute_bounds(&ui.stage).unwrap().y();
    pump(700);
    assert!(!ui.stage.is_folded());
    let before = from_top();
    let scroll = ui.games.scroll();
    for _ in 0..3 {
        scroll.set_value(60.0);
        wait("room for the grid", || {
            ui.stage.is_folded() && from_top() < before - 60.0
        });
        pump(500);
        assert!(
            ui.stage.is_folded() && (scroll.value() - 60.0).abs() < 3.0,
            "{} {} {} {}",
            ui.stage.is_folded(),
            scroll.value(),
            scroll.upper(),
            ui.games.view.height()
        );
        check_places(ui);
        scroll.set_value(0.0);
        wait("the game again", || {
            !ui.stage.is_folded() && from_top() == before
        });
    }
    // A game in the part that is not seen is brought to the window
    let last = names(ui).len() as u32 - 1;
    ui.games.select(last);
    wait("the last game", || {
        let tile = ui.games.current_tile();
        tile.and_then(|tile| tile.place_in(&ui.stage))
            .is_some_and(|place| place.y() + place.height() <= ui.stage.height() as f32)
    });
    pump(400);
    shot(ui, "scroll-folded");

    // The game that is chosen stays the same from one layout to another
    ui.window.set_default_size(1170, 795);
    choose(ui, "none");
    action(ui, "layout", Some("split"));
    assert_eq!(current(ui), "No Cover");
    action(ui, "layout", Some("stage"));
    assert_eq!(current(ui), "No Cover");
    wait("its tile", || {
        tile(ui, "none").is_some_and(|tile| tile.is_mapped())
    });
    pump(400);
    let width = |id: &str| tile(ui, id).unwrap().width();
    assert_eq!((width("none"), width("corrupt")), (140, 112));
}

fn updates(ui: &Rc<MainWindow>, root: &Path, server: &Server) {
    let says = |title: &str| {
        wait(title, || {
            labels(ui.window.upcast_ref())
                .iter()
                .any(|text| text == title)
        });
    };
    let alert = |title: &str| -> adw::AlertDialog {
        let find = || {
            let dialog = ui
                .window
                .visible_dialog()
                .and_downcast::<adw::AlertDialog>();
            dialog.filter(|dialog| dialog.heading().as_deref() == Some(title))
        };
        wait(title, || find().is_some());
        pump(350);
        find().unwrap()
    };
    let closed = || {
        wait("the dialog to close", || {
            ui.window.visible_dialog().is_none()
        });
    };
    let answer = |dialog: &adw::AlertDialog, response: &str| {
        dialog.emit_by_name::<()>("response", &[&response]);
        dialog.force_close();
    };

    set_release(None);
    action(ui, "check-updates", None);
    says("No version was published yet");
    assert_eq!(server.asked().len(), 1);
    set_release(Some((lambda::update::VERSION, true)));
    action(ui, "check-updates", None);
    says(&format!(
        "Lambda {} is the newest version",
        lambda::update::VERSION
    ));

    // A copy that can't update itself has the page instead
    set_release(Some(("99.1.0", true)));
    ui.install.replace(Install::Other);
    action(ui, "check-updates", None);
    let dialog = alert("Lambda 99.1.0 Is Available");
    assert_eq!(dialog.response_label("go"), "Open the Page");
    answer(&dialog, "later");
    closed();

    let app = root.join("Lambda.AppImage");
    fs::write(&app, "old").unwrap();
    ui.install.replace(Install::AppImage(app.clone()));
    let only_app = || {
        let mut files = fs::read_dir(root).unwrap().flatten();
        !files.any(|file| file.file_name().to_string_lossy().starts_with(".lambda-"))
    };

    // A file that is not the published one is not installed
    set_release(Some(("99.1.0", false)));
    action(ui, "check-updates", None);
    let dialog = alert("Lambda 99.1.0 Is Available");
    assert_eq!(dialog.response_label("go"), "Update");
    assert!(dialog.body().contains("Many new things"));
    shot(ui, "update");
    answer(&dialog, "go");
    let dialog = alert("Lambda Was Not Updated");
    shot(ui, "update-failed");
    assert_eq!(fs::read(&app).unwrap(), b"old");
    assert!(only_app());
    dialog.force_close();
    closed();

    set_release(Some(("99.1.0", true)));
    action(ui, "check-updates", None);
    answer(&alert("Lambda 99.1.0 Is Available"), "go");
    let dialog = alert("Lambda Was Updated");
    shot(ui, "updated");
    assert_eq!(fs::read(&app).unwrap(), NEW_APP);
    let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&app).unwrap().permissions());
    assert_eq!(mode & 0o500, 0o500, "it can be run");
    assert!(only_app());
    answer(&dialog, "later");
    closed();

    // Built from the code: the script of the code does it
    let (code, prefix) = (root.join("code"), root.join("prefix"));
    fs::create_dir_all(code.join("scripts")).unwrap();
    let script = code.join("scripts/update.sh");
    fs::write(&script, "echo \"$@\" > told\n").unwrap();
    ui.install.replace(Install::Source {
        prefix: prefix.clone(),
        code: code.clone(),
    });
    action(ui, "check-updates", None);
    answer(&alert("Lambda 99.1.0 Is Available"), "go");
    answer(&alert("Lambda Was Updated"), "later");
    closed();
    let told = fs::read_to_string(code.join("told")).unwrap();
    assert_eq!(told.trim(), format!("--prefix {}", prefix.display()));
    fs::write(&script, "echo 'no network' >&2; exit 1\n").unwrap();
    action(ui, "check-updates", None);
    answer(&alert("Lambda 99.1.0 Is Available"), "go");
    let dialog = alert("Lambda Was Not Updated");
    assert!(dialog.body().starts_with("no network"));
    dialog.force_close();
    closed();
    server.asked();
}

const NEW_APP: &[u8] = b"the new version";
/// The version that is published, and whether its file is right.
static RELEASE: Mutex<Option<(String, bool)>> = Mutex::new(None);

fn set_release(release: Option<(&str, bool)>) {
    *RELEASE.lock().unwrap() = release.map(|(version, right)| (version.to_owned(), right));
}

fn release(address: &str) -> (u16, Vec<u8>) {
    let Some((version, right)) = RELEASE.lock().unwrap().clone() else {
        return (404, vec![]);
    };
    let content: &[u8] = if right { NEW_APP } else { b"another thing" };
    let sum = gtk::glib::compute_checksum_for_data(gtk::glib::ChecksumType::Sha256, content);
    let name = format!("Lambda-{version}-{}.AppImage", std::env::consts::ARCH);
    let answer = json!({
        "tag_name": format!("v{version}"),
        "html_url": "https://example.com",
        "body": "Many new things",
        "assets": [{
            "name": name,
            "browser_download_url": format!("{address}/files/{name}"),
            "size": NEW_APP.len(),
            "digest": format!("sha256:{}", sum.unwrap()),
        }],
    });
    (200, answer.to_string().into_bytes())
}

const MOVING: &[u8] = include_bytes!("data/moving.webp");
const STILL: &[u8] = include_bytes!("data/still.webp");
const HERO: &[u8] = include_bytes!("data/moving.png");

/// Portal 2 (620), a tool (7), and a store that knows Hades.
fn web(path: &str, key: Option<&str>, address: &str) -> (u16, Vec<u8>) {
    let json = |value: Value| (200, value.to_string().into_bytes());
    let app = |id: &str, kind: &str, developer: &str| {
        json(json!({id: {"success": true, "data": {"type": kind, "developers": [developer]}}}))
    };
    match path {
        "/cdn/moving" => (200, MOVING.into()),
        "/cdn/hero" => (200, HERO.into()),
        "/cdn/still" => (200, STILL.into()),
        "/cdn/garbage" => (200, b"garbage".into()),
        "/releases/latest" => release(address),
        "/ge" => {
            let arch = std::env::consts::ARCH;
            let titles = ["Released", "Released - bugged, do not use.", "Released"];
            let versions = ["GE-Proton11-30", "GE-Proton11-29", "GE-Proton11-28"];
            let all = versions.iter().zip(titles).map(|(tag, title)| {
                proton_release(address, tag, title, &proton_file(&format!("{tag}-{arch}")))
            });
            json(all.collect())
        }
        path if path.starts_with("/ge-files/") => {
            let name = path.rsplit('/').next().unwrap().trim_end_matches(".tar.gz");
            (200, proton_file(name))
        }
        path if path.starts_with("/files/") => (200, NEW_APP.into()),
        path if path.starts_with("/sgdb/") && key != Some("good") => (401, vec![]),
        path if path.starts_with("/sgdb/grids/steam/620") => {
            json(json!({"data": [{"url": format!("{address}/cdn/moving")}]}))
        }
        path if path.starts_with("/sgdb/heroes/steam/620") => {
            let picture = |name: &str| {
                json!({"url": format!("{address}/cdn/{name}"),
                    "thumb": format!("{address}/cdn/still"), "width": 1920, "height": 620})
            };
            let data = if path.ends_with("page=1") {
                vec![picture("still")]
            } else {
                vec![picture("hero"), picture("garbage"), picture("still")]
            };
            json(json!({"total": 4, "limit": 3, "data": data}))
        }
        path if path.starts_with("/sgdb/search/autocomplete/Other") => {
            json(json!({"data": [{"id": 5, "name": "Other"}]}))
        }
        path if path.starts_with("/sgdb/grids/game/5") => {
            let url = format!("{address}/cdn/still");
            json(json!({"data": [{"url": url, "thumb": url}]}))
        }
        path if path.starts_with("/steam/appdetails?appids=620&") => app("620", "game", "Valve"),
        path if path.starts_with("/steam/appdetails?appids=7&") => app("7", "tool", "Someone"),
        path if path.starts_with("/steam/storesearch/?term=Hades&") => {
            json(json!({"items": [{"id": 1, "type": "app", "name": "Hades"}]}))
        }
        "/protondb/1.json" => json(json!({"tier": "gold", "total": 12})),
        "/protondb/620.json" => json(json!({"tier": "platinum", "total": 1})),
        "/reports/620.json" => {
            let mut reports = vec![
                json!({"time": 1_790_000_000, "works": true, "variant": "ge", "proton": "GE-Proton11-1",
                    "launch_options": "PROTON_USE_WINED3D=1 %command%", "device": "steam_deck",
                    "summary": "Runs very well", "notes": "The menus are slow the first time.",
                    "faults": {"audio": "It crackles in the first level", "input": ""},
                    "os": "SteamOS", "cpu": "AMD Custom APU 0405", "ram": "15 GB",
                    "gpu": "AMD Custom GPU 0405 (vangogh, LLVM 19)", "tweaks": ["configChange"]}),
                json!({"time": 1_780_000_000, "works": false, "variant": "official", "proton": "9.0-4",
                    "launch_options": "eval $(something) %command%", "os": "Arch Linux",
                    "notes": "It closes after the logo.", "faults": {"stability": ""}}),
            ];
            reports.extend((0..30).map(|n| json!({"time": 1_700_000_000 - n, "works": true})));
            json(json!({
                "app_id": "620", "title": "Portal 2", "total": 32, "works": 31, "reports": reports,
                "launch_options": [
                    {"text": "PROTON_USE_WINED3D=1 %command%", "problems": [], "reports": 9, "works": 8},
                    {"text": "gamemoderun mangohud %command%", "problems": [], "reports": 1, "works": 1},
                    {"text": "eval $(something) %command%", "problems": ["shell", "unknown_program"],
                        "reports": 1, "works": 1}
                ]
            }))
        }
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
    preferences.show(&page.page);
    wait("the preferences", || preferences.widget.is_mapped());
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
    close_preferences(ui, &preferences);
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
    let rating = |id: &str| {
        choose(ui, id);
        let button = &ui.hero.rating;
        button
            .is_visible()
            .then(|| button.tooltip_text().unwrap().to_string())
    };
    wait("the rating of a Steam game", || {
        rating("steam_620").as_deref() == Some("ProtonDB: Platinum · 1 report")
    });
    wait("the rating found by title", || {
        rating("faugus_Hades").is_some_and(|text| text.contains("Gold"))
    });
    reports(ui, &steam, server);
    assert_eq!(rating("alpha"), None);
    assert!(root.join("art/steam_620").exists(), "its wide image");

    // Only the cover of the game that is chosen moves
    choose(ui, "alpha");
    pump(300);
    let picture = tile(ui, "steam_620").unwrap().cover();
    let still = picture.paintable();
    pump(200);
    assert_eq!(picture.paintable(), still);
    choose(ui, "steam_620");
    let mut seen = BTreeSet::new();
    wait("three frames", || {
        seen.insert(picture.paintable().unwrap().as_ptr() as usize);
        seen.len() > 3
    });
    pump(300);
    shot(ui, "online");
    choose(ui, "alpha");
    wait("the first frame", || picture.paintable() == still);

    // The answers are known: nothing is asked again
    server.asked();
    action(ui, "import", None);
    wait("the import", || {
        ui.window.lookup_action("import").unwrap().is_enabled()
    });
    pump(500);
    let asked: Vec<_> = server.asked().into_iter().map(|asked| asked.path).collect();
    assert!(asked.is_empty(), "{asked:?}");

    // Off again: the ratings go away
    let preferences = ui.preferences();
    preferences.online.protondb.set_active(false);
    wait("no ratings", || rating("steam_620").is_none());
    close_preferences(ui, &preferences);
}

fn reports(ui: &Rc<MainWindow>, steam: &Path, server: &Server) {
    let widget = || ui.protondb_page.widget.clone().upcast::<gtk::Widget>();
    let is_open = || ui.pages.visible_child_name().as_deref() == Some("protondb");
    let labels = || {
        let mut labels = Vec::new();
        for_each_widget(&widget(), &mut |widget| {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                labels.push(label.text().to_string());
            }
        });
        labels
    };
    let count = |text: &str| labels().iter().filter(|label| *label == text).count();
    choose(ui, "steam_620");
    action(ui, "protondb", Some("steam_620"));
    wait("the reports", || is_open() && count("Works") > 0);
    pump(400);
    shot(ui, "reports");
    assert_eq!(count("Portal 2"), 1, "not in the bar too");
    assert_eq!(count("PLATINUM"), 1);
    assert_eq!(
        ui.protondb_page.site.uri(),
        "https://www.protondb.com/app/620"
    );
    assert_eq!(
        count("Works") + count("Does Not Work"),
        25,
        "not all at once"
    );
    assert_eq!(count("Apply…"), 3, "not the one with a problem");
    assert_eq!(
        count("It runs commands in your computer: read it before you use it"),
        1
    );
    ui.protondb_page.more.emit_clicked();
    assert_eq!(count("Works") + count("Does Not Work"), 32);
    assert!(!ui.protondb_page.more.is_visible());

    // What they do, for one line and for all
    let explained = ui.explain("DXVK_FRAME_RATE=60 PROTON_FSR4_UPGRADE=1 gamescope -W 1920 -H 1080 -f -- mangohud %command% -strange");
    pump(400);
    shot(ui, "launch-options-explained");
    explained.force_close();
    wait("the explanation to close", || {
        ui.window.visible_dialog().is_none()
    });
    // Nothing is written while Steam is open
    let new = "PROTON_USE_WINED3D=1 %command%";
    let item = ui.find("steam_620").unwrap();
    let account = steam.join("userdata/5/config");
    let file = account.join("localconfig.vdf");
    let names = [
        "UserLocalConfigStore",
        "Software",
        "Valve",
        "Steam",
        "apps",
        "620",
    ];
    let old = format!(
        "{}\"LaunchOptions\"\t\t\"mangohud %command%\"\n{}",
        names.map(|name| format!("\"{name}\"\n{{\n")).concat(),
        "}\n".repeat(names.len())
    );
    fs::create_dir_all(&account).unwrap();
    fs::write(&file, &old).unwrap();
    let closed = || ui.window.visible_dialog().is_none();
    ui.is_steam_running.set(|| true);
    assert!(ui.ask_launch_options(&item, new).is_none());
    pump(400);
    shot(ui, "reports-steam-open");
    ui.window.visible_dialog().unwrap().force_close();
    wait("the dialog to close", closed);

    // What the game has is shown first, and can come back
    ui.is_steam_running.set(|| false);
    let (dialog, _) = ui.ask_launch_options(&item, new).unwrap();
    pump(400);
    shot(ui, "reports-apply");
    dialog.emit_by_name::<()>("response", &[&"cancel"]);
    dialog.force_close();
    wait("the dialog to close", closed);
    assert_eq!(fs::read_to_string(&file).unwrap(), old);
    let (dialog, entry) = ui.ask_launch_options(&item, new).unwrap();
    entry.set_text("A=1 mangohud %command%");
    dialog.emit_by_name::<()>("response", &[&"apply"]);
    dialog.force_close();
    wait("the dialog to close", closed);
    let options = || lambda::launch_options::read(steam, "620").unwrap();
    assert_eq!(options().as_deref(), Some("A=1 mangohud %command%"));
    action(ui, "undo", None);
    assert_eq!(options().as_deref(), Some("mangohud %command%"));
    fs::remove_dir_all(steam.join("userdata")).unwrap();
    proton(ui, steam, &item);

    // With a controller, from card to card
    let press = |button| {
        ui.on_pad(Event::Button(9, button, true));
        ui.on_pad(Event::Button(9, button, false));
        pump(60);
    };
    ui.on_pad(Event::Connected(9, Family::Xbox));
    ui.protondb_page.grab_focus();
    let start = focus(ui).unwrap();
    press(Button::DPadUp);
    press(Button::DPadUp);
    let back = focus(ui).unwrap();
    assert_eq!(back.tooltip_text().as_deref(), Some("Back"));
    press(Button::DPadRight);
    let site = focus(ui).unwrap();
    assert!(site != back && site.ancestor(adw::HeaderBar::static_type()).is_some());
    press(Button::DPadLeft);
    assert!(back.has_focus());
    start.grab_focus();
    let is_card = || focus(ui).is_some_and(|focus| focus.has_css_class("report"));
    for _ in 0..4 {
        press(Button::DPadDown);
        if is_card() {
            break;
        }
    }
    assert!(is_card(), "after the link and the two launch options");
    let on = |text: &str| {
        let focus = focus(ui).and_downcast::<gtk::Button>();
        focus.is_some_and(|button| {
            button.label().as_deref() == Some(text)
                || button.tooltip_text().as_deref() == Some(text)
        })
    };
    press(Button::DPadDown);
    assert!(on("Apply…"));
    press(Button::DPadRight);
    assert!(on("Apply…"), "the end of the line");
    press(Button::DPadLeft);
    assert!(on("Copy"));
    press(Button::DPadDown);
    assert!(is_card(), "the next one");
    pump(300);
    shot(ui, "reports-controller");
    assert_eq!(count("Portal 2"), 2, "it is in the bar now");
    assert_eq!(ui.hint_bar.text(), ["A Select", "B Back"]);
    press(Button::East);
    assert!(!is_open() && in_games(ui));
    proton_games(ui, steam);
    proton_versions(ui, steam, server);
    ui.on_pad(Event::Disconnected(9));
    action(ui, "protondb", Some("steam_620"));

    // Search is about the library
    action(ui, "search", None);
    assert!(!is_open());
    action(ui, "search", None);
    action(ui, "protondb", Some("steam_620"));
    wait("the reports again", is_open);
    ui.window.set_default_size(420, 700);
    pump(500);
    shot(ui, "reports-narrow");
    ui.window.set_default_size(1170, 795);
    pump(300);
    // A game of another launcher, without reports
    action(ui, "back-to-library", None);
    choose(ui, "faugus_Hades");
    action(ui, "protondb", Some("faugus_Hades"));
    wait("the explanation", || count("No Reports Yet") == 1);
    pump(300);
    shot(ui, "reports-none");
    action(ui, "back-to-library", None);
    assert!(!is_open());
}

fn for_each_widget(root: &gtk::Widget, run: &mut dyn FnMut(&gtk::Widget)) {
    run(root);
    let mut child = root.first_child();
    while let Some(widget) = child {
        for_each_widget(&widget, run);
        child = widget.next_sibling();
    }
}

/// Without the service: a file of the user, and back.
fn own_background(ui: &Rc<MainWindow>, root: &Path) {
    let closed = || ui.window.visible_dialog().is_none();
    choose(ui, "alpha");
    wait("the image", || {
        ui.stage
            .art()
            .is_some_and(|art| art.tint.red() > art.tint.blue())
    });
    let item = ui.find("alpha").unwrap();
    let dialog = ui.choose_image(&item, Kind::Background);
    assert_eq!(dialog.status.title(), "SteamGridDB Is Off");
    assert!(!dialog.automatic.is_sensitive());
    pump(400);
    shot(ui, "background-off");
    dialog.use_file(root.join("bad.png"));
    pump(300);
    assert!(!closed() && !root.join("art/alpha").exists());

    let blue = root.join("blue.png");
    picture([20, 40, 200], 1200, 400)
        .save_to_png(&blue)
        .unwrap();
    dialog.use_file(blue);
    wait("the dialog to close", closed);
    assert_eq!(file(root, "alpha")["own_background"], true);
    let is_blue = || {
        ui.stage
            .art()
            .is_some_and(|art| art.tint.blue() > art.tint.red())
    };
    wait("the image that was chosen", is_blue);
    // Split shows the cover first, but not over what the user chose
    ui.set_layout(Layout::Split);
    pump(500);
    assert!(is_blue());
    ui.set_layout(Layout::Stage);

    let dialog = ui.choose_image(&item, Kind::Background);
    dialog.automatic.emit_clicked();
    wait("the dialog to close", closed);
    wait("the cover again", || !is_blue());
    assert!(!root.join("art/alpha").exists());
    assert!(file(root, "alpha").get("own_background").is_none());
    // Under Covers, a file changes the cover and not the background
    let dialog = ui.choose_image(&item, Kind::Cover);
    assert_eq!(dialog.dialog.title(), "Cover");
    let old = ui.covers.changes("alpha");
    dialog.use_file(root.join("bad.png"));
    pump(300);
    assert!(!closed() && ui.covers.changes("alpha") == old);
    dialog.use_file(root.join("blue.png"));
    wait("the dialog to close", closed);
    assert!(ui.covers.changes("alpha") > old && !root.join("art/alpha").exists());
    let saved = file(root, "alpha");
    assert!(saved["own_cover"] == true && saved.get("own_background").is_none());
    // There is no other: it stays
    let dialog = ui.choose_image(&item, Kind::Cover);
    dialog.automatic.emit_clicked();
    wait("the dialog to close", closed);
    pump(300);
    assert!(root.join("covers/alpha.tiff").exists());
    assert_eq!(file(root, "alpha")["own_cover"], true);
    let left = fs::read_dir(root.join("art")).unwrap().count();
    assert_eq!(left, 0, "nothing is left of the image that was refused");
}

/// With the service: search, choose, and back.
fn background(ui: &Rc<MainWindow>, root: &Path, server: &Server) {
    let closed = || ui.window.visible_dialog().is_none();
    let art = root.join("art/steam_620");
    choose(ui, "steam_620");
    server.asked();
    action(ui, "background", Some("steam_620"));
    wait("the dialog", || !closed());
    ui.window.visible_dialog().unwrap().force_close();
    wait("the dialog to close", closed);

    let dialog = ui.choose_image(&ui.find("steam_620").unwrap(), Kind::Background);
    let count = || dialog.pictures.observe_children().n_items();
    let loaded = || {
        descendants::<gtk::Picture>(dialog.pictures.upcast_ref())
            .iter()
            .all(|picture| picture.paintable().is_some())
    };
    wait("the images", || count() == 3 && loaded());
    pump(300);
    shot(ui, "background");
    assert!(dialog.more.is_visible());
    dialog.more.emit_clicked();
    wait("more images", || count() == 4);
    assert!(!dialog.more.is_visible());
    assert!(dialog.pictures.child_at_index(3).unwrap().has_focus());

    // Another list starts at its top
    ui.window.set_default_size(500, 420);
    let place = dialog.scrolled.vadjustment();
    wait("a list that scrolls", || {
        place.upper() > place.page_size() + 50.0
    });
    place.set_value(50.0);
    dialog.covers.set_active(true);
    wait("no covers", || {
        dialog.status.title() == "No Images Found" || count() == 1
    });
    dialog.backgrounds.set_active(true);
    wait("the images", || count() == 3 && loaded());
    pump(300);
    assert_eq!(place.value(), 0.0);
    ui.window.set_default_size(1170, 880);
    pump(300);

    // One that is damaged changes nothing
    let before = fs::read(&art).unwrap();
    let child = |index| dialog.pictures.child_at_index(index).unwrap();
    child(1).activate();
    pump(400);
    assert!(!closed() && fs::read(&art).unwrap() == before);

    // Another name and the other kind. Only what is asked is searched
    server.asked();
    dialog.search.set_text("Other");
    dialog.covers.set_active(true);
    wait("the covers of another game", || count() == 1 && loaded());
    pump(800);
    let searches = server.asked();
    let searches = searches.iter().filter(|asked| asked.key.is_some()).count();
    assert_eq!(searches, 2, "the name, and its covers, once");
    dialog.search.set_text("Unknown");
    wait("no images", || dialog.status.title() == "No Images Found");
    dialog.backgrounds.set_active(true);
    dialog.search.set_text("Portal 2");
    wait("the images again", || count() == 3 && loaded());
    // They have no place before the page is shown
    pump(300);

    // With a controller
    ui.on_pad(Event::Connected(7, Family::Xbox));
    let press = |button| {
        ui.on_pad(Event::Button(7, button, true));
        ui.on_pad(Event::Button(7, button, false));
        pump(80);
    };
    dialog.backgrounds.grab_focus();
    press(Button::DPadDown);
    let in_pictures =
        || focus(ui).is_some_and(|focus| focus.is::<gtk::FlowBoxChild>() && focus.is_visible());
    assert!(in_pictures(), "{:?}", focus(ui));
    while !child(2).has_focus() {
        let before = focus(ui);
        press(Button::DPadRight);
        if focus(ui) == before {
            press(Button::DPadDown);
        }
        assert!(focus(ui) != before, "the controller is stuck");
    }
    press(Button::South);
    wait("the dialog to close", closed);
    ui.on_pad(Event::Disconnected(7));
    ui.leave_controller();
    assert_eq!(fs::read(&art).unwrap(), STILL);
    assert_eq!(file(root, "steam_620")["own_background"], true);

    // Updating the covers does not replace it
    let preferences = ui.preferences();
    preferences.online.update.emit_clicked();
    wait("the update", || preferences.online.update.is_visible());
    close_preferences(ui, &preferences);
    assert_eq!(fs::read(&art).unwrap(), STILL);

    // A cover changes the tile, and leaves the background
    let item = ui.find("steam_620").unwrap();
    let shown = || tile(ui, "steam_620").unwrap().cover().paintable();
    let cover = |extension: &str| root.join(format!("covers/steam_620.{extension}"));
    choose(ui, "alpha");
    pump(300);
    let old = shown();
    let dialog = ui.choose_image(&item, Kind::Cover);
    dialog.search.set_text("Other");
    wait("a cover", || dialog.pictures.child_at_index(0).is_some());
    dialog.pictures.child_at_index(0).unwrap().activate();
    wait("the dialog to close", closed);
    assert!(cover("tiff").exists() && !cover("webp").exists());
    assert_eq!(file(root, "steam_620")["own_cover"], true);
    assert_eq!(fs::read(&art).unwrap(), STILL);
    wait("the new cover in the tile", || {
        shown().is_some() && shown() != old
    });
    let dialog = ui.choose_image(&item, Kind::Cover);
    dialog.automatic.emit_clicked();
    wait("the automatic cover", || cover("webp").exists());
    assert!(file(root, "steam_620").get("own_cover").is_none());
    wait("the dialog to close", closed);
    choose(ui, "steam_620");

    // Automatic downloads the first one again
    let dialog = ui.choose_image(&ui.find("steam_620").unwrap(), Kind::Background);
    dialog.automatic.emit_clicked();
    wait("the automatic one", || {
        fs::read(&art).is_ok_and(|image| image == HERO)
    });
    wait("the dialog to close", closed);
}

/// The version of Proton of a game of Steam.
fn proton(ui: &Rc<MainWindow>, steam: &Path, item: &GameItem) {
    let closed = || ui.window.visible_dialog().is_none();
    let names = [
        "InstallConfigStore",
        "Software",
        "Valve",
        "Steam",
        "CompatToolMapping",
    ];
    let game = |id: &str, tool: &str| {
        format!(
            "\"{id}\"\n{{\n\"name\"\t\t\"{tool}\"\n\"config\"\t\t\"\"\n\"priority\"\t\t\"250\"\n}}\n"
        )
    };
    fs::create_dir_all(steam.join("config")).unwrap();
    fs::write(
        steam.join("config/config.vdf"),
        format!(
            "{}{}{}{}",
            names.map(|name| format!("\"{name}\"\n{{\n")).concat(),
            game("0", "proton_11"),
            game("620", "GE-Proton11-6"),
            "}\n".repeat(names.len())
        ),
    )
    .unwrap();
    for id in ["GE-Proton11-9", "GE-Proton11-20"] {
        let folder = steam.join("compatibilitytools.d").join(id);
        fs::create_dir_all(&folder).unwrap();
        let text = format!(
            "\"compatibilitytools\" {{ \"compat_tools\" {{ \"{id}\" {{ \"from_oslist\" \"windows\" }} }} }}"
        );
        fs::write(folder.join("compatibilitytool.vdf"), text).unwrap();
    }
    let chosen = || lambda::proton::read(steam, "620").unwrap().game;

    // Only looking, while Steam is open
    ui.is_steam_running.set(|| true);
    let dialog = ui.choose_proton(item).unwrap();
    pump(500);
    shot(ui, "proton-steam-open");
    assert!(dialog.banner.is_revealed());
    assert!(dialog.rows.iter().all(|(_, row)| !row.is_activatable()));
    dialog.dialog.force_close();
    wait("the dialog to close", closed);

    // The one it has is not installed anymore
    ui.is_steam_running.set(|| false);
    let dialog = ui.choose_proton(item).unwrap();
    pump(500);
    shot(ui, "proton");
    let titles: Vec<_> = dialog.rows.iter().map(|(_, row)| row.title()).collect();
    assert_eq!(
        titles,
        [
            "Default of Steam",
            "GE-Proton11-6",
            "GE-Proton11-20",
            "GE-Proton11-9"
        ]
    );
    assert!(!dialog.banner.is_revealed() && !dialog.rows[1].1.is_activatable());
    dialog.rows[2].1.emit_by_name::<()>("activated", &[]);
    wait("the dialog to close", closed);
    assert_eq!(chosen().as_deref(), Some("GE-Proton11-20"));
    pump(300);
    shot(ui, "proton-chosen");
    action(ui, "undo", None);
    assert_eq!(chosen().as_deref(), Some("GE-Proton11-6"));

    // With a controller, back to the one of Steam
    let dialog = ui.choose_proton(item).unwrap();
    pump(500);
    let press = |button| {
        ui.on_pad(Event::Button(9, button, true));
        ui.on_pad(Event::Button(9, button, false));
        pump(80);
    };
    ui.on_pad(Event::Connected(9, Family::Xbox));
    for _ in 0..6 {
        if dialog.rows[0].1.has_focus() {
            break;
        }
        press(Button::DPadDown);
    }
    assert!(dialog.rows[0].1.has_focus());
    press(Button::DPadDown);
    assert!(dialog.rows.iter().skip(1).any(|(_, row)| row.has_focus()));
    press(Button::DPadUp);
    press(Button::South);
    wait("the dialog to close", closed);
    assert_eq!(chosen(), None);

    // Opened while the dialog was there: nothing is written
    let dialog = ui.choose_proton(item).unwrap();
    ui.is_steam_running.set(|| true);
    dialog.rows[1].1.emit_by_name::<()>("activated", &[]);
    wait("the dialog to close", closed);
    assert_eq!(chosen(), None);
    ui.is_steam_running.set(|| false);
    // Games of other launchers do not have it
    let other = ui.find("alpha").unwrap();
    assert!(ui.choose_proton(&other).is_none());
}

/// The same bytes each time it is asked.
fn proton_file(id: &str) -> Vec<u8> {
    static FILES: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());
    let mut files = FILES.lock().unwrap();
    if let Some((_, file)) = files.iter().find(|(known, _)| known == id) {
        return file.clone();
    }
    let file = proton_archive(id);
    files.push((id.into(), file.clone()));
    file
}

/// The page with the versions of Proton.
fn proton_versions(ui: &Rc<MainWindow>, steam: &Path, server: &Server) {
    let page = &ui.proton_page;
    let texts = || labels(page.widget.upcast_ref());
    let has = |text: &str| texts().iter().any(|label| label == text);
    let button = |card: &str, text: &str| -> Option<gtk::Button> {
        let card = descendants_with(page.cards.upcast_ref(), "version")
            .into_iter()
            .find(|widget| labels(widget).iter().any(|label| label == card))?;
        descendants::<gtk::Button>(&card)
            .into_iter()
            .find(|button| {
                button.label().as_deref() == Some(text)
                    || button.tooltip_text().as_deref() == Some(text)
            })
    };
    let [installed, available] = &page.tabs;
    let about = |end: &str| page.about.label().ends_with(end);
    let ready = || wait("the versions", || !page.is_loading());
    server.asked();
    lambda::proton::write(steam, "620", Some("GE-Proton11-9")).unwrap();

    // Nothing is asked until the user wants it
    action(ui, "proton-versions", None);
    ready();
    pump(400);
    shot(ui, "versions-off");
    assert!(server.asked().is_empty());
    assert!(has("GE-Proton11-20") && has("GE-Proton11-9") && has("Portal 2"));
    assert!(!page.refresh.is_visible());
    assert!(installed.is_active());
    available.set_active(true);
    assert!(!has("GE-Proton11-9"));
    let turn_on = button("Look for new versions", "Turn On").unwrap();
    turn_on.emit_clicked();
    wait("the new version", || {
        about(" · GE-Proton11-30 is available")
    });
    pump(400);
    shot(ui, "versions");
    assert_eq!(server.asked().len(), 1);
    assert!(has("Its author says not to use this one"));
    assert!(button("GE-Proton11-29", "Install").is_none());
    // The new one is in both
    installed.set_active(true);
    assert!(button("GE-Proton11-30", "Install").is_some());
    available.set_active(true);

    // The ones of Valve, which Steam installs
    static OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let opened = || std::mem::take(&mut *OPENED.lock().unwrap());
    ui.open_address.set(|address| {
        OPENED.lock().unwrap().push(address.into());
        Ok(())
    });
    assert!(button("Proton 9.0", "Install").is_none(), "only the newest");
    button("Proton Hotfix", "Install").unwrap().emit_clicked();
    assert_eq!(opened(), ["steam://install/2180100"]);
    let manifest = steam.join("steamapps/appmanifest_2180100.acf");
    let state = |flags: u32, done: u32| {
        let text = format!(
            "\"AppState\"\n{{\n\"StateFlags\" \"{flags}\"\n\"installdir\" \"Proton Hotfix\"\n\"BytesToDownload\" \"100\"\n\"BytesDownloaded\" \"{done}\"\n}}\n"
        );
        fs::write(&manifest, text).unwrap();
    };
    state(1026, 0);
    wait("Steam to start", || has("Steam is installing it…"));
    assert!(button("Proton Hotfix", "Install").is_none());
    state(1026, 40);
    wait("the progress", || has("Steam is installing it… 40%"));
    pump(300);
    shot(ui, "versions-valve");
    state(4, 100);
    wait("the end", || !has("Proton Hotfix"));
    installed.set_active(true);
    button("Proton Hotfix", "Remove…").unwrap().emit_clicked();
    assert_eq!(opened(), ["steam://uninstall/2180100"]);
    fs::remove_file(&manifest).unwrap();
    wait("it to go", || !has("Proton Hotfix"));
    available.set_active(true);
    assert!(button("Proton Hotfix", "Install").is_some());

    // The answer is kept for a while
    action(ui, "back-to-library", None);
    action(ui, "proton-versions", None);
    ready();
    assert!(server.asked().is_empty());
    assert!(installed.is_active());

    button("GE-Proton11-30", "Install").unwrap().emit_clicked();
    let arch = std::env::consts::ARCH;
    let new = format!("GE-Proton11-30-{arch}");
    wait("the download", || about(" · You have the newest GE-Proton"));
    assert!(!page.is_downloading() && has(&new));
    assert!(steam.join("compatibilitytools.d").join(&new).is_dir());
    pump(400);
    shot(ui, "versions-installed");

    // Not while Steam is open
    ui.is_steam_running.set(|| true);
    button("GE-Proton11-9", "Remove…").unwrap().emit_clicked();
    pump(200);
    assert!(ui.window.visible_dialog().is_none());
    ui.is_steam_running.set(|| false);
    button("GE-Proton11-9", "Remove…").unwrap().emit_clicked();
    let dialog = ui
        .window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>();
    let dialog = dialog.expect("a question");
    assert!(dialog.body().contains("Portal 2"));
    pump(400);
    shot(ui, "versions-remove");
    dialog.emit_by_name::<()>("response", &[&"remove"]);
    dialog.force_close();
    wait("the version to go", || !has("GE-Proton11-9"));
    assert!(!steam.join("compatibilitytools.d/GE-Proton11-9").exists());
    assert_eq!(lambda::proton::read(steam, "620").unwrap().game, None);

    // The ones no game chose go together, first the ones of Lambda and then the ones of Valve
    lambda::proton::write(steam, "620", Some("GE-Proton11-20")).unwrap();
    state(4, 100);
    action(ui, "refresh-proton", None);
    ready();
    wait("the one of Valve", || has("Proton Hotfix"));
    let free = || {
        let buttons = descendants::<gtk::Button>(page.cards.upcast_ref());
        let mut buttons = buttons.into_iter();
        buttons.find(|button| {
            button
                .label()
                .is_some_and(|text| text.starts_with("Free Up"))
        })
    };
    pump(300);
    shot(ui, "versions-free");
    ui.is_steam_running.set(|| true);
    free().unwrap().emit_clicked();
    pump(200);
    assert!(ui.window.visible_dialog().is_none());
    ui.is_steam_running.set(|| false);
    for answer in ["cancel", "remove"] {
        free().unwrap().emit_clicked();
        let dialog = ui.window.visible_dialog();
        let dialog = dialog.and_downcast::<adw::AlertDialog>().unwrap();
        let body = dialog.body();
        assert!(
            body.contains(&new) && body.contains("Proton Hotfix"),
            "{body}"
        );
        assert!(!body.contains("GE-Proton11-20"), "{body}");
        pump(400);
        shot(ui, "versions-free-question");
        assert!(opened().is_empty() && has(&new));
        dialog.emit_by_name::<()>("response", &[&answer]);
        dialog.force_close();
        pump(300);
    }
    wait("the versions to go", || !has(&new));
    assert!(!steam.join("compatibilitytools.d").join(&new).exists());
    assert!(steam.join("compatibilitytools.d/GE-Proton11-20").exists());
    wait("Steam to be asked", || !OPENED.lock().unwrap().is_empty());
    assert_eq!(opened(), ["steam://uninstall/2180100"]);
    fs::remove_file(&manifest).unwrap();
    wait("it to go", || !has("Proton Hotfix"));
    assert!(opened().is_empty() && free().is_none());
    lambda::proton::write(steam, "620", None).unwrap();

    ui.window.set_default_size(420, 700);
    pump(500);
    shot(ui, "versions-narrow");
    available.set_active(true);
    pump(300);
    shot(ui, "versions-narrow-available");
    ui.window.set_default_size(1170, 795);
    pump(500);
    installed.set_active(true);

    // With a controller, through every button and back
    let press = |button| {
        ui.on_pad(Event::Button(9, button, true));
        ui.on_pad(Event::Button(9, button, false));
        pump(60);
    };
    ui.on_pad(Event::Connected(9, Family::Xbox));
    press(Button::RightTrigger);
    assert!(available.is_active() && available.has_focus());
    // Left and right never leave the line, but for the header bar at the ends of the first one
    press(Button::DPadRight);
    assert!(page.refresh.has_focus(), "{:?}", focus(ui));
    // The buttons of the window are after it
    let on_close = || focus(ui).is_some_and(|focus| focus.has_css_class("close"));
    for _ in 0..3 {
        press(Button::DPadRight);
    }
    assert!(on_close(), "{:?}", focus(ui));
    press(Button::DPadDown);
    assert!(available.has_focus(), "{:?}", focus(ui));
    press(Button::DPadLeft);
    assert!(installed.has_focus() && available.is_active());
    press(Button::DPadLeft);
    let back = focus(ui).unwrap();
    assert_eq!(back.tooltip_text().as_deref(), Some("Back"));
    press(Button::DPadRight);
    assert!(page.refresh.has_focus());
    press(Button::DPadDown);
    press(Button::DPadDown);
    let in_row = focus(ui).unwrap();
    assert!(in_row.is_ancestor(&page.cards));
    press(Button::DPadRight);
    assert!(in_row.has_focus());
    available.grab_focus();
    let wanted = button("GE-Proton11-28", "Install").unwrap();
    let mut seen = false;
    for _ in 0..12 {
        press(Button::DPadDown);
        seen |= wanted.has_focus();
    }
    assert!(seen);
    let last = focus(ui).unwrap();
    assert!(last.is_ancestor(&page.cards));
    press(Button::DPadDown);
    assert!(last.has_focus(), "it stays at the end");
    if let Some(more) = last.downcast_ref::<gtk::Button>() {
        assert_eq!(more.label().as_deref(), Some("Show More"));
        press(Button::South);
        wait("the rest", || button("Proton 9.0", "Install").is_some());
        assert!(
            focus(ui).unwrap().is_ancestor(&page.cards),
            "it goes on from there"
        );
    }
    press(Button::LeftTrigger);
    assert!(installed.is_active() && has("GE-Proton11-20"));
    press(Button::RightTrigger);
    pump(300);
    shot(ui, "versions-controller");
    assert_eq!(ui.hint_bar.text(), ["A Select", "B Back"]);
    press(Button::East);
    assert!(in_games(ui));
}

fn descendants_with(widget: &gtk::Widget, class: &str) -> Vec<gtk::Widget> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if widget.has_css_class(class) {
            found.push(widget.clone());
        } else {
            found.extend(descendants_with(&widget, class));
        }
        child = widget.next_sibling();
    }
    found
}

/// The page with the version of every game, of Steam and of Heroic.
fn proton_games(ui: &Rc<MainWindow>, steam: &Path) {
    let page = &ui.proton_games;
    let heroic = ui.places.config.join("heroic");
    let enable = |enabled| {
        let preferences = ui.preferences();
        pump(300);
        let sources = &preferences.import.sources;
        let row = sources.iter().find(|(source, _)| *source == Source::Heroic);
        let row = row.unwrap().1.downcast_ref::<adw::ExpanderRow>().unwrap();
        row.set_enable_expansion(enabled);
        close_preferences(ui, &preferences);
    };
    let game = |id: &str, title: &str, platform: &str| {
        json!({"app_name": id, "title": title, "runner": "sideload",
            "install": {"platform": platform}})
    };
    let mut games = vec![
        game("w", "Windows Game", "Windows"),
        game("l", "Linux Game", "linux"),
    ];
    let many = ["m1", "m2", "m3", "m4"];
    games.extend(many.map(|id| game(id, &format!("Many {id}"), "Windows")));
    fs::create_dir_all(heroic.join("sideload_apps")).unwrap();
    fs::write(
        heroic.join("sideload_apps/library.json"),
        json!({"games": games}).to_string(),
    )
    .unwrap();
    let default = json!({"bin": "/usr/bin/wine", "name": "wine-11", "type": "wine"});
    fs::write(
        heroic.join("config.json"),
        json!({"defaultSettings": {"wineVersion": default}}).to_string(),
    )
    .unwrap();
    let proton = steam.join("compatibilitytools.d/GE-Proton11-20");
    fs::write(proton.join("proton"), "").unwrap();
    enable(true);
    ui.is_heroic_running.set(|| false);
    ui.is_steam_running.set(|| false);
    let done = || ui.window.lookup_action("import").unwrap().is_enabled();
    action(ui, "import", None);
    wait("the import", done);
    if let Some(alert) = ui.window.visible_dialog() {
        alert.force_close();
        wait("the alert to close", || {
            ui.window.visible_dialog().is_none()
        });
    }
    lambda::proton::write(steam, "620", Some("GE-Proton11-6")).unwrap();

    let text = |game: &str| page.button(game).map(|(_, text)| text);
    let says = |game: &str, wanted: &str| {
        wait(wanted, || text(game).as_deref() == Some(wanted));
    };
    let choose = |game: &str, option: &str| {
        let (button, _) = page.button(game).unwrap();
        button.popup();
        pump(300);
        let rows = descendants::<gtk::Button>(button.popover().unwrap().upcast_ref());
        let row = rows
            .iter()
            .find(|row| labels(row.upcast_ref()) == [option])
            .unwrap();
        row.emit_clicked();
        pump(200);
    };
    action(ui, "proton-games", None);
    says("Portal 2", "GE-Proton11-6 (not found)");
    says("Windows Game", "Default (wine-11)");
    assert_eq!(text("Linux Game"), None);
    pump(500);
    shot(ui, "proton-games");

    choose("Portal 2", "GE-Proton11-20");
    says("Portal 2", "GE-Proton11-20");
    let steam_choice = || lambda::proton::read(steam, "620").unwrap().game;
    assert_eq!(steam_choice().as_deref(), Some("GE-Proton11-20"));
    choose("Windows Game", "GE-Proton11-20");
    says("Windows Game", "GE-Proton11-20");
    let file = heroic.join("GamesConfig/w.json");
    let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let bin = proton.join("proton");
    assert_eq!(saved["w"]["wineVersion"]["bin"], bin.to_str().unwrap());
    action(ui, "undo", None);
    says("Windows Game", "Default (wine-11)");
    choose("Windows Game", "GE-Proton11-20");
    says("Windows Game", "GE-Proton11-20");

    page.search.set_text("portal");
    wait("the search", || text("Windows Game").is_none());
    assert!(text("Portal 2").is_some());
    page.search.set_text("nothing");
    wait("no game", || page.about.label() == "No game has this name.");
    page.search.set_text("");
    wait("every game", || text("Windows Game").is_some());

    // Each launcher alone
    page.filters[2].1.set_active(true);
    assert!(text("Portal 2").is_none() && text("Windows Game").is_some());
    page.filters[0].1.set_active(true);
    ui.is_heroic_running.set(|| true);
    action(ui, "proton-games", None);
    wait("the message", || {
        page.about.label().contains("Heroic is open")
    });
    assert!(!page.button("Windows Game").unwrap().0.is_sensitive());
    assert!(page.button("Portal 2").unwrap().0.is_sensitive());
    pump(300);
    shot(ui, "proton-games-open");
    ui.is_heroic_running.set(|| false);

    // From the menu of the game, with a controller
    action(ui, "back-to-library", None);
    action(ui, "proton", Some("heroic_sideload_w"));
    let (button, _) = page.button("Windows Game").unwrap();
    wait("the game", || button.focus_child().is_some());
    let press = |button| {
        ui.on_pad(Event::Button(9, button, true));
        ui.on_pad(Event::Button(9, button, false));
        pump(150);
    };
    press(Button::South);
    wait("the versions", || {
        ui.hint_bar.text() == ["A Select", "B Close"]
    });
    pump(300);
    shot(ui, "proton-games-choices");
    press(Button::DPadUp);
    press(Button::South);
    pump(300);
    says("Windows Game", "wine-11");
    assert_eq!(
        ui.hint_bar.text(),
        ["A Select", "LB RB Launchers", "B Back"]
    );
    press(Button::RightTrigger);
    assert!(page.filters[1].1.is_active() && text("Windows Game").is_none());
    press(Button::LeftTrigger);
    assert!(page.filters[0].1.is_active() && text("Windows Game").is_some());
    choose("Windows Game", "GE-Proton11-20");
    ui.window.set_default_size(420, 700);
    pump(500);
    shot(ui, "proton-games-narrow");
    ui.window.set_default_size(1170, 795);
    pump(300);

    // The versions, with who uses each one, and back here
    page.manage.emit_clicked();
    wait("the versions", || !ui.proton_page.is_loading());
    let texts = labels(ui.proton_page.widget.upcast_ref());
    assert!(
        ["Windows Game", "Portal 2"]
            .iter()
            .all(|name| texts.iter().any(|text| text == name))
    );
    pump(400);
    shot(ui, "versions-launchers");
    press(Button::East);
    let shown = || ui.pages.visible_child_name().unwrap();
    assert_eq!(shown(), "proton-games");

    // With many games, the rest are behind a button
    for id in many {
        let mut saved = json!({});
        saved[id] =
            json!({"wineVersion": {"bin": bin, "name": "GE-Proton11-20", "type": "proton"}});
        fs::write(
            heroic.join(format!("GamesConfig/{id}.json")),
            saved.to_string(),
        )
        .unwrap();
    }
    page.manage.emit_clicked();
    let versions = &ui.proton_page;
    let more = || {
        let buttons = descendants::<gtk::Button>(versions.cards.upcast_ref());
        let mut buttons = buttons.into_iter();
        buttons.find(|button| button.label().as_deref() == Some("and 2 more"))
    };
    wait("the versions", || {
        !versions.is_loading() && more().is_some()
    });
    assert_eq!(versions.caption.label(), " ");
    more().unwrap().grab_focus();
    pump(300);
    let caption = versions.caption.label();
    assert!(caption.starts_with("GE-Proton11-20: "), "{caption}");
    assert!(caption.ends_with(", 6 games"), "{caption}");
    shot(ui, "versions-many");
    ui.window.set_default_size(420, 700);
    pump(500);
    shot(ui, "versions-many-narrow");
    assert_eq!(ui.window.width(), 420);
    ui.window.set_default_size(1170, 795);
    pump(500);
    more().unwrap().grab_focus();
    press(Button::South);
    wait("its games", || {
        page.about.label() == "6 games with GE-Proton11-20."
    });
    assert_eq!(shown(), "proton-games");
    assert!(text("Many m4").is_some() && text("Portal 2").is_some());
    pump(300);
    shot(ui, "proton-games-of-version");
    // A game that changes stays, to take it back
    choose("Many m4", "Default (wine-11)");
    says("Many m4", "Default (wine-11)");
    press(Button::East);
    assert_eq!(shown(), "proton");
    wait("the button again", || {
        let buttons = descendants::<gtk::Button>(versions.cards.upcast_ref());
        let mut buttons = buttons.into_iter();
        buttons.any(|button| button.label().as_deref() == Some("and 1 more") && button.has_focus())
    });
    press(Button::South);
    wait("its games", || {
        page.about.label() == "5 games with GE-Proton11-20."
    });
    assert!(text("Many m4").is_none());
    page.clear.emit_clicked();
    assert!(text("Many m4").is_some() && page.manage.is_visible());
    action(ui, "proton-versions", None);
    wait("the versions", || !versions.is_loading());
    press(Button::East);
    assert_eq!(shown(), "proton-games");
    press(Button::East);
    assert!(in_games(ui));

    enable(false);
    let many = many.map(|id| format!("heroic_sideload_{id}"));
    let two = ["heroic_sideload_w", "heroic_sideload_l"].map(str::to_owned);
    for id in two.iter().chain(&many) {
        action(ui, "remove", Some(id));
    }
    fs::remove_dir_all(heroic).unwrap();
}

fn controller(ui: &Rc<MainWindow>, root: &Path) {
    ui.window.set_default_size(1170, 880);
    let press = |button| {
        ui.on_pad(Event::Button(1, button, true));
        ui.on_pad(Event::Button(1, button, false));
        pump(80);
    };
    let legend = || ui.hint_bar.text();
    let is_shown = || ui.hint_bar.widget.reveals_child();
    let in_hero = || focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.hero.widget));
    let in_tabs = || focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.top.tabs.widget));
    let games = names(ui);
    assert!(ui.window.is_active() && games.len() > 6);

    // Being connected is not being used
    ui.on_pad(Event::Connected(0, Family::Xbox));
    ui.on_pad(Event::Connected(1, Family::Playstation));
    assert!(!is_shown());

    ui.games.select(0);
    ui.games.grab_focus();
    press(Button::DPadRight);
    assert_eq!(current(ui), games[1]);
    assert!(is_shown() && in_games(ui));
    assert_eq!(
        legend(),
        [
            "Cross Play",
            "Square Game Menu",
            "Triangle Search",
            "L1 R1 Sources",
            "OPTIONS Main Menu",
            "Circle Quit"
        ]
    );
    assert_eq!(ui.hero.title.label(), games[1]);
    pump(300);
    shot(ui, "controller-playstation");
    press(Button::DPadLeft);
    press(Button::DPadLeft);
    assert_eq!(current(ui), games[0], "it stops at the first");

    // The stick, with the other controller, whose symbols are shown
    ui.on_pad(Event::Stick(0, Axis::LeftStickX, 1.0));
    assert_eq!(current(ui), games[1]);
    assert_eq!(legend()[0], "A Play");
    wait("a held direction to repeat", || current(ui) == games[3]);
    ui.on_pad(Event::Stick(0, Axis::LeftStickX, 0.0));
    let stopped = current(ui);
    pump(600);
    assert_eq!(current(ui), stopped);

    // Up from the row: the buttons of the game, the tabs, and back
    press(Button::DPadUp);
    assert!(ui.hero.play.has_focus());
    assert_eq!(legend()[0], "Cross Select");
    press(Button::DPadRight);
    assert!(ui.hero.favorite.has_focus());
    for _ in 0..6 {
        press(Button::DPadRight);
    }
    assert!(ui.hero.more.is_ancestor(&ui.hero.widget) && in_hero());
    press(Button::DPadUp);
    press(Button::DPadUp);
    assert!(in_tabs());
    press(Button::DPadRight);
    press(Button::South);
    wait("the next tab", || ui.top.tabs.selected() != Shown::All);
    assert_eq!(
        names(ui).len(),
        rows(ui)[1]
            .rsplit(' ')
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap()
    );
    assert_ne!(ui.top.tabs.selected(), Shown::All);
    press(Button::LeftTrigger);
    press(Button::LeftTrigger);
    assert_eq!(ui.top.tabs.selected(), Shown::All);
    assert!(in_tabs());
    press(Button::DPadDown);
    assert!(in_hero());
    press(Button::DPadDown);
    assert!(in_games(ui));
    press(Button::RightTrigger);
    assert!(ui.top.tabs.selected() != Shown::All && in_games(ui));
    press(Button::LeftTrigger);

    // In the grids
    for (layout, id, _) in &Layout::ALL[1..] {
        action(ui, "layout", Some(id));
        pump(400);
        let columns = columns_shown(ui);
        assert!(columns > 1 && games.len() > columns);
        ui.games.select(0);
        ui.games.grab_focus();
        press(Button::DPadRight);
        assert_eq!(current(ui), games[1]);
        press(Button::DPadLeft);
        press(Button::DPadDown);
        assert_eq!(current(ui), games[columns]);
        for _ in 0..games.len() / columns + 1 {
            press(Button::DPadDown);
        }
        assert!(ui.games.position() as usize / columns == (games.len() - 1) / columns);
        ui.games.select(0);
        press(Button::DPadUp);
        if *layout == Layout::Split {
            assert!(in_tabs());
            press(Button::DPadDown);
            assert!(in_games(ui));
            press(Button::DPadLeft);
            assert!(ui.hero.play.has_focus());
            for _ in 0..4 {
                press(Button::DPadRight);
            }
        } else {
            assert!(ui.hero.play.has_focus());
            press(Button::DPadDown);
        }
        assert!(in_games(ui), "{id}");
        assert_eq!(current(ui), games[0]);
    }
    action(ui, "layout", Some("stage"));
    pump(400);

    // The menu of a game
    press(Button::DPadRight);
    let game = current(ui);
    press(Button::West);
    wait("the menu", || legend() == ["Cross Select", "Circle Close"]);
    pump(300);
    shot(ui, "game-menu");
    // Around it, and to the searches and back
    let focused = || {
        let focus = gtk::prelude::GtkWindowExt::focus(&ui.window).unwrap();
        labels(&focus).join("")
    };
    assert_eq!(focused(), "Play");
    press(Button::DPadUp);
    assert_eq!(focused(), "Remove");
    press(Button::DPadDown);
    assert_eq!(focused(), "Play");
    while focused() != "Search on the Web" {
        press(Button::DPadDown);
    }
    press(Button::DPadRight);
    pump(400);
    shot(ui, "game-menu-web");
    press(Button::DPadDown);
    assert_eq!(focused(), "IGDB");
    press(Button::East);
    assert_eq!(focused(), "Search on the Web");
    assert_eq!(legend(), ["Cross Select", "Circle Close"]);
    // Nothing behind the menu reacts
    press(Button::North);
    assert!(!ui.top.is_searching());
    press(Button::East);
    wait("the menu to close", || legend().len() > 2);
    pump(200);
    assert!(in_games(ui) && current(ui) == game);
    let was = ui.find("alpha").is_some();
    assert!(was);

    // Searching
    press(Button::North);
    assert!(ui.top.is_searching());
    assert_eq!(legend(), ["Circle Close Search"]);
    pump(300);
    press(Button::DPadDown);
    assert!(in_games(ui), "from the search to its results");
    assert_eq!(
        legend(),
        ["Cross Play", "Square Game Menu", "Circle Close Search"]
    );
    press(Button::East);
    assert!(!ui.top.is_searching());
    pump(300);

    // The main menu
    press(Button::Start);
    wait("the main menu", || legend().len() == 2);
    press(Button::East);
    wait("the main menu to close", || legend().len() > 2);
    if !in_games(ui) {
        press(Button::East);
    }
    assert!(in_games(ui));
    for style in [MainMenu::Panel, MainMenu::Compact] {
        let dialog = ui.preferences();
        dialog.menu.set_selected(style as u32);
        assert_eq!(Settings::load(root.join("settings.json")).main_menu, style);
        close_preferences(ui, &dialog);
        press(Button::Start);
        wait("the main menu", || legend().len() == 2);
        pump(300);
        let menu = ui.top.menu.popover().unwrap();
        let find = |text: &str| {
            let buttons = descendants::<gtk::Button>(menu.upcast_ref());
            let found = buttons.into_iter().find(|button| {
                labels(button.upcast_ref())
                    .iter()
                    .any(|label| label == text)
                    || button.tooltip_text().as_deref() == Some(text)
            });
            found.unwrap_or_else(|| panic!("{text}"))
        };
        // These are chosen with the menu open
        let in_menu = || focus(ui).is_some_and(|focus| focus.is_ancestor(&menu));
        find("Split").grab_focus();
        find("Split").emit_clicked();
        pump(300);
        assert_eq!(ui.stage.layout(), Layout::Split);
        assert!(menu.is_visible() && in_menu(), "{:?}", focus(ui));
        assert!(
            find("Split")
                .downcast::<gtk::ToggleButton>()
                .unwrap()
                .is_active()
        );
        find("Stage").emit_clicked();
        pump(300);
        assert_eq!(ui.stage.layout(), Layout::Stage);
        if style == MainMenu::Compact {
            assert!(!find("Z-A").is_mapped());
            find("Sort").emit_clicked();
            pump(300);
        }
        assert!(find("Z-A").is_mapped());
        find("Z-A").grab_focus();
        find("Z-A").emit_clicked();
        pump(200);
        assert_eq!(Settings::load(root.join("settings.json")).sort, "z-a");
        assert!(menu.is_visible() && in_menu());
        find("Last Played").emit_clicked();
        // From the games, Back leads to the way out, and back again
        press(Button::East);
        wait("the menu to close", || !menu.is_visible());
        ui.games.grab_focus();
        pump(100);
        for _ in 0..2 {
            press(Button::East);
            pump(300);
            assert!(in_menu_now(ui), "{:?}", focus(ui));
            let quit = labels(&focus(ui).unwrap());
            assert!(quit.iter().any(|label| label == "Quit Lambda"), "{quit:?}");
            shot(ui, &format!("quit-{style:?}"));
            press(Button::East);
            pump(300);
            assert!(!in_menu_now(ui));
            ui.games.grab_focus();
            pump(100);
        }
        press(Button::Start);
        pump(300);
        let menu = ui.top.menu.popover().unwrap();
        let find = |text: &str| {
            let buttons = descendants::<gtk::Button>(menu.upcast_ref());
            let found = buttons.into_iter().find(|button| {
                labels(button.upcast_ref())
                    .iter()
                    .any(|label| label == text)
                    || button.tooltip_text().as_deref() == Some(text)
            });
            found.unwrap_or_else(|| panic!("{text}"))
        };
        let in_menu = || in_menu_now(ui);
        // Every button can be reached with the directions
        let first = find("Stage");
        first.grab_focus();
        let mut seen = Vec::new();
        for _ in 0..12 {
            seen.extend(focus(ui).map(|focus| labels(&focus)).unwrap_or_default());
            press(Button::DPadDown);
            assert!(in_menu());
        }
        for text in [
            "Show Hidden",
            "Proton",
            "Preferences",
            "Check for Updates",
            "Quit Lambda",
        ] {
            assert!(seen.iter().any(|label| label == text), "{text}: {seen:?}");
        }
        find("Show Hidden").emit_clicked();
        wait("the menu to close", || !menu.is_visible());
        assert_eq!(ui.top.tabs.selected(), Shown::Hidden);
        action(ui, "show-hidden", None);
        pump(200);
        ui.games.grab_focus();
    }
    let dialog = ui.preferences();
    dialog.menu.set_selected(0);
    close_preferences(ui, &dialog);

    // A dialog
    let dialog = ui.preferences();
    wait("the preferences", || {
        dialog.widget.is_mapped() && legend().len() == 3
    });
    pump(400);
    let before = focus(ui);
    assert_eq!(before, Some(dialog.categories[0].clone().upcast()));
    press(Button::DPadDown);
    assert_eq!(dialog.pages.visible_child_name().as_deref(), Some("Import"));
    press(Button::RightTrigger);
    press(Button::RightTrigger);
    assert_eq!(dialog.pages.visible_child_name().as_deref(), Some("Online"));
    press(Button::LeftTrigger);
    press(Button::DPadRight);
    let in_page = || focus(ui).unwrap().is_ancestor(&dialog.pages);
    assert!(in_page());
    // To the last row, and it stays there
    let mut last = focus(ui);
    for _ in 0..40 {
        press(Button::DPadDown);
        assert!(in_page());
        if focus(ui) == last {
            break;
        }
        last = focus(ui);
    }
    pump(300);
    shot(ui, "controller-import");
    assert!(focus(ui) == last);
    press(Button::DPadLeft);
    assert!(dialog.categories[1].has_focus(), "{:?}", focus(ui));
    // The removed games are inside of a category
    dialog.show_removed(ui.removed_games(), |_| false);
    press(Button::East);
    assert_eq!(dialog.pages.visible_child_name().as_deref(), Some("Import"));
    assert!(dialog.widget.is_mapped());
    ui.window.set_default_size(420, 700);
    wait("the categories above", || {
        dialog.categories[0].is_mapped()
            && dialog.categories[0]
                .compute_bounds(&dialog.widget)
                .unwrap()
                .y()
                == dialog.categories[1]
                    .compute_bounds(&dialog.widget)
                    .unwrap()
                    .y()
    });
    dialog.categories[1].grab_focus();
    press(Button::DPadRight);
    press(Button::DPadDown);
    assert!(in_page());
    pump(300);
    shot(ui, "preferences-narrow");
    let bounds = |button: &gtk::ToggleButton| button.compute_bounds(&dialog.widget).unwrap();
    let (first, last) = (bounds(&dialog.categories[0]), bounds(&dialog.categories[2]));
    assert!(
        (first.width() - last.width()).abs() <= 1.0,
        "they share the width"
    );
    let after = dialog.widget.width() as f32 - last.x() - last.width();
    assert!((first.x() - after).abs() <= 1.0, "{} {after}", first.x());
    ui.window.set_default_size(1170, 880);
    pump(500);
    press(Button::East);
    assert!(!dialog.widget.is_mapped() && in_games(ui));
    pump(400);

    // Cross on a game plays it
    fs::remove_file(root.join("ran")).unwrap();
    choose(ui, "alpha");
    ui.games.grab_focus();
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
    wait("the preferences", || dialog.widget.is_mapped());
    dialog.hint_mode.set_selected(1);
    assert!(is_shown());
    dialog.hint_style.set_selected(2);
    assert_eq!(legend()[0], "Cross Select");
    dialog.layout.grab_focus();
    dialog.layout.set_selected(1);
    assert!(focus(ui).unwrap().is_ancestor(&dialog.pages));
    assert_eq!(ui.stage.layout(), Layout::Split);
    dialog.check_updates.set_active(true);
    pump(400);
    shot(ui, "controller-preferences");
    dialog.hint_mode.set_selected(0);
    let saved = Settings::load(root.join("settings.json"));
    assert!(saved.layout == Layout::Split && saved.hint_style == HintStyle::Playstation);
    assert!(saved.check_updates);
    dialog.check_updates.set_active(false);
    dialog.layout.set_selected(0);
    close_preferences(ui, &dialog);
}

fn collections(ui: &Rc<MainWindow>, root: &Path) {
    ui.window.set_default_size(1170, 880);
    let collection = |name: &str| Shown::Collection(name.into());
    let before = rows(ui);
    action(ui, "favorite", Some("alpha"));
    assert_eq!(file(root, "alpha")["favorite"], true);
    assert_eq!(rows(ui)[1], "Favorites 1");
    ui.top.tabs.select(&Shown::Favorites);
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
    ui.top.tabs.select(&collection("Finish in 2027"));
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
    choose(ui, "alpha");
    let facts = ui.hero.facts.label().replace('\u{a0}', " ");
    assert!(facts.contains("8 h 20 min"), "{facts}");

    // Renaming and deleting, with undo
    let (dialog, entry) = ui.edit_collection().unwrap();
    wait("the dialog", || entry.is_mapped());
    pump(400);
    shot(ui, "collection-edit");
    entry.set_text(" Someday ");
    dialog.emit_by_name::<()>("response", &[&"rename"]);
    dialog.force_close();
    assert_eq!(ui.top.tabs.selected(), collection("Someday"));
    assert_eq!(names(ui).len(), 2);
    assert_eq!(file(root, "beta")["collections"], json!(["Someday"]));
    wait("the dialog to close", || {
        ui.window.visible_dialog().is_none()
    });
    let (dialog, _) = ui.edit_collection().unwrap();
    dialog.emit_by_name::<()>("response", &[&"delete"]);
    dialog.force_close();
    assert_eq!(ui.top.tabs.collections(), ["With Friends"]);
    assert_eq!(ui.top.tabs.selected(), Shown::All);
    assert!(file(root, "beta").get("collections").is_none());
    action(ui, "undo", None);
    assert_eq!(ui.top.tabs.collections(), ["Someday", "With Friends"]);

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
    wait("the preferences", || dialog.widget.is_mapped());
    pump(400);
    shot(&ui, "preferences");
    let heights = dialog.categories.iter().map(|button| button.height());
    assert!(
        heights.max() < Some(60),
        "beside the page they are not stretched"
    );
    dialog.cover_launches_game.set_active(true);
    assert!(Settings::load(root.join("settings.json")).cover_launches_game);
    fs::remove_file(root.join("ran")).unwrap();
    close_preferences(&ui, &dialog);
    pump(200);
    activate(&ui, "Alpha");
    wait("a click to play", || root.join("ran").exists());

    let before = names(&ui);
    // Beside the library, changing it while they are open
    let dialog = ui.preferences();
    let page = || ui.pages.visible_child_name().unwrap();
    assert_eq!(page(), "preferences");
    dialog.place.set_selected(1);
    wait("the panel", || {
        page() == "library" && dialog.widget.is_mapped()
    });
    let settings = Settings::load(root.join("settings.json"));
    assert_eq!(settings.preferences, PreferencesPlace::Panel);
    wait("the focus", || {
        focus(&ui).is_some_and(|focus| focus.is_ancestor(&dialog.pages))
    });
    pump(400);
    shot(&ui, "preferences-panel");
    let bounds = dialog.widget.compute_bounds(&ui.window).unwrap();
    let right = (bounds.x() + bounds.width()) as i32;
    assert!(right == ui.window.width() && bounds.x() as i32 > right / 2);
    dialog.layout.set_selected(1);
    assert_eq!(ui.stage.layout(), Layout::Split);
    pump(400);
    assert!(focus(&ui).unwrap().is_ancestor(&dialog.pages));
    shot(&ui, "preferences-panel-split");
    dialog.layout.set_selected(0);
    ui.on_pad(Event::Connected(3, Family::Xbox));
    let press = |button| {
        ui.on_pad(Event::Button(3, button, true));
        ui.on_pad(Event::Button(3, button, false));
        pump(80);
    };
    // The library does not react, and the controller comes back from it
    press(Button::North);
    assert!(!ui.top.is_searching());
    ui.games.grab_focus();
    press(Button::DPadDown);
    assert!(focus(&ui).unwrap().is_ancestor(&dialog.widget));
    press(Button::RightTrigger);
    assert_eq!(dialog.pages.visible_child_name().as_deref(), Some("Import"));
    ui.window.set_default_size(420, 700);
    pump(500);
    assert_eq!(ui.window.width(), 420);
    shot(&ui, "preferences-panel-narrow");
    ui.window.set_default_size(1170, 880);
    pump(500);
    ui.games.grab_focus();
    press(Button::East);
    assert!(!dialog.widget.is_mapped() && in_games(&ui));

    // Over another page, only the panel goes away
    action(&ui, "proton-games", None);
    let dialog = ui.preferences();
    pump(200);
    assert!(dialog.widget.is_mapped() && page() == "proton-games");
    press(Button::East);
    assert!(!dialog.widget.is_mapped() && page() == "proton-games");
    press(Button::East);
    assert!(in_games(&ui));
    ui.on_pad(Event::Disconnected(3));
    let dialog = ui.preferences();
    dialog.place.set_selected(0);
    wait("the page", || {
        page() == "preferences" && dialog.widget.is_mapped()
    });
    close_preferences(&ui, &dialog);

    let dialog = ui.preferences();
    dialog.remove_all.emit_by_name::<()>("activated", &[]);
    wait("an empty library", || {
        ui.stage.is_empty() && ui.empty.title() == "No Games" && !dialog.widget.is_mapped()
    });
    pump(300);
    shot(&ui, "empty");
    action(&ui, "undo", None);
    assert_eq!(names(&ui), before);

    // Another window finds everything as it was left
    ui.on_pad(Event::Connected(9, Family::Xbox));
    ui.games.grab_focus();
    pump(200);
    for button in [Button::East, Button::South] {
        assert!(ui.window.is_visible());
        ui.on_pad(Event::Button(9, button, true));
        ui.on_pad(Event::Button(9, button, false));
        pump(300);
    }
    wait("Lambda to quit", || !ui.window.is_visible());
    let weak = Rc::downgrade(&ui);
    drop(ui);
    pump(300);
    assert!(weak.upgrade().is_none(), "the closed window leaks");
    let ui = open(app, root, services);
    assert_eq!(names(&ui), before);

    let dialog = ui.preferences();
    dialog.exit_after_launch.set_active(true);
    close_preferences(&ui, &dialog);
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

/// As Enter or two clicks do.
fn activate(ui: &MainWindow, name: &str) {
    let position = names(ui).iter().position(|shown| shown == name).unwrap() as u32;
    ui.games.row.emit_by_name::<()>("activate", &[&position]);
}

fn choose(ui: &Rc<MainWindow>, id: &str) {
    ui.show_game(&ui.find(id).unwrap());
}

fn current(ui: &MainWindow) -> String {
    ui.games.current().unwrap().game().name.clone()
}

fn tile(ui: &MainWindow, id: &str) -> Option<Tile> {
    let mut tiles = ui.games.tiles().into_iter();
    tiles.find(|tile| tile.item().is_some_and(|item| item.id() == id))
}

fn close_preferences(ui: &MainWindow, preferences: &Preferences) {
    action(ui, "back-to-library", None);
    assert_eq!(ui.pages.visible_child_name().as_deref(), Some("library"));
    assert!(!preferences.widget.is_mapped());
}

fn in_menu_now(ui: &MainWindow) -> bool {
    let menu = ui.top.menu.popover();
    menu.is_some_and(|menu| {
        menu.is_visible() && focus(ui).is_some_and(|focus| focus.is_ancestor(&menu))
    })
}

fn in_games(ui: &MainWindow) -> bool {
    focus(ui).is_some_and(|focus| focus.is_ancestor(&ui.games.view))
}

fn focus(ui: &MainWindow) -> Option<gtk::Widget> {
    GtkWindowExt::focus(&ui.window)
}

fn file(root: &Path, id: &str) -> Value {
    let text = fs::read(root.join(format!("games/{id}.json"))).unwrap();
    serde_json::from_slice(&text).unwrap()
}

fn rows(ui: &MainWindow) -> Vec<String> {
    let rows = ui.top.tabs.rows().into_iter();
    rows.map(|(shown, count)| format!("{} {count}", shown.title()))
        .collect()
}

fn labels(widget: &gtk::Widget) -> Vec<String> {
    descendants::<gtk::Label>(widget)
        .iter()
        .map(|label| label.label().into())
        .collect()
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
    let items = ui.games.shown.iter::<gtk::glib::Object>();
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
