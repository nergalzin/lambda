//! Heroic: a library file per store, and another one with what is installed.

use std::collections::HashSet;
use std::path::PathBuf;

use gtk::glib;
use serde_json::Value;

use super::{Image, Reader, Scan, quote, read_json};
use crate::game::Game;

type ReadIds = fn(&Value) -> Option<Vec<&str>>;

struct Store {
    service: &'static str,
    enabled: bool,
    library: &'static str,
    /// The key of the list of games.
    list: &'static str,
    /// Heroic asks for the images with this at the end of their address.
    image_parameters: &'static str,
    /// The file with what is installed, and how to get the ids from it.
    installed: Option<(PathBuf, ReadIds)>,
}

pub fn read(reader: &Reader, scan: &mut Scan) {
    let root = reader.root;
    let hidden = hidden_games(reader);
    let settings = reader.settings;
    let stores = [
        Store {
            service: "sideload",
            enabled: settings.heroic_sideload,
            library: "sideload_apps/library.json",
            list: "games",
            image_parameters: "",
            installed: None,
        },
        Store {
            service: "epic",
            enabled: settings.heroic_epic,
            library: "store_cache/legendary_library.json",
            list: "library",
            image_parameters: "?h=400&resize=1&w=300",
            installed: Some((epic_installed(reader), |value| {
                Some(value.as_object()?.keys().map(String::as_str).collect())
            })),
        },
        Store {
            service: "gog",
            enabled: settings.heroic_gog,
            library: "store_cache/gog_library.json",
            list: "games",
            image_parameters: "",
            installed: Some((root.join("gog_store/installed.json"), |value| {
                ids(value.get("installed")?, "appName")
            })),
        },
        Store {
            service: "amazon",
            enabled: settings.heroic_amazon,
            library: "store_cache/nile_library.json",
            list: "library",
            image_parameters: "",
            installed: Some((root.join("nile_config/nile/installed.json"), |value| {
                ids(value, "id")
            })),
        },
    ];
    for store in stores {
        // A store the user never opened has no files
        if store.enabled && root.join(store.library).is_file() {
            match read_store(reader, &store, &hidden, scan) {
                Ok(true) => scan.complete.push(format!("heroic_{}", store.service)),
                Ok(false) => {}
                Err(error) => scan.problem("Heroic", error),
            }
        }
    }
}

/// Whether every entry could be read.
fn read_store(
    reader: &Reader,
    store: &Store,
    hidden: &HashSet<String>,
    scan: &mut Scan,
) -> Result<bool, String> {
    let library = read_json(&reader.root.join(store.library))?;
    let entries = match library.get(store.list) {
        Some(Value::Array(entries)) => entries,
        // What Heroic writes for a store without an account
        None => return Ok(false),
        Some(_) => return Err(format!("{} has no list of games", store.library)),
    };
    let installed = match &store.installed {
        None => None,
        // Nothing was ever installed from this store
        Some((path, _)) if !path.exists() => Some(HashSet::new()),
        Some((path, ids)) => {
            let value = read_json(path)?;
            let ids = ids(&value).ok_or_else(|| format!("{} is not valid", path.display()))?;
            Some(ids.into_iter().map(str::to_owned).collect())
        }
    };

    let source = format!("heroic_{}", store.service);
    let mut whole = true;
    for entry in entries {
        let text = |key| entry.get(key).and_then(Value::as_str);
        let (Some(id), Some(title)) = (text("app_name"), text("title")) else {
            whole = false;
            continue;
        };
        if installed
            .as_ref()
            .is_some_and(|installed: &HashSet<String>| !installed.contains(id))
        {
            continue;
        }
        let Some(runner) = text("runner") else {
            whole = false;
            continue;
        };
        let command = format!(
            "xdg-open {}",
            quote(&format!("heroic://launch/{runner}/{id}"))
        );
        let mut game = Game::new(
            format!("{source}_{id}"),
            &source,
            title,
            command,
            reader.now,
        );
        game.developer = text("developer")
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        game.hidden = hidden.contains(id);
        let image = text("art_square").and_then(|address| {
            // The name of the file is the hash of the address it came from
            let address = format!("{address}{}", store.image_parameters);
            let name = glib::compute_checksum_for_string(glib::ChecksumType::Sha256, &address)?;
            Image::cover(reader.root.join("images-cache").join(name.as_str()))
        });
        scan.add(game, image);
    }
    Ok(whole)
}

fn epic_installed(reader: &Reader) -> PathBuf {
    let own = reader.root.join("legendaryConfig");
    // Heroic 2.8 and older shared the files of Legendary
    let folder = if own.is_dir() {
        own
    } else if reader.is_flatpak() {
        reader
            .places
            .flatpak_app("com.heroicgameslauncher.hgl")
            .join("config")
    } else {
        reader.places.config.clone()
    };
    folder.join("legendary/installed.json")
}

fn ids<'a>(list: &'a Value, key: &str) -> Option<Vec<&'a str>> {
    Some(
        list.as_array()?
            .iter()
            .filter_map(|entry| entry.get(key)?.as_str())
            .collect(),
    )
}

fn hidden_games(reader: &Reader) -> HashSet<String> {
    read_json(&reader.root.join("store/config.json"))
        .ok()
        .and_then(|store| {
            let hidden = ids(store.pointer("/games/hidden")?, "appName")?;
            Some(hidden.into_iter().map(str::to_owned).collect())
        })
        .unwrap_or_default()
}
