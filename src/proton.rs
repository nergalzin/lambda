//! The version of Proton each game of Steam uses, which Steam keeps in `config.vdf`.
//!
//! As with the launch options, it can only be changed while Steam is closed.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::import::steam;
use crate::vdf::{self, Line, escaped, unknown, walk};

const MAPPING: [&str; 5] = [
    "InstallConfigStore",
    "Software",
    "Valve",
    "Steam",
    "CompatToolMapping",
];
/// The "game" with the version for all the others
const DEFAULT: &str = "0";
/// What Steam writes for a choice of the user. The ones of Valve have less
const PRIORITY: &str = "250";
pub(crate) const FOLDER: &str = "compatibilitytools.d";

/// The ones of Valve: the app, how the settings call it, and its name. From the log of Steam.
const VALVE: [(&str, &str, &str); 14] = [
    ("1493710", "proton_experimental", "Proton Experimental"),
    ("2180100", "proton_hotfix", "Proton Hotfix"),
    ("4628710", "proton_11", "Proton 11.0"),
    ("3658110", "proton_10", "Proton 10.0"),
    ("2805730", "proton_9", "Proton 9.0"),
    ("2348590", "proton_8", "Proton 8.0"),
    ("1887720", "proton_7", "Proton 7.0"),
    ("1580130", "proton_63", "Proton 6.3"),
    ("1420170", "proton_513", "Proton 5.13"),
    ("1245040", "proton_5", "Proton 5.0"),
    ("1113280", "proton_411", "Proton 4.11"),
    ("1054830", "proton_42", "Proton 4.2"),
    ("961940", "proton_316", "Proton 3.16"),
    ("858280", "proton_37", "Proton 3.7"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// In the folder of Steam, by the user or another program
    User,
    System,
    Valve,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    /// How the settings of Steam call it
    pub id: String,
    pub name: String,
    pub origin: Origin,
    /// Where it is, when it has a folder of its own
    pub folder: Option<PathBuf>,
}

/// The versions in this computer. `steam` is the folder of Steam and `system` the ones with the
/// data of the system.
pub fn installed(steam: &Path, system: &[PathBuf]) -> Vec<Tool> {
    let mut tools = custom(&steam.join(FOLDER), Origin::User);
    // The Flatpak of Steam does not see them
    if !steam.components().any(|part| part.as_os_str() == ".var") {
        for folder in system {
            tools.extend(custom(&folder.join("steam").join(FOLDER), Origin::System));
        }
    }
    tools.sort_by(|a, b| a.origin.cmp(&b.origin).then(natural(&b.name, &a.name)));
    let libraries = steam::libraries(steam);
    for (app, id, name) in VALVE {
        let library = libraries
            .iter()
            .find(|library| app_state(library, app) == Some(AppState::Installed));
        if let Some(library) = library {
            tools.push(Tool {
                id: id.into(),
                name: name.into(),
                origin: Origin::Valve,
                folder: steam::folder(library, app),
            });
        }
    }
    let mut seen = std::collections::HashSet::new();
    tools.retain(|tool| seen.insert(tool.id.clone()));
    tools
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum AppState {
    Installed,
    /// From 0 to 1, when Steam says it
    Installing(Option<f64>),
}

/// The file of an app is there since its download starts.
fn app_state(library: &Path, app: &str) -> Option<AppState> {
    const FULLY_INSTALLED: u64 = 4;
    let number = |key| -> Option<u64> { steam::app_value(library, app, key)?.parse().ok() };
    if number("StateFlags")? & FULLY_INSTALLED != 0 {
        return Some(AppState::Installed);
    }
    let sum = |a, b| {
        number(a)
            .unwrap_or(0)
            .saturating_add(number(b).unwrap_or(0))
    };
    let done = sum("BytesDownloaded", "BytesStaged");
    let all = sum("BytesToDownload", "BytesToStage");
    let part = (done > 0 && all > 0).then(|| (done as f64 / all as f64).min(1.0));
    Some(AppState::Installing(part))
}

/// A version of Valve that is not in this computer yet. Only Steam can download it.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    pub app: &'static str,
    pub name: &'static str,
    /// Steam is on it, with how much is done, from 0 to 1, when it says so
    pub installing: Option<Option<f64>>,
}

/// The newest first.
pub fn missing(steam: &Path) -> Vec<Missing> {
    let libraries = steam::libraries(steam);
    let state = |app| {
        let states = libraries
            .iter()
            .filter_map(|library| app_state(library, app));
        states.max_by_key(|state| *state == AppState::Installed)
    };
    VALVE
        .into_iter()
        .filter_map(|(app, _, name)| {
            let installing = match state(app) {
                Some(AppState::Installed) => return None,
                Some(AppState::Installing(part)) => Some(part),
                None => None,
            };
            Some(Missing {
                app,
                name,
                installing,
            })
        })
        .collect()
}

/// How Steam calls a version of Valve in its library.
pub fn valve_app(id: &str) -> Option<&'static str> {
    let known = VALVE.iter().find(|(_, valve, _)| *valve == id);
    known.map(|(app, ..)| *app)
}

/// The name of a version that may not be installed.
pub fn name<'a>(id: &'a str, tools: &'a [Tool]) -> &'a str {
    let known = tools.iter().find(|tool| tool.id == id);
    let valve = VALVE.iter().find(|(_, valve, _)| *valve == id);
    known
        .map(|tool| tool.name.as_str())
        .or(valve.map(|(_, _, name)| *name))
        .unwrap_or(id)
}

fn custom(folder: &Path, origin: Origin) -> Vec<Tool> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            // A file alone can also be one, with the path of its folder inside
            let path = entry.path();
            let (file, folder) = if path.is_dir() {
                (path.join("compatibilitytool.vdf"), Some(path))
            } else {
                (path, None)
            };
            // Hidden: one that is being installed or removed
            let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
            (!is_hidden && file.extension()? == "vdf").then_some(())?;
            Some((fs::read(file).ok()?, folder))
        })
        .flat_map(|(bytes, folder)| {
            let mut tools = manifest(&String::from_utf8_lossy(&bytes), origin);
            for tool in &mut tools {
                tool.folder.clone_from(&folder);
            }
            tools
        })
        .collect()
}

/// These files are written by people: with comments, and with any space between the parts.
fn manifest(text: &str, origin: Origin) -> Vec<Tool> {
    let mut tools: Vec<Tool> = Vec::new();
    let mut for_windows = Vec::new();
    let (mut depth, mut key) = (0, None);
    for token in tokens(text) {
        match token {
            Token::Open => {
                // compatibilitytools, compat_tools, and the tool
                if let (2, Some(id)) = (depth, key.take()) {
                    tools.push(Tool {
                        name: String::clone(&id),
                        id,
                        origin,
                        folder: None,
                    });
                    for_windows.push(true);
                }
                key = None;
                depth += 1;
            }
            Token::Close => {
                key = None;
                depth -= 1;
            }
            Token::Text(text) => match key.take() {
                None => key = Some(text),
                Some(name) if depth == 3 => {
                    if let (Some(tool), Some(windows)) = (tools.last_mut(), for_windows.last_mut())
                    {
                        match name.as_str() {
                            "display_name" if !text.is_empty() => tool.name = text,
                            "from_oslist" => *windows = text == "windows",
                            _ => {}
                        }
                    }
                }
                Some(_) => {}
            },
        }
    }
    let mut for_windows = for_windows.into_iter();
    tools.retain(|tool| for_windows.next() == Some(true) && !tool.id.is_empty());
    tools
}

enum Token {
    Open,
    Close,
    Text(String),
}

fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '/' if characters.peek() == Some(&'/') => {
                characters.by_ref().find(|character| *character == '\n');
            }
            '"' => {
                let mut text = String::new();
                while let Some(character) = characters.next() {
                    match character {
                        '"' => break,
                        '\\' => text.extend(characters.next()),
                        other => text.push(other),
                    }
                }
                tokens.push(Token::Text(text));
            }
            _ => {}
        }
    }
    tokens
}

/// With the numbers inside compared as numbers: 9 goes before 11.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let parts = |text: &str| {
        let mut parts: Vec<(u64, String)> = vec![(0, String::new())];
        let mut in_number = false;
        for character in text.to_lowercase().chars() {
            let digit = character.to_digit(10).map(u64::from);
            if digit.is_some() && !in_number {
                parts.push((0, String::new()));
            }
            in_number = digit.is_some();
            let last = parts.last_mut().expect("it starts with one");
            match digit {
                Some(digit) => last.0 = last.0.saturating_mul(10).saturating_add(digit),
                None => last.1.push(character),
            }
        }
        parts
    };
    parts(a).cmp(&parts(b))
}

/// What the user chose.
#[derive(Debug, Default, PartialEq)]
pub struct Choice {
    pub game: Option<String>,
    /// For the games without one
    pub default: Option<String>,
}

pub fn read(steam: &Path, app: &str) -> io::Result<Choice> {
    let bytes = fs::read(steam.join("config/config.vdf"))?;
    let config = Config::parse(&bytes)?;
    Ok(Choice {
        game: config.tool(app),
        default: config.tool(DEFAULT),
    })
}

/// What was chosen for every game, and for the ones without a choice.
pub fn choices(steam: &Path) -> io::Result<(HashMap<String, String>, Option<String>)> {
    let bytes = fs::read(steam.join("config/config.vdf"))?;
    let config = Config::parse(&bytes)?;
    let default = config.tool(DEFAULT);
    let games = config.games.into_iter();
    let chosen = games.filter(|game| game.app != DEFAULT && !game.tool.is_empty());
    Ok((chosen.map(|game| (game.app, game.tool)).collect(), default))
}

/// The games that use this version, and whether it is the default.
pub fn users(steam: &Path, tool: &str) -> io::Result<(Vec<String>, bool)> {
    let bytes = fs::read(steam.join("config/config.vdf"))?;
    let config = Config::parse(&bytes)?;
    let users = config.games.into_iter().filter(|game| game.tool == tool);
    let mut apps: Vec<_> = users.map(|game| game.app).collect();
    let all = apps.len();
    apps.retain(|app| app != DEFAULT);
    let is_default = apps.len() < all;
    Ok((apps, is_default))
}

/// Without a tool, Steam chooses. Returns what there was.
pub fn write(steam: &Path, app: &str, tool: Option<&str>) -> io::Result<Option<String>> {
    let path = fs::canonicalize(steam.join("config/config.vdf"))?;
    let bytes = fs::read(&path)?;
    let config = Config::parse(&bytes)?;
    let (new, old) = config.change(app, tool)?;
    vdf::replace(&path, &new)?;
    Ok(old)
}

/// Leaves the choice of these games to Steam, all at once.
pub fn forget(steam: &Path, apps: &[String]) -> io::Result<()> {
    if apps.is_empty() {
        return Ok(());
    }
    let path = fs::canonicalize(steam.join("config/config.vdf"))?;
    let mut bytes = fs::read(&path)?;
    for app in apps {
        bytes = Config::parse(&bytes)?.change(app, None)?.0;
    }
    vdf::replace(&path, &bytes)
}

struct Entry {
    app: String,
    tool: String,
    /// From the line of its name to the one of its end
    start: usize,
    end: usize,
}

struct Config<'a> {
    lines: Vec<&'a [u8]>,
    games: Vec<Entry>,
    /// The line of the end of all of them, and of the section they are in
    games_end: Option<usize>,
    steam_end: Option<usize>,
}

impl<'a> Config<'a> {
    fn parse(bytes: &'a [u8]) -> io::Result<Self> {
        let mut config = Self {
            lines: bytes.split(|byte| *byte == b'\n').collect(),
            games: Vec::new(),
            games_end: None,
            steam_end: None,
        };
        walk(bytes, |sections, number, line| {
            let known = sections
                .iter()
                .zip(MAPPING)
                .all(|(name, expected)| name.eq_ignore_ascii_case(expected));
            if !known {
                return;
            }
            match (sections.get(MAPPING.len()..), line) {
                (None, Line::End) if sections.len() == MAPPING.len() - 1 => {
                    config.steam_end = Some(number);
                }
                (Some([]), Line::End) => config.games_end = Some(number),
                (Some([app]), Line::Start(start)) => config.games.push(Entry {
                    app: app.clone(),
                    tool: String::new(),
                    start,
                    end: start,
                }),
                (Some([_]), Line::Value(key, value)) if key.eq_ignore_ascii_case("name") => {
                    if let Some(game) = config.games.last_mut() {
                        game.tool = value;
                    }
                }
                (Some([_]), Line::End) => {
                    if let Some(game) = config.games.last_mut() {
                        game.end = number;
                    }
                }
                _ => {}
            }
        })?;
        Ok(config)
    }

    fn tool(&self, app: &str) -> Option<String> {
        let game = self.games.iter().find(|game| game.app == app)?;
        Some(game.tool.clone()).filter(|tool| !tool.is_empty())
    }

    /// The new file, and what there was for this game.
    fn change(&self, app: &str, tool: Option<&str>) -> io::Result<(Vec<u8>, Option<String>)> {
        let new = self.with(app, tool)?;
        // Steam has to read exactly this, and the same as before for the other games
        let after = Config::parse(&new)?;
        let others = |config: &Config| -> Vec<_> {
            let games = config.games.iter().filter(|game| game.app != app);
            games
                .map(|game| (game.app.clone(), game.tool.clone()))
                .collect()
        };
        if after.tool(app).as_deref() != tool || others(&after) != others(self) {
            return Err(unknown());
        }
        Ok((new, self.tool(app)))
    }

    fn with(&self, app: &str, tool: Option<&str>) -> io::Result<Vec<u8>> {
        let entry = tool.map(|tool| {
            let values = [("name", tool), ("config", ""), ("priority", PRIORITY)];
            let values = values.map(|(key, value)| format!("\"{key}\"\t\t\"{}\"", escaped(value)));
            section(MAPPING.len(), app, &values)
        });
        let known = self.games.iter().find(|game| game.app == app);
        let mut lines = self.lines.clone();
        let whole;
        match (&entry, known, self.games_end) {
            (Some(entry), Some(game), _) => {
                lines.splice(game.start..=game.end, [entry.as_bytes()]);
            }
            (Some(entry), None, Some(end)) => lines.insert(end, entry.as_bytes()),
            (Some(entry), None, None) => {
                // The first choice in this Steam
                let depth = MAPPING.len() - 1;
                let tabs = "\t".repeat(depth);
                let name = MAPPING[depth];
                whole = format!("{tabs}\"{name}\"\n{tabs}{{\n{entry}\n{tabs}}}");
                lines.insert(self.steam_end.ok_or_else(unknown)?, whole.as_bytes());
            }
            (None, Some(game), _) => {
                lines.drain(game.start..=game.end);
            }
            (None, None, _) => {}
        }
        Ok(lines.join(&b'\n'))
    }
}

fn section(depth: usize, name: &str, values: &[String]) -> String {
    let tabs = "\t".repeat(depth);
    let values: String = values
        .iter()
        .map(|value| format!("{tabs}\t{value}\n"))
        .collect();
    format!("{tabs}\"{name}\"\n{tabs}{{\n{values}{tabs}}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(app: &str, tool: &str, priority: &str) -> String {
        format!(
            "\t\t\t\t\t\"{app}\"\n\t\t\t\t\t{{\n\t\t\t\t\t\t\"name\"\t\t\"{tool}\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"{priority}\"\n\t\t\t\t\t}}\n"
        )
    }

    fn config(games: Option<&[String]>) -> String {
        let mapping = games.map_or(String::new(), |games| {
            format!(
                "\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{{\n{}\t\t\t\t}}\n",
                games.concat()
            )
        });
        format!(
            "\"InstallConfigStore\"\n{{\n\t\"Software\"\n\t{{\n\t\t\"Valve\"\n\t\t{{\n\t\t\t\"Steam\"\n\t\t\t{{\n\t\t\t\t\"Other\"\n\t\t\t\t{{\n\t\t\t\t\t\"620\"\n\t\t\t\t\t{{\n\t\t\t\t\t\t\"name\"\t\t\"no\"\n\t\t\t\t\t}}\n\t\t\t\t}}\n{mapping}\t\t\t\t\"Rate\"\t\t\"1\"\n\t\t\t}}\n\t\t}}\n\t}}\n\t\"SDL_GamepadBind\"\t\t\"03,Pad,a:b0,\n04,Pad {{ 2,a:b1,\n}}\n\"\n}}\n"
        )
    }

    fn steam(config: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join("config")).unwrap();
        fs::write(folder.path().join("config/config.vdf"), config).unwrap();
        folder
    }

    #[test]
    fn only_the_game_changes() {
        let all = game("0", "proton_11", "75");
        let (old, other) = (game("620", "GE-1", "250"), game("7", "GE-1", "250"));
        let before = config(Some(&[all.clone(), old, other.clone()]));
        let steam = steam(&before);
        let steam = steam.path();
        let text = || fs::read_to_string(steam.join("config/config.vdf")).unwrap();
        assert_eq!(
            read(steam, "620").unwrap(),
            Choice {
                game: Some("GE-1".into()),
                default: Some("proton_11".into())
            }
        );
        assert_eq!(
            write(steam, "620", Some("GE-2")).unwrap().as_deref(),
            Some("GE-1")
        );
        let new = game("620", "GE-2", "250");
        assert_eq!(text(), config(Some(&[all.clone(), new, other.clone()])));
        let backup = steam.join("config/config.vdf.lambda-backup");
        assert_eq!(fs::read_to_string(backup).unwrap(), before);
        // And back, as it was
        write(steam, "620", Some("GE-1")).unwrap();
        assert_eq!(text(), before);
        write(steam, "620", None).unwrap();
        assert_eq!(text(), config(Some(&[all.clone(), other.clone()])));
        assert_eq!(read(steam, "620").unwrap().game, None);
        // One that had none
        assert_eq!(write(steam, "9", Some("GE-1")).unwrap(), None);
        assert_eq!(
            text(),
            config(Some(&[all, other, game("9", "GE-1", "250")]))
        );
    }

    #[test]
    fn forgetting_a_version() {
        let all = game("0", "GE-1", "75");
        let (one, two) = (game("620", "GE-1", "250"), game("7", "GE-1", "250"));
        let other = game("8", "GE-2", "250");
        let steam = steam(&config(Some(&[all.clone(), one, other.clone(), two])));
        let (apps, is_default) = users(steam.path(), "GE-1").unwrap();
        assert_eq!(apps, ["620", "7"]);
        assert!(is_default && !users(steam.path(), "GE-2").unwrap().1);
        forget(steam.path(), &apps).unwrap();
        let text = fs::read_to_string(steam.path().join("config/config.vdf")).unwrap();
        assert_eq!(text, config(Some(&[all, other])));
    }

    #[test]
    fn the_first_choice() {
        let steam = steam(&config(None));
        assert_eq!(read(steam.path(), "620").unwrap(), Choice::default());
        write(steam.path(), "620", Some("a \"b\" \\c")).unwrap();
        assert_eq!(
            read(steam.path(), "620").unwrap().game.as_deref(),
            Some("a \"b\" \\c")
        );
        write(steam.path(), "620", Some("GE-1")).unwrap();
        let text = fs::read_to_string(steam.path().join("config/config.vdf")).unwrap();
        let mapping = game("620", "GE-1", "250");
        assert!(text.contains(&format!(
            "\t\t\t\t\"CompatToolMapping\"\n\t\t\t\t{{\n{mapping}\t\t\t\t}}\n"
        )));
    }

    #[test]
    fn a_file_that_is_not_understood_is_not_touched() {
        let whole = config(Some(&[game("620", "GE-1", "250")]));
        let cut = whole.find("04,Pad").unwrap();
        for text in [
            "",
            &whole[..whole.len() - 3],
            &whole[..cut],
            "\"a\"\n{\n}\n",
            "}\n",
        ] {
            let steam = steam(text);
            assert!(write(steam.path(), "620", Some("GE-2")).is_err());
            let file = steam.path().join("config/config.vdf");
            assert_eq!(fs::read_to_string(file).unwrap(), text);
        }
    }

    #[test]
    fn the_versions_that_are_installed() {
        let root = tempfile::tempdir().unwrap();
        let steam = root.path().join("steam");
        let system = root.path().join("share");
        let tool = |folder: &Path, id: &str, name: &str, from: &str| {
            let folder = folder.join(id);
            fs::create_dir_all(&folder).unwrap();
            let text = format!(
                "\"compatibilitytools\"\n{{\n \"compat_tools\" {{\n \"{id}\" // Internal \"name\"\n {{\n // - A 'comment'\n \"install_path\" \".\"\n \"display_name\" \"{name}\"\n \"from_oslist\" \"{from}\" \"to_oslist\" \"linux\"\n }}\n }}\n}}\n"
            );
            fs::write(folder.join("compatibilitytool.vdf"), text).unwrap();
        };
        let own = steam.join(FOLDER);
        tool(&own, "GE-Proton9-27", "GE-Proton9-27", "windows");
        tool(&own, "GE-Proton11-6", "GE-Proton11-6", "windows");
        tool(&own, "GE-Proton11-20", "GE-Proton11-20", "windows");
        tool(&own, "runtime", "Not Proton", "linux");
        tool(
            &system.join("steam").join(FOLDER),
            "proton-x",
            "Proton X",
            "windows",
        );
        fs::create_dir(own.join("broken")).unwrap();
        fs::write(own.join("LICENSE"), "text").unwrap();
        let library = root.path().join("disk");
        fs::create_dir_all(library.join("steamapps")).unwrap();
        let state = |app: &str, text: &str| {
            let path = library.join(format!("steamapps/appmanifest_{app}.acf"));
            fs::write(path, format!("\"AppState\"\n{{\n{text}\n}}")).unwrap();
        };
        state("4628710", "\"StateFlags\" \"6\"");
        // Being downloaded: not to be used yet
        state(
            "3658110",
            "\"StateFlags\" \"1026\"\n\"BytesToDownload\" \"100\"\n\"BytesDownloaded\" \"50\"\n\"BytesToStage\" \"300\"\n\"BytesStaged\" \"50\"",
        );
        state(
            "2805730",
            "\"StateFlags\" \"1026\"\n\"BytesToDownload\" \"0\"",
        );
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!("\"path\"\t\t\"{}\"\n", library.display()),
        )
        .unwrap();

        let missing = missing(&steam);
        let find = |app| missing.iter().find(|one| one.app == app);
        assert_eq!(find("4628710"), None);
        assert_eq!(find("3658110").unwrap().installing, Some(Some(0.25)));
        assert_eq!(find("2805730").unwrap().installing, Some(None));
        assert_eq!(find("1493710").unwrap().installing, None);
        let tools = installed(&steam, std::slice::from_ref(&system));
        let names: Vec<_> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "GE-Proton11-20",
                "GE-Proton11-6",
                "GE-Proton9-27",
                "Proton X",
                "Proton 11.0"
            ]
        );
        assert_eq!(tools[4].id, "proton_11");
        assert_eq!(tools[0].folder, Some(own.join("GE-Proton11-20")));
        assert_eq!(name("proton_9", &tools), "Proton 9.0");
        assert_eq!(name("GE-gone", &tools), "GE-gone");
    }
}
