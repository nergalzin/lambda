//! Measures the real window with a library: `bench DATA_FOLDER`.
//! Run it on a virtual display. Prints one line of JSON.

#[path = "../tests/common/mod.rs"]
mod common;

use std::path::PathBuf;
use std::time::Instant;

use adw::prelude::*;
use common::{pump, wait};
use gtk::glib;
use lambda::import::Places;
use lambda::library::Library;
use lambda::online::Services;
use lambda::settings::Settings;
use lambda::ui::window::MainWindow;

fn main() {
    let start = Instant::now();
    let root: PathBuf = std::env::args_os().nth(1).expect("a data folder").into();
    let config = tempfile::tempdir().unwrap();

    let app = adw::Application::builder()
        .application_id("io.github.nergalzin.Lambda.Bench")
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.register(gtk::gio::Cancellable::NONE).unwrap();
    let mut settings = Settings::load(config.path().join("settings.json"));
    (settings.width, settings.height) = (1024, 768);
    let ui = MainWindow::new(
        &app,
        Library::new(root),
        settings,
        Places::current(),
        Services::real(),
    );
    ui.present();
    let ready = std::rc::Rc::new(std::cell::Cell::new(false));
    glib::idle_add_local_once(glib::clone!(
        #[strong]
        ready,
        move || ready.set(true)
    ));
    let context = glib::MainContext::default();
    while !ready.get() {
        context.iteration(true);
    }
    let ready_ms = start.elapsed().as_secs_f64() * 1000.0;

    // Settled: no new cover for a while
    let mut last = (usize::MAX, Instant::now());
    let mut covers_ms = ready_ms;
    wait("covers", || {
        let count = ui.covers.stats().0;
        if count != last.0 {
            last = (count, Instant::now());
            covers_ms = start.elapsed().as_secs_f64() * 1000.0;
        }
        count > 0 && last.1.elapsed().as_millis() > 500
    });
    let memory = resident_mb();

    let games = ui.shelf.shown.n_items();
    // The entry reports the new text from the main loop: wait for the result
    let search = Instant::now();
    ui.shelf.search.set_text("99");
    while ui.shelf.shown.n_items() == games && search.elapsed().as_secs() < 5 {
        context.iteration(false);
    }
    assert_ne!(ui.shelf.shown.n_items(), games, "the search did nothing");
    let search_ms = search.elapsed().as_secs_f64() * 1000.0;
    pump(100);
    ui.shelf.search.set_text("");
    pump(100);
    let sort = Instant::now();
    WidgetExt::activate_action(&ui.window, "win.sort", Some(&"a-z".to_variant())).unwrap();
    let sort_ms = sort.elapsed().as_secs_f64() * 1000.0;

    println!(
        r#"{{"games": {games}, "ready_ms": {ready_ms:.0}, "covers_ms": {covers_ms:.0}, "covers": {}, "rss_mb": {memory:.0}, "search_ms": {search_ms:.2}, "sort_ms": {sort_ms:.2}}}"#,
        ui.covers.stats().0,
    );
}

fn resident_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS"))
        .unwrap();
    line.split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<f64>()
        .unwrap()
        / 1024.0
}
