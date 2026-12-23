//! Lambda, a game launcher for Linux.
//!
//! `game`, `library`, `query`, `launch` and `settings` know nothing about GTK and are
//! tested without a display; `covers` and `ui` are the GTK side.

pub mod covers;
pub mod game;
pub mod launch;
pub mod library;
pub mod query;
pub mod settings;
pub mod ui;

pub const APP_ID: &str = "io.github.nergalzin.Lambda";
