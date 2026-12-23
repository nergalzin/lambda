//! The launchers whose library is one file.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gtk::glib;
use rusqlite::{Connection, Row};
use serde::Deserialize;
use serde_json::Value;

use super::{Image, Reader, Scan, quote, read_json};
use crate::game::Game;

pub const FAUGUS_FLATPAK: &str = "io.github.Faugus.faugus-launcher";

// Lutris

pub fn lutris(reader: &Reader, scan: &mut Scan) {
    let covers = reader.root.join("coverart");
    let query = "
        SELECT games.id, games.name, games.slug, games.runner,
               COALESCE(MAX(categories.name = '.hidden'), 0)
        FROM games
        LEFT JOIN games_categories ON games_categories.game_id = games.id
        LEFT JOIN categories ON games_categories.category_id = categories.id
        WHERE games.name IS NOT NULL AND games.slug IS NOT NULL
              AND games.runner IS NOT NULL AND games.configPath IS NOT NULL AND games.installed
        GROUP BY games.id";
    let result = for_each_row(&reader.root.join("pga.db"), query, |row| {
        let (id, name): (i64, String) = (row.get(0)?, row.get(1)?);
        let (slug, runner): (String, String) = (row.get(2)?, row.get(3)?);
        let game_id = format!("lutris_{runner}_{id}");
        let wanted = match runner.as_str() {
            "steam" => reader.settings.lutris_steam,
            "flatpak" => reader.settings.lutris_flatpak,
            _ => true,
        };
        if !wanted {
            scan.present.insert(game_id);
            return Ok(());
        }
        let command = format!("xdg-open lutris:rungameid/{id}");
        let mut game = Game::new(
            game_id,
            &format!("lutris_{runner}"),
            &name,
            command,
            reader.now,
        );
        game.hidden = row.get(4)?;
        scan.add(game, Image::cover(covers.join(format!("{slug}.jpg"))));
        Ok(())
    });
    finish(scan, "lutris", "Lutris", result);
}

// itch

pub fn itch(reader: &Reader, scan: &mut Scan) {
    let query = "SELECT games.id, games.title, caves.id FROM caves
                 INNER JOIN games ON caves.game_id = games.id";
    let result = for_each_row(&reader.root.join("db/butler.db"), query, |row| {
        let (id, title, cave): (i64, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let command = format!("xdg-open {}", quote(&format!("itch://caves/{cave}/launch")));
        scan.add(
            Game::new(format!("itch_{id}"), "itch", &title, command, reader.now),
            None,
        );
        Ok(())
    });
    finish(scan, "itch", "itch", result);
}

fn finish(scan: &mut Scan, source: &str, name: &str, result: Result<bool, String>) {
    match result {
        Ok(true) => scan.complete.push(source.into()),
        Ok(false) => {}
        Err(error) => scan.problem(name, error),
    }
}

/// Run a query on a copy of a database, because its launcher may be using it.
/// Returns whether every row could be used.
pub(crate) fn for_each_row(
    database: &Path,
    query: &str,
    mut use_row: impl FnMut(&Row) -> rusqlite::Result<()>,
) -> Result<bool, String> {
    let copy = tempfile::tempdir().map_err(|error| error.to_string())?;
    let name = database.file_name().unwrap_or_default();
    // With its journal, where the last changes may still be
    for suffix in ["", "-wal", "-journal"] {
        let mut file = name.to_owned();
        file.push(suffix);
        let source = database.with_file_name(&file);
        if source.exists() {
            fs::copy(&source, copy.path().join(&file)).map_err(|error| error.to_string())?;
        }
    }
    let mut run = || {
        let connection = Connection::open(copy.path().join(name))?;
        let mut statement = connection.prepare(query)?;
        let mut rows = statement.query([])?;
        let mut whole = true;
        while let Some(row) = rows.next()? {
            if let Err(error) = use_row(row) {
                eprintln!("{}: {error}", database.display());
                whole = false;
            }
        }
        Ok(whole)
    };
    run().map_err(|error: rusqlite::Error| format!("{}: {error}", database.display()))
}

// Faugus

pub fn faugus(reader: &Reader, scan: &mut Scan) {
    let entries = match read_json(&reader.root.join("games.json")) {
        Ok(Value::Array(entries)) => entries,
        Ok(_) => return scan.problem("Faugus", "games.json is not a list of games"),
        Err(error) => return scan.problem("Faugus", error),
    };
    let mut whole = true;
    for entry in &entries {
        let text = |key| {
            entry
                .get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        };
        let (Some(id), Some(title)) = (text("gameid"), text("title")) else {
            whole = false;
            continue;
        };
        let launcher = if reader.is_flatpak() {
            format!("flatpak run --command=/app/bin/faugus-launcher {FAUGUS_FLATPAK}")
        } else {
            "faugus-launcher".into()
        };
        let command = format!("{launcher} --game {}", quote(id));
        let mut game = Game::new(format!("faugus_{id}"), "faugus", title, command, reader.now);
        game.hidden = entry
            .get("hidden")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        game.last_played = text("last_played").and_then(local_date).unwrap_or(0);
        let image = |folder: &str| reader.root.join(folder).join(format!("{id}.png"));
        let icon = || {
            Some(image("icons"))
                .filter(|path| path.is_file())
                .map(Image::Icon)
        };
        scan.add(game, Image::cover(image("covers")).or_else(icon));
    }
    if whole {
        scan.complete.push("faugus".into());
    }
}

/// The time of an ISO date, which is a local one unless it says otherwise.
fn local_date(text: &str) -> Option<i64> {
    let date = glib::DateTime::from_iso8601(text, Some(&glib::TimeZone::local())).ok()?;
    Some(date.to_unix())
}

// Bottles

#[derive(Deserialize)]
struct BottlesEntry {
    id: String,
    name: String,
    bottle: Bottle,
    #[serde(default)]
    thumbnail: Option<String>,
}

#[derive(Deserialize)]
struct Bottle {
    name: String,
    path: String,
}

pub fn bottles(reader: &Reader, scan: &mut Scan) {
    let read = |name| {
        let text = fs::read_to_string(reader.root.join(name)).map_err(|error| error.to_string())?;
        serde_norway::from_str::<serde_norway::Value>(&text).map_err(|error| error.to_string())
    };
    let library = match read("library.yml") {
        Ok(library) => library,
        Err(error) => return scan.problem("Bottles", format_args!("library.yml: {error}")),
    };
    let entries = match library {
        serde_norway::Value::Mapping(entries) => entries,
        // An empty library
        serde_norway::Value::Null => Default::default(),
        _ => return scan.problem("Bottles", "library.yml is not a list of games"),
    };
    let folder = read("data.yml")
        .ok()
        .and_then(|data| Some(PathBuf::from(data.get("custom_bottles_path")?.as_str()?)))
        .unwrap_or_else(|| reader.root.join("bottles"));

    let mut whole = true;
    for (_, entry) in entries {
        let Ok(entry) = serde_norway::from_value::<BottlesEntry>(entry) else {
            whole = false;
            continue;
        };
        let address = format!("bottles:run/{}/{}", entry.bottle.name, entry.name);
        let command = format!("xdg-open {}", quote(&address));
        let id = format!("bottles_{}", entry.id);
        // "grid:name.png"
        let image = entry
            .thumbnail
            .as_deref()
            .and_then(|name| name.split(':').nth(1))
            .and_then(|name| {
                Image::cover(folder.join(&entry.bottle.path).join("grids").join(name))
            });
        scan.add(
            Game::new(id, "bottles", &entry.name, command, reader.now),
            image,
        );
    }
    if whole {
        scan.complete.push("bottles".into());
    }
}

// Legendary

pub fn legendary(reader: &Reader, scan: &mut Scan) {
    let games = match read_json(&reader.root.join("installed.json")) {
        Ok(Value::Object(games)) => games,
        Ok(_) => return scan.problem("Legendary", "installed.json is not a list of games"),
        Err(error) => return scan.problem("Legendary", error),
    };
    let mut whole = true;
    for entry in games.values() {
        let text = |key| entry.get(key).and_then(Value::as_str);
        if entry.get("is_dlc").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let (Some(id), Some(title)) = (text("app_name"), text("title")) else {
            whole = false;
            continue;
        };
        let command = format!("legendary launch {}", quote(id));
        let id = format!("legendary_{id}");
        let mut game = Game::new(id, "legendary", title, command, reader.now);
        if game.has_safe_id() {
            let name = game.game_id.trim_start_matches("legendary_");
            let metadata = read_json(&reader.root.join(format!("metadata/{name}.json"))).ok();
            game.developer = metadata
                .as_ref()
                .and_then(|metadata| metadata.pointer("/metadata/developer")?.as_str())
                .map(str::to_owned);
        }
        scan.add(game, None);
    }
    if whole {
        scan.complete.push("legendary".into());
    }
}

// RetroArch

pub fn retroarch(reader: &Reader, scan: &mut Scan) {
    let config = match fs::read(reader.root.join("retroarch.cfg")) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(error) => return scan.problem("RetroArch", format_args!("retroarch.cfg: {error}")),
    };
    let folder = |key: &str, default: &str| {
        let value = config.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches('"'))
        });
        match value {
            None | Some("" | "default") => reader.root.join(default),
            Some(path) => {
                if let Some(rest) = path.strip_prefix(':') {
                    // Relative to the folder of RetroArch
                    reader.root.join(rest.trim_start_matches('/'))
                } else if let Some(rest) = path.strip_prefix("~/") {
                    reader.places.home.join(rest)
                } else {
                    PathBuf::from(path)
                }
            }
        }
    };
    let playlists = folder("playlist_directory", "playlists");
    let thumbnails = folder("thumbnails_directory", "thumbnails");
    let entries = match fs::read_dir(&playlists) {
        Ok(entries) => entries,
        Err(error) => {
            return scan.problem(
                "RetroArch",
                format_args!("{}: {error}", playlists.display()),
            );
        }
    };

    let launcher = if reader.is_flatpak() {
        "flatpak run org.libretro.RetroArch"
    } else {
        "retroarch"
    };
    let mut whole = true;
    let mut without_core = BTreeSet::new();
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|extension| extension != "lpl") {
            continue;
        }
        let playlist = match read_json(&path) {
            Ok(playlist) => playlist,
            Err(error) => {
                whole = false;
                scan.problem("RetroArch", error);
                continue;
            }
        };
        let console = path.file_stem().unwrap_or_default().to_string_lossy();
        let core = |value: &Value, key: &str| {
            let core = value.get(key)?.as_str()?;
            (!matches!(core, "" | "DETECT")).then(|| core.to_owned())
        };
        for item in playlist
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let text = |key| item.get(key).and_then(Value::as_str);
            let (Some(rom), Some(label)) = (text("path"), text("label")) else {
                whole = false;
                continue;
            };
            let Some(hash) = glib::compute_checksum_for_string(glib::ChecksumType::Md5, rom) else {
                continue;
            };
            let id = format!("retroarch_{hash}");
            // The core of the game, or the one of its playlist
            let Some(core) =
                core(item, "core_path").or_else(|| core(&playlist, "default_core_path"))
            else {
                without_core.insert(console.clone().into_owned());
                scan.present.insert(id);
                continue;
            };
            let command = format!("{launcher} -L {} {}", quote(&core), quote(rom));
            let picture = label.replace(['&', '*', '/', ':', '`', '<', '>', '?', '\\', '|'], "_");
            let image = thumbnails
                .join(&*console)
                .join("Named_Boxarts")
                .join(format!("{picture}.png"));
            let game = Game::new(id, "retroarch", label, command, reader.now);
            scan.add(game, Image::cover(image));
        }
    }
    if !without_core.is_empty() {
        let names = without_core.into_iter().collect::<Vec<_>>().join(", ");
        scan.problem(
            "RetroArch",
            format_args!(
                "these playlists have no default core, so their games were skipped: {names}"
            ),
        );
    }
    if whole {
        scan.complete.push("retroarch".into());
    }
}
