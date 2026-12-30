//! Steam: one manifest per installed app, in every library folder.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Image, Reader, Scan};
use crate::game::Game;

const FULLY_INSTALLED: u64 = 4;

pub fn read(reader: &Reader, scan: &mut Scan) {
    let list = reader.root.join("steamapps/libraryfolders.vdf");
    let text = match fs::read_to_string(&list) {
        Ok(text) => text,
        Err(error) => return scan.problem("Steam", format_args!("{}: {error}", list.display())),
    };
    let mut whole = true;
    let mut seen = HashSet::new();
    for folder in values(&text, "path") {
        let apps = Path::new(&folder).join("steamapps");
        let entries = match fs::read_dir(&apps) {
            Ok(entries) => entries,
            Err(_) => {
                whole = false;
                scan.problem("Steam", format_args!("{folder} is not available"));
                continue;
            }
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let Some(app) = fs::read(&path)
                .ok()
                .and_then(|bytes| Manifest::parse(&String::from_utf8_lossy(&bytes)))
            else {
                eprintln!("Steam: can't read {}", path.display());
                whole = false;
                continue;
            };
            let id = format!("steam_{}", app.id);
            if app.flags & FULLY_INSTALLED == 0 {
                // Being installed, or updated: not to import yet, but not gone either
                scan.present.insert(id);
            } else if seen.insert(app.id.clone()) {
                let command = format!("xdg-open steam://rungameid/{}", app.id);
                let image = cover(&reader.root.join("appcache/librarycache"), &app.id);
                scan.add(
                    Game::new(id, "steam", &app.name, command, reader.now),
                    image,
                );
            }
        }
    }
    if whole {
        scan.complete.push("steam".into());
    }
}

/// The folders with games, the disks that are not there included.
pub(crate) fn libraries(root: &Path) -> Vec<PathBuf> {
    let text = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    values(&text, "path").map(PathBuf::from).collect()
}

/// A value of the file Steam keeps for each app of a library.
pub(crate) fn app_value(library: &Path, app: &str, key: &str) -> Option<String> {
    let path = library.join(format!("steamapps/appmanifest_{app}.acf"));
    let text = String::from_utf8_lossy(&fs::read(path).ok()?).into_owned();
    values(&text, key).next()
}

/// The folder of an app of this library.
pub(crate) fn folder(library: &Path, app: &str) -> Option<PathBuf> {
    let name = app_value(library, app, "installdir")?;
    (!name.is_empty()).then(|| library.join("steamapps/common").join(name))
}

struct Manifest {
    id: String,
    name: String,
    flags: u64,
}

impl Manifest {
    fn parse(text: &str) -> Option<Self> {
        let value = |key| values(text, key).next();
        let id = value("appid")?;
        // It goes into a command
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        Some(Self {
            id,
            name: value("name")?,
            flags: value("StateFlags")?.parse().ok()?,
        })
    }
}

/// The values of a key in a file of Steam, which has a `"key"  "value"` per line.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let (name, rest) = quoted(line)?;
        if !name.eq_ignore_ascii_case(key) {
            return None;
        }
        quoted(rest).map(|(value, _)| value)
    })
}

/// The first quoted text of a line, and what comes after it.
pub(crate) fn quoted(line: &str) -> Option<(String, &str)> {
    let start = line.find('"')? + 1;
    let mut text = String::new();
    let mut characters = line[start..].char_indices();
    while let Some((position, character)) = characters.next() {
        match character {
            '"' => return Some((text, &line[start + position + 1..])),
            '\\' => text.push(characters.next()?.1),
            other => text.push(other),
        }
    }
    None
}

pub(crate) const COVERS: [&str; 2] = ["library_600x900.jpg", "library_capsule.jpg"];

fn cover(cache: &Path, id: &str) -> Option<Image> {
    images(cache, id, &COVERS)
        .into_iter()
        .find_map(Image::cover)
}

/// Where these images of an app can be, the best first. Steam keeps them in the folder of the app
/// or, lately, in others inside of it.
pub(crate) fn images(cache: &Path, id: &str, names: &[&str]) -> Vec<PathBuf> {
    let folder = cache.join(id);
    let mut folders = vec![folder.clone()];
    let inner = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    let mut inner: Vec<PathBuf> = inner.filter(|path| path.is_dir()).collect();
    inner.sort();
    folders.append(&mut inner);
    names
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_steam_files() {
        let text = "{\n\t\"Path\"\t\t\"/a \\\"b\\\" \\\\ c\"\n\t\"path\" \"/d\"\n\t\"path\"\n\"apps\"\n{\n\"pathx\" \"no\"";
        assert_eq!(
            values(text, "path").collect::<Vec<_>>(),
            ["/a \"b\" \\ c", "/d"]
        );
    }
}
