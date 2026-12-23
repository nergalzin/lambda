//! Helpers to drive the real window on a virtual display.

#![allow(dead_code)]

pub mod server;

use std::time::{Duration, Instant};

use gtk::glib;

/// Run the main loop until `done`, or panic after ten seconds.
pub fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        pump(5);
    }
}

pub fn pump(milliseconds: u64) {
    let context = glib::MainContext::default();
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(milliseconds) {
        while context.iteration(false) {}
        std::thread::sleep(Duration::from_millis(1));
    }
}
