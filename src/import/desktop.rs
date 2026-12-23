//! Games with a desktop entry: installed by the system, by hand, or as a Flatpak.

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use gtk::glib;

use super::not_games::is_not_a_game_entry;
use super::{Image, ImportSettings, Places, Scan, quote};
use crate::emulators;
use crate::game::Game;
use crate::host;

struct Entry {
    /// The name of the file, without `.desktop`.
    id: String,
    path: PathBuf,
    file: glib::KeyFile,
}

impl Entry {
    fn text(&self, key: &str) -> Option<String> {
        self.file
            .string("Desktop Entry", key)
            .ok()
            .map(String::from)
    }

    fn is(&self, key: &str) -> bool {
        self.file.boolean("Desktop Entry", key).unwrap_or(false)
    }

    /// The categories, if one of them is "Game".
    fn game_categories(&self) -> Option<Vec<String>> {
        let categories = self.file.string_list("Desktop Entry", "Categories").ok()?;
        let categories: Vec<String> = categories.iter().map(|c| c.to_string()).collect();
        categories
            .iter()
            .any(|category| category == "Game")
            .then_some(categories)
    }
}

/// The desktop entries of a folder, or `None` if the folder can't be read.
fn entries_of(folder: &Path) -> Option<Vec<Entry>> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    let read = |path: PathBuf| {
        let id = path
            .file_name()?
            .to_str()?
            .strip_suffix(".desktop")?
            .to_owned();
        let file = glib::KeyFile::new();
        file.load_from_file(&path, glib::KeyFileFlags::NONE).ok()?;
        Some(Entry { id, path, file })
    };
    Some(paths.into_iter().filter_map(read).collect())
}

pub fn entries(places: &Places, now: i64, scan: &mut Scan) {
    let folders: Vec<&PathBuf> = std::iter::once(&places.data)
        .chain(&places.system_data)
        .collect();
    let icons: Vec<PathBuf> = folders
        .iter()
        .flat_map(|folder| [folder.join("icons"), folder.join("pixmaps")])
        .collect();
    let mut seen = HashSet::new();
    for folder in &folders {
        // Flatpaks have a source of their own
        if folder.ends_with("exports/share") {
            continue;
        }
        for entry in entries_of(&folder.join("applications")).unwrap_or_default() {
            // The one of the user goes first and hides the one of the system
            if seen.insert(entry.id.clone())
                && let Some((game, image)) = game_of(&entry, places, &icons, now)
            {
                scan.add(game, image);
            }
        }
    }
    scan.complete.push("desktop".into());
}

fn game_of(
    entry: &Entry,
    places: &Places,
    icons: &[PathBuf],
    now: i64,
) -> Option<(Game, Option<Image>)> {
    let categories = entry.game_categories()?;
    let (name, command) = (entry.text("Name")?, entry.text("Exec")?);
    let program_is_there = entry
        .text("TryExec")
        .is_none_or(|program| is_program(&program, places));
    // Lutris, Steam, Heroic and Bottles make entries for games that are imported from them
    let elsewhere = entry.id.starts_with("net.lutris.")
        || ["steam://rungameid/", "heroic://launch/", "bottles-cli "]
            .iter()
            .any(|launcher| command.contains(launcher));
    if elsewhere
        || !program_is_there
        || entry.is("NoDisplay")
        || entry.is("Hidden")
        || is_not_a_game_entry(&entry.id, &name, &command, &categories)
    {
        return None;
    }
    let launch = format!(
        "gio launch {}",
        quote(&host::outside(&entry.path).to_string_lossy())
    );
    let mut game = Game::new(
        format!("desktop_{}", entry.id),
        "desktop",
        &name,
        launch,
        now,
    );
    if let Some(emulator) = emulators::detect(&command) {
        game.emulator = Some(emulator.id.into());
        game.console = Some(emulator.console.into());
    }
    let image = entry
        .text("Icon")
        .and_then(|icon| find_icon(&icon, icons))
        .map(Image::Icon);
    Some((game, image))
}

fn is_program(name: &str, places: &Places) -> bool {
    let is_executable = |path: PathBuf| {
        fs::metadata(path)
            .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
    };
    if name.contains('/') {
        return is_executable(host::inside(Path::new(name)));
    }
    places
        .programs
        .iter()
        .any(|folder| is_executable(folder.join(name)))
}

pub fn flatpak(settings: &ImportSettings, places: &Places, now: i64, scan: &mut Scan) {
    const LAUNCHERS: [&str; 6] = [
        "com.valvesoftware.Steam",
        "net.lutris.Lutris",
        "com.heroicgameslauncher.hgl",
        "com.usebottles.Bottles",
        "io.itch.itch",
        "org.libretro.RetroArch",
    ];
    let installations = [places.data.join("flatpak"), places.system_flatpak.clone()];
    let mut whole = false;
    for installation in installations {
        let share = installation.join("exports/share");
        let applications = share.join("applications");
        if !applications.exists() {
            continue;
        }
        let Some(entries) = entries_of(&applications) else {
            scan.problem(
                "Flatpak",
                format_args!("can't read {}", applications.display()),
            );
            whole = false;
            break;
        };
        whole = true;
        for entry in entries {
            let (Some(categories), Some(id), Some(name)) = (
                entry.game_categories(),
                entry.text("X-Flatpak"),
                entry.text("Name"),
            ) else {
                continue;
            };
            // An app can export other entries, like one per tool
            if id != entry.id || is_this_app(&id) {
                continue;
            }
            let command = format!("flatpak run {}", quote(&id));
            if !settings.flatpak_launchers
                && (LAUNCHERS.contains(&id.as_str())
                    || is_not_a_game_entry(&id, &name, &command, &categories))
            {
                continue;
            }
            let icon = entry
                .text("Icon")
                .and_then(|icon| find_icon(&icon, &[share.join("icons")]));
            let game = Game::new(format!("flatpak_{id}"), "flatpak", &name, command, now);
            scan.add_unfiltered(game, icon.map(Image::Icon));
        }
    }
    if whole {
        scan.complete.push("flatpak".into());
    }
}

/// This app and the ones it comes from, by any id they have been published with.
fn is_this_app(id: &str) -> bool {
    [
        "io.github.nergalzin.",
        "page.kramo.Cartridges",
        "hu.kramo.Cartridges",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix))
}

/// The biggest version of an icon. GTK can look icons up, but only in the main thread.
fn find_icon(icon: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    if icon.contains('/') {
        return Some(host::inside(Path::new(icon))).filter(|path| path.is_file());
    }
    const SIZES: [&str; 11] = [
        "1024x1024",
        "512x512",
        "scalable",
        "256x256",
        "192x192",
        "128x128",
        "96x96",
        "72x72",
        "64x64",
        "48x48",
        "32x32",
    ];
    let themed = SIZES.iter().flat_map(|size| {
        folders
            .iter()
            .map(move |folder| folder.join("hicolor").join(size).join("apps"))
    });
    // Some names have an extension already
    let names = ["png", "svg", "xpm"].map(|extension| format!("{icon}.{extension}"));
    themed
        .chain(folders.iter().cloned())
        .flat_map(|folder| {
            names
                .iter()
                .map(move |name| folder.join(name))
                .collect::<Vec<_>>()
        })
        .chain(folders.iter().map(|folder| folder.join(icon)))
        .find(|path| path.is_file())
}
