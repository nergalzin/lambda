//! The real window on a virtual display (see scripts/test.sh).
//! `LAMBDA_SHOTS=folder` also saves pictures of the window, rendered by the app
//! itself: the screen of the user is never captured.

mod common;

use std::fs;
use std::path::Path;

use adw::prelude::*;
use common::{pump, wait};
use gtk::{gdk, graphene};
use lambda::library::Library;
use lambda::settings::Settings;
use lambda::ui::card::Card;
use lambda::ui::item::GameItem;
use lambda::ui::window::MainWindow;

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
    let ui = MainWindow::new(
        &app,
        Library::new(dir.path().into()),
        Settings::load(dir.path().join("settings.json")),
    );
    ui.present();
    wait("cards", || !cards(ui.grid.upcast_ref()).is_empty());
    pump(300);

    // Last played first, then by name; hidden games are not shown
    assert_eq!(
        names(&ui),
        ["Played", "Alpha", "The Beta", "Corrupt", "No Cover"]
    );
    // A corrupt and a missing cover are both looked up and harmless
    wait("covers", || ui.covers.stats().0 == 5);
    shot(&ui, "library");

    ui.search_bar.set_search_mode(true);
    ui.search.set_text("STUDIO");
    wait("search by developer", || names(&ui) == ["Alpha"]);
    wait("the search bar", || {
        ui.search.is_mapped() && ui.search.height() > 20
    });
    pump(300);
    shot(&ui, "search");

    // Enter in the search goes to the first result
    ui.search.emit_activate();
    wait("focus on a result", || {
        gtk::prelude::GtkWindowExt::focus(&ui.window).is_some_and(|w| w.is_ancestor(&ui.grid))
    });

    ui.search.set_text("nothing like this");
    wait("no results", || {
        ui.stack.visible_child_name().as_deref() == Some("no-results")
    });
    ui.search.set_text("");
    wait("search cleared", || ui.shown.n_items() == 5);
    ui.search_bar.set_search_mode(false);

    gtk::prelude::WidgetExt::activate_action(&ui.window, "win.sort", Some(&"z-a".to_variant()))
        .unwrap();
    assert_eq!(names(&ui).first().map(String::as_str), Some("Played"));
    assert_eq!(names(&ui).last().map(String::as_str), Some("Alpha"));
    assert_eq!(Settings::load(dir.path().join("settings.json")).sort, "z-a");

    // Enter or a click on a card: runs the game, saves the date, sorts again
    gtk::prelude::WidgetExt::activate_action(
        &ui.window,
        "win.sort",
        Some(&"last_played".to_variant()),
    )
    .unwrap();
    let position = names(&ui).iter().position(|name| name == "Alpha").unwrap();
    ui.grid
        .emit_by_name::<()>("activate", &[&(position as u32)]);
    wait("the game to run", || dir.path().join("ran").exists());
    assert_eq!(names(&ui)[0], "Alpha");
    let saved = fs::read_to_string(dir.path().join("games/alpha.json")).unwrap();
    assert!(!saved.contains("\"last_played\": 0"), "{saved}");
    pump(400);
    shot(&ui, "launched");

    for (width, columns) in [(500, 2), (700, 3), (900, 4), (1170, 5)] {
        ui.window.set_default_size(width, 795);
        wait("columns to fit", || ui.grid.max_columns() == columns);
    }

    ui.window.close();
    println!("ui: ok");
}

fn write_library(root: &Path) {
    fs::create_dir_all(root.join("games")).unwrap();
    fs::create_dir_all(root.join("covers")).unwrap();
    let ran = root.join("ran");
    for (id, name, extra) in [
        (
            "alpha",
            "Alpha",
            format!(
                r#","developer":"Studio","executable":"touch '{}'""#,
                ran.display()
            ),
        ),
        ("beta", "The Beta", r#","executable":"true""#.into()),
        ("corrupt", "Corrupt", r#","executable":"true""#.into()),
        ("none", "No Cover", r#","executable":"true""#.into()),
        (
            "played",
            "Played",
            r#","executable":"true","last_played":5"#.into(),
        ),
        (
            "hidden",
            "Hidden",
            r#","executable":"true","hidden":true"#.into(),
        ),
    ] {
        let json = format!(r#"{{"game_id":"{id}","source":"imported","name":"{name}"{extra}}}"#);
        fs::write(root.join(format!("games/{id}.json")), json).unwrap();
    }
    for (index, id) in ["alpha", "beta", "played"].into_iter().enumerate() {
        let color = [[190, 60, 60], [60, 130, 190], [70, 160, 90]][index];
        let pixels: Vec<u8> = color.iter().copied().cycle().take(200 * 300 * 3).collect();
        let bytes = gtk::glib::Bytes::from_owned(pixels);
        gdk::MemoryTexture::new(200, 300, gdk::MemoryFormat::R8g8b8, &bytes, 600)
            .save_to_tiff(root.join(format!("covers/{id}.tiff")))
            .unwrap();
    }
    fs::write(root.join("covers/corrupt.tiff"), "garbage").unwrap();
}

fn names(ui: &MainWindow) -> Vec<String> {
    ui.shown
        .iter::<gtk::glib::Object>()
        .map(|object| {
            object
                .unwrap()
                .downcast::<GameItem>()
                .unwrap()
                .game()
                .name
                .clone()
        })
        .collect()
}

fn cards(widget: &gtk::Widget) -> Vec<Card> {
    let mut found = Vec::new();
    let mut child = widget.first_child();
    while let Some(widget) = child {
        match widget.clone().downcast::<Card>() {
            Ok(card) => found.push(card),
            Err(other) => found.extend(cards(&other)),
        }
        child = widget.next_sibling();
    }
    found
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
