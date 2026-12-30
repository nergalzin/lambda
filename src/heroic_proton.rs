//! The version of Proton or Wine each game of Heroic uses: a file per game, in `GamesConfig`.
//!
//! Heroic keeps what it read and writes it again: as with Steam, only while it is closed.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use gtk::glib;
use serde_json::{Value, json};

use crate::game::Game;
use crate::host;
use crate::proton::{Origin, Tool, natural};
use crate::vdf;

const KEY: &str = "wineVersion";

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub name: String,
    /// The program Heroic starts, with the path it has for Heroic
    pub bin: PathBuf,
    is_proton: bool,
}

/// How Heroic calls a game of the library.
pub fn heroic_id(game: &Game) -> Option<&str> {
    let service = game.source.strip_prefix("heroic_")?;
    let id = game.game_id.strip_prefix("heroic_")?;
    let id = id.strip_prefix(service)?.strip_prefix('_')?;
    // It names a file
    (!id.is_empty() && !id.starts_with('.') && !id.contains('/')).then_some(id)
}

pub fn is_running() -> bool {
    // Its window is Electron with the app as an argument. The brackets are for the pattern not to
    // find itself
    let pattern = r"(^|/)heroi[c](\.bin)?( |$)|heroic-games-launche[r]/app";
    let status = host::command("pgrep", &glib::home_dir())
        .args(["-f", pattern])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    !status.is_ok_and(|status| status.code() == Some(1))
}

/// The versions its games can use: its own, and the ones of Steam, where it also looks.
pub fn installed(root: &Path, steam: &[Tool]) -> Vec<Version> {
    let settings = read_json(&root.join("config.json")).unwrap_or_default();
    let with_valve = settings["defaultSettings"]["showValveProton"] == true;
    let is_flatpak = root.components().any(|part| part.as_os_str() == ".var");
    let mut versions: Vec<_> = steam
        .iter()
        .filter(|tool| match tool.origin {
            Origin::User => true,
            // Not seen from inside of a Flatpak
            Origin::System => !is_flatpak,
            Origin::Valve => with_valve,
        })
        .filter_map(|tool| version(tool.folder.as_deref()?, true))
        .collect();
    for (kind, is_proton) in [("proton", true), ("wine", false)] {
        let entries = fs::read_dir(root.join("tools").join(kind));
        let entries = entries.into_iter().flatten().flatten();
        versions.extend(entries.filter_map(|entry| version(&entry.path(), is_proton)));
    }
    versions.sort_by(|a, b| natural(&b.name, &a.name));
    versions
}

fn version(folder: &Path, is_proton: bool) -> Option<Version> {
    let bin = folder.join(if is_proton { "proton" } else { "bin/wine" });
    bin.is_file().then_some(())?;
    let bin = host::outside(&bin);
    Some(Version {
        name: folder.file_name()?.to_str()?.to_owned(),
        bin,
        is_proton,
    })
}

/// What the games without a choice use.
pub fn default(root: &Path) -> Option<Version> {
    let settings = read_json(&root.join("config.json")).ok()?;
    parse(&settings["defaultSettings"][KEY])
}

/// What was chosen for each game, also for the ones that are not installed anymore.
pub fn choices(root: &Path) -> HashMap<String, Version> {
    let entries = fs::read_dir(root.join("GamesConfig"));
    let entries = entries.into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()? == "json").then_some(())?;
            let id = path.file_stem()?.to_str()?.to_owned();
            let version = parse(&read_json(&path).ok()?[&id][KEY])?;
            Some((id, version))
        })
        .collect()
}

fn parse(value: &Value) -> Option<Version> {
    Some(Version {
        name: value["name"].as_str()?.to_owned(),
        bin: value["bin"].as_str()?.into(),
        is_proton: value["type"] == "proton",
    })
}

impl Version {
    pub fn exists(&self) -> bool {
        host::inside(&self.bin).is_file()
    }

    /// The folder of Steam has more than one path.
    pub fn is_same(&self, other: &Self) -> bool {
        self.bin == other.bin || real(&self.bin) == real(&other.bin)
    }

    pub fn is_in(&self, folder: &Path) -> bool {
        real(&self.bin).starts_with(real(folder))
    }

    fn value(&self) -> Value {
        let bin = self.bin.to_string_lossy();
        if self.is_proton {
            return json!({"bin": bin, "name": self.name, "type": "proton"});
        }
        let folder = self.bin.ancestors().nth(2).unwrap_or(Path::new(""));
        let library = |name: &str| {
            let path = folder.join(name);
            let path = host::inside(&path)
                .is_dir()
                .then(|| path.to_string_lossy().into_owned());
            path.unwrap_or_default()
        };
        json!({
            "bin": bin, "name": self.name, "type": "wine",
            "lib": library("lib64"), "lib32": library("lib"),
            "wineserver": self.bin.with_file_name("wineserver").to_string_lossy(),
        })
    }
}

fn real(path: &Path) -> PathBuf {
    let path = host::inside(path);
    fs::canonicalize(&path).unwrap_or(path)
}

/// Games made for Linux, and the ones of the browser, do not use any.
pub fn is_for_windows(root: &Path, id: &str) -> bool {
    let read = |path: &str| read_json(&root.join(path)).unwrap_or_default();
    let gog = read("gog_store/installed.json");
    let side = read("sideload_apps/library.json");
    let epic = read("legendaryConfig/legendary/installed.json");
    let find = |list: &Value, key: &str| {
        let games = list.as_array()?;
        games.iter().find(|game| game[key] == id).cloned()
    };
    let platform = find(&gog["installed"], "appName")
        .map(|game| game["platform"].clone())
        .or_else(|| Some(find(&side["games"], "app_name")?["install"]["platform"].clone()))
        .unwrap_or_else(|| epic[id]["platform"].clone());
    let platform = platform.as_str().unwrap_or("windows").to_lowercase();
    !["linux", "browser"].contains(&platform.as_str())
}

/// Without a version, the game uses the default of Heroic. Returns what there was.
pub fn write(root: &Path, id: &str, version: Option<&Version>) -> io::Result<Option<Value>> {
    restore(root, id, version.map(Version::value))
}

/// Put back what `write` returned.
pub fn restore(root: &Path, id: &str, value: Option<Value>) -> io::Result<Option<Value>> {
    let path = root.join("GamesConfig").join(format!("{id}.json"));
    let is_new = !path.exists();
    if is_new && value.is_none() {
        return Ok(None);
    }
    let mut file = if is_new {
        json!({"version": "v0", "explicit": true})
    } else {
        read_json(&path)?
    };
    let unknown = || io::Error::other("the settings of Heroic are not as expected");
    let games = file.as_object_mut().ok_or_else(unknown)?;
    let game = games.entry(id).or_insert_with(|| json!({}));
    let game = game.as_object_mut().ok_or_else(unknown)?;
    let old = match value {
        Some(value) => game.insert(KEY.into(), value),
        None => game.remove(KEY),
    };
    let new = serde_json::to_vec_pretty(&file)?;
    if is_new {
        fs::create_dir_all(root.join("GamesConfig"))?;
        fs::write(path, new)?;
    } else {
        vdf::replace(&fs::canonicalize(path)?, &new)?;
    }
    Ok(old)
}

fn read_json(path: &Path) -> io::Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn choosing_for_a_game() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        put(
            root.join("config.json"),
            r#"{"defaultSettings": {"wineVersion": {"bin": "/usr/bin/wine", "name": "wine-11", "type": "wine"}}}"#,
        );
        let text = r#"{"one": {"winePrefix": "/p", "wineVersion": {"bin": "/gone/proton", "name": "Old", "type": "proton"}}, "version": "v0", "explicit": true}"#;
        put(root.join("GamesConfig/one.json"), text);
        put(root.join("GamesConfig/broken.json"), "{");
        put(root.join("tools/wine/Wine-GE-8/bin/wine"), "");
        put(root.join("tools/proton/GE-Proton9-1/proton"), "");
        put(root.join("steam/GE-Proton11-20/proton"), "");
        std::os::unix::fs::symlink(root.join("steam"), root.join("link")).unwrap();
        let tool = |origin, folder: &str| Tool {
            id: "id".into(),
            name: "Name".into(),
            origin,
            folder: Some(root.join(folder)),
        };
        let steam = [
            tool(Origin::User, "steam/GE-Proton11-20"),
            tool(Origin::Valve, "tools/proton/GE-Proton9-1"),
        ];
        let versions = installed(root, &steam);
        let names: Vec<_> = versions.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["Wine-GE-8", "GE-Proton11-20", "GE-Proton9-1"]);
        assert_eq!(default(root).unwrap().name, "wine-11");

        let before = read_json(&root.join("GamesConfig/one.json")).unwrap();
        assert_eq!(choices(root).len(), 1);
        let old = write(root, "one", Some(&versions[1])).unwrap();
        assert_eq!(old.as_ref().unwrap()["name"], "Old");
        let now = &choices(root)["one"];
        assert!(now.is_same(&versions[1]) && now.is_in(&root.join("link/GE-Proton11-20")));
        assert!(!now.is_in(&root.join("steam/GE-Proton11-2")));
        let file = read_json(&root.join("GamesConfig/one.json")).unwrap();
        assert_eq!(file["one"]["winePrefix"], "/p");
        restore(root, "one", old).unwrap();
        assert_eq!(
            read_json(&root.join("GamesConfig/one.json")).unwrap(),
            before
        );

        // One without a file, and one that can't be read
        assert!(write(root, "two", None).unwrap().is_none());
        assert!(!root.join("GamesConfig/two.json").exists());
        write(root, "two", Some(&versions[0])).unwrap();
        assert!(choices(root)["two"].is_same(&versions[0]));
        write(root, "two", None).unwrap();
        assert!(!choices(root).contains_key("two"));
        assert!(write(root, "broken", None).is_err());
        assert_eq!(
            fs::read_to_string(root.join("GamesConfig/broken.json")).unwrap(),
            "{"
        );
    }

    #[test]
    fn games_for_windows() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        put(
            root.join("gog_store/installed.json"),
            r#"{"installed": [{"appName": "1", "platform": "linux"}, {"appName": "2", "platform": "windows"}]}"#,
        );
        put(
            root.join("sideload_apps/library.json"),
            r#"{"games": [{"app_name": "web", "install": {"platform": "Browser"}}]}"#,
        );
        let games = ["1", "2", "web", "other"].map(|id| is_for_windows(root, id));
        assert_eq!(games, [false, true, false, true]);
    }

    #[test]
    fn the_id_of_a_game() {
        let game = |id: &str, source: &str| Game::new(id.into(), source, "", String::new(), 0);
        assert_eq!(heroic_id(&game("heroic_gog_12", "heroic_gog")), Some("12"));
        assert_eq!(heroic_id(&game("steam_12", "steam")), None);
        assert_eq!(heroic_id(&game("heroic_gog_../a", "heroic_gog")), None);
    }
}
