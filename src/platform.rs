//! Where a game came from, and how to open that app.
//!
//! A game has a `source` such as "steam", "heroic_gog" or "lutris_wine". The platform is what
//! the player knows it by (Epic, GOG...); the client is the app that installed it (Heroic).

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::emulators;
use crate::game::Game;

#[derive(Debug, PartialEq)]
pub struct Client {
    pub name: &'static str,
    pub command: &'static str,
    pub flatpak: &'static str,
}

#[derive(Debug, PartialEq)]
pub enum Icon {
    Named(&'static str),
    Resource(String),
}

/// What the cover of a game shows about where it comes from.
#[derive(Debug, PartialEq)]
pub struct Badge {
    pub icon: Icon,
    /// The app the badge opens.
    pub client: &'static Client,
}

const fn client(name: &'static str, command: &'static str, flatpak: &'static str) -> Client {
    Client {
        name,
        command,
        flatpak,
    }
}

static STEAM: Client = client("Steam", "steam", "com.valvesoftware.Steam");
static LUTRIS: Client = client("Lutris", "lutris", "net.lutris.Lutris");
static HEROIC: Client = client("Heroic", "heroic", "com.heroicgameslauncher.hgl");
static FAUGUS: Client = client(
    "Faugus",
    "faugus-launcher",
    "io.github.Faugus.faugus-launcher",
);
static BOTTLES: Client = client("Bottles", "bottles", "com.usebottles.bottles");
static ITCH: Client = client("itch", "itch", "io.itch.itch");
static RETROARCH: Client = client("RetroArch", "retroarch", "org.libretro.RetroArch");

/// The part of the source that groups games: "heroic" for "heroic_gog".
pub fn base_source(source: &str) -> &str {
    source.split('_').next().unwrap_or(source)
}

pub fn source_name(base: &str) -> &str {
    match base {
        "imported" => "Added",
        "steam" => "Steam",
        "lutris" => "Lutris",
        "faugus" => "Faugus",
        "heroic" => "Heroic",
        "bottles" => "Bottles",
        "flatpak" => "Flatpak",
        "desktop" => "Desktop Entries",
        "itch" => "itch",
        "legendary" => "Legendary",
        "retroarch" => "RetroArch",
        other => other,
    }
}

pub fn source_icon(base: &str) -> String {
    match base {
        "imported" => "list-add-symbolic".into(),
        "steam" | "lutris" | "faugus" | "heroic" | "bottles" | "flatpak" | "itch" | "legendary"
        | "retroarch" => format!("{base}-source-symbolic"),
        "desktop" => "user-desktop-symbolic".into(),
        _ => "applications-games-symbolic".into(),
    }
}

/// The badge of a game: the console of its emulator, or its store. `None` when there is no
/// app with a window to open.
pub fn badge(game: &Game) -> Option<Badge> {
    if let Some(emulator) = game.emulator.as_deref().and_then(emulators::by_id) {
        let icon = game.console.as_deref().and_then(emulators::console_icon);
        return Some(Badge {
            icon: icon.map_or(Icon::Named("applications-games-symbolic"), Icon::Resource),
            client: &emulator.client,
        });
    }
    let (icon, client) = match game.source.split_once('_').unwrap_or((&game.source, "")) {
        ("steam", _) => ("steam-source-symbolic", &STEAM),
        ("lutris", _) => ("lutris-source-symbolic", &LUTRIS),
        ("faugus", _) => ("faugus-source-symbolic", &FAUGUS),
        ("bottles", _) => ("bottles-source-symbolic", &BOTTLES),
        ("itch", _) => ("itch-source-symbolic", &ITCH),
        ("retroarch", _) => ("retroarch-source-symbolic", &RETROARCH),
        ("heroic", "epic" | "legendary") => ("epic-source-symbolic", &HEROIC),
        ("heroic", "gog") => ("gog-source-symbolic", &HEROIC),
        ("heroic", "amazon" | "nile") => ("amazon-source-symbolic", &HEROIC),
        ("heroic", _) => ("heroic-source-symbolic", &HEROIC),
        _ => return None,
    };
    Some(Badge {
        icon: Icon::Named(icon),
        client,
    })
}

/// The command that opens the app a game came from (for Steam, on the page of the game).
pub fn client_command(game: &Game) -> Option<String> {
    let client = badge(game)?.client;
    if client == &STEAM
        && let Some(id) = game.game_id.strip_prefix("steam_")
        && !id.is_empty()
        && id.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Some(format!("xdg-open steam://nav/games/details/{id}"));
    }
    let flatpak_folders = [
        glib::home_dir().join(".local/share/flatpak/app"),
        PathBuf::from("/var/lib/flatpak/app"),
    ];
    let native = std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| folder.join(client.command).is_file())
    });
    Some(command_for(client, native, &flatpak_folders))
}

fn command_for(client: &Client, native: bool, flatpak_folders: &[impl AsRef<Path>]) -> String {
    let flatpak = flatpak_folders
        .iter()
        .any(|folder| folder.as_ref().join(client.flatpak).is_dir());
    if flatpak && !native {
        return format!("flatpak run {}", client.flatpak);
    }
    client.command.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flatpak_is_used_only_when_it_is_the_one_installed() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(command_for(&HEROIC, false, &[folder.path()]), "heroic");
        std::fs::create_dir(folder.path().join(HEROIC.flatpak)).unwrap();
        assert_eq!(command_for(&HEROIC, true, &[folder.path()]), "heroic");
        assert_eq!(
            command_for(&HEROIC, false, &[folder.path()]),
            "flatpak run com.heroicgameslauncher.hgl"
        );
    }
}
