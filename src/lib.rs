//! Lambda, a game launcher for Linux.
//!
//! The logic (`game`, `library`, `query`, `launch`, `platform`, `dates`, `settings`, `import`) has no
//! widgets and is tested without a display; `artwork`, `covers` and `ui` are the GTK side.

pub mod animation;
pub mod art;
pub mod artwork;
pub mod covers;
pub mod dates;
pub mod emulators;
pub mod explain;
pub mod fonts;
pub mod game;
pub mod gamepad;
pub mod heroic_proton;
pub mod host;
pub mod import;
pub mod launch;
pub mod launch_options;
pub mod library;
pub mod online;
pub mod platform;
pub mod playtime;
pub mod proton;
pub mod proton_files;
pub mod query;
pub mod search_provider;
pub mod settings;
pub mod ui;
pub mod update;
mod vdf;

pub const APP_ID: &str = "io.github.nergalzin.Lambda";
