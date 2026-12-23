//! How long games were played.
//!
//! The launchers that count it are asked for their numbers, which include what was played before
//! Lambda. The games Lambda starts by itself are counted here, one line per time in
//! `playtime.jsonl`. A game without a number that can be trusted has none.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use gtk::glib;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dates::now;
use crate::game::Game;
use crate::host;
use crate::import::{ImportSettings, Places, Source, launchers, steam};

const FILE: &str = "playtime.jsonl";
/// Less than this is a game that did not start, or a program that starts another and leaves.
pub const SHORTEST: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize)]
struct Session {
    game_id: String,
    start: i64,
    seconds: u64,
}

/// "45 min", "8 h 20 min" or, when the minutes do not matter anymore, "166 h".
pub fn describe(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours @ 100.., _) | (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The minutes of every game that has them, by its id. Blocks: call it from a worker.
pub fn read(root: &Path, settings: &ImportSettings, places: &Places) -> HashMap<String, u64> {
    let mut minutes = own(root);
    for source in [
        Source::Steam,
        Source::Lutris,
        Source::Faugus,
        Source::Heroic,
    ] {
        if !settings.is_enabled(source) {
            continue;
        }
        let Some(folder) = places.locate(source, settings) else {
            continue;
        };
        minutes.extend(match source {
            Source::Steam => of_steam(&folder),
            Source::Lutris => of_lutris(&folder),
            Source::Faugus => of_faugus(&folder),
            _ => of_heroic(&folder),
        });
    }
    minutes.retain(|_, minutes| *minutes > 0);
    minutes
}

fn own(root: &Path) -> HashMap<String, u64> {
    let mut seconds: HashMap<String, u64> = HashMap::new();
    for line in fs::read_to_string(root.join(FILE))
        .unwrap_or_default()
        .lines()
    {
        // A line cut by a power failure costs only itself
        if let Ok(session) = serde_json::from_str::<Session>(line) {
            let total = seconds.entry(session.game_id).or_default();
            *total = total.saturating_add(session.seconds);
        }
    }
    seconds
        .into_iter()
        .map(|(id, seconds)| (id, seconds / 60))
        .collect()
}

/// Of the account used last: the others may be of other people.
fn of_steam(folder: &Path) -> HashMap<String, u64> {
    let accounts = fs::read_dir(folder.join("userdata"))
        .into_iter()
        .flatten()
        .flatten();
    let files = accounts.map(|account| account.path().join("config/localconfig.vdf"));
    let last = files
        .filter_map(|file| Some((fs::metadata(&file).ok()?.modified().ok()?, file)))
        .max();
    let Some(bytes) = last.and_then(|(_, file)| fs::read(file).ok()) else {
        return HashMap::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut found = HashMap::new();
    let mut section = Vec::new();
    let mut name = String::new();
    for line in text.lines() {
        match line.trim() {
            "{" => section.push(std::mem::take(&mut name)),
            "}" => {
                section.pop();
            }
            line => {
                let Some((key, rest)) = steam::quoted(line) else {
                    continue;
                };
                let Some((value, _)) = steam::quoted(rest) else {
                    name = key;
                    continue;
                };
                if key.eq_ignore_ascii_case("Playtime")
                    && let [.., parent, apps, id] = section.as_slice()
                    && parent.eq_ignore_ascii_case("Steam")
                    && apps.eq_ignore_ascii_case("apps")
                    && let Ok(minutes) = value.parse()
                {
                    found.insert(format!("steam_{id}"), minutes);
                }
            }
        }
    }
    found
}

fn of_lutris(folder: &Path) -> HashMap<String, u64> {
    let mut found = HashMap::new();
    let query = "SELECT id, runner, playtime FROM games
                 WHERE runner IS NOT NULL AND playtime IS NOT NULL";
    let result = launchers::for_each_row(&folder.join("pga.db"), query, |row| {
        let (id, runner, hours): (i64, String, f64) = (row.get(0)?, row.get(1)?, row.get(2)?);
        found.insert(format!("lutris_{runner}_{id}"), (hours * 60.0) as u64);
        Ok(())
    });
    if let Err(error) = result {
        eprintln!("No play time from Lutris: {error}");
    }
    found
}

fn json(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn of_faugus(folder: &Path) -> HashMap<String, u64> {
    let games = json(&folder.join("games.json"));
    let games = games
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    games
        .filter_map(|game| {
            let id = game.get("gameid")?.as_str()?;
            let seconds = game.get("playtime")?.as_f64()?;
            Some((format!("faugus_{id}"), seconds as u64 / 60))
        })
        .collect()
}

fn of_heroic(folder: &Path) -> HashMap<String, u64> {
    let times = json(&folder.join("store/timestamp.json"));
    let times = times
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    times
        .filter_map(|(id, times)| Some((id, times.get("totalPlayed")?.as_f64()? as u64)))
        // It does not say the store
        .flat_map(|(id, minutes)| {
            ["epic", "gog", "amazon", "sideload"]
                .map(|store| (format!("heroic_{store}_{id}"), minutes))
        })
        .collect()
}

/// Whether Lambda starts the game itself. The others are started by their launcher, and there is
/// no way to know when they end.
pub fn can_track(game: &Game) -> bool {
    let sources = ["imported", "desktop", "flatpak", "retroarch", "legendary"];
    sources.contains(&game.source.as_str())
        && !game.executable.contains("://")
        && !game.executable.contains("xdg-open")
}

/// Run a game until it ends and write down how long it was. This is a process of its own
/// (`lambda --track`), so that it goes on when the window closes.
pub fn track(root: &Path, id: &str, command: &str, shortest: Duration) -> io::Result<()> {
    let (start, clock) = (now(), Instant::now());
    host::command("/bin/sh", &glib::home_dir())
        .arg("-c")
        .arg(command)
        .stdin(Stdio::null())
        .status()?;
    // Many games are started by a program that leaves, like `gio launch`: what counts is that
    // something of the session of this process is still there
    while has_company() {
        std::thread::sleep(Duration::from_secs(1));
    }
    let played = clock.elapsed();
    if played < shortest {
        return Ok(());
    }
    let session = Session {
        game_id: id.into(),
        start,
        seconds: played.as_secs(),
    };
    let mut line = serde_json::to_string(&session)?;
    line.push('\n');
    // In one write: two games can end at the same time
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(FILE))?;
    file.write_all(line.as_bytes())
}

/// Whether other processes of this session are alive, without the ones that stay after a game.
fn has_company() -> bool {
    let helpers = HashSet::from([
        "steam",
        "steamwebhelper",
        "wineserver",
        "services.exe",
        "winedevice.exe",
        "plugplay.exe",
        "explorer.exe",
        "svchost.exe",
        "rpcss.exe",
        "tabtip.exe",
    ]);
    let own = std::process::id();
    // SAFETY: it only returns a number
    let session = unsafe { libc::getsid(0) };
    let processes = fs::read_dir("/proc").into_iter().flatten().flatten();
    processes
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter(|id| *id != own)
        .filter_map(|id| fs::read_to_string(format!("/proc/{id}/stat")).ok())
        .any(|stat| {
            // "id (name) state parent group session ...", and the name can have anything
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
                return false;
            };
            let mut fields = stat[close + 1..].split_whitespace();
            let is_alive = fields
                .next()
                .is_some_and(|state| !matches!(state, "Z" | "X"));
            let same = fields.nth(2).and_then(|field| field.parse().ok()) == Some(session);
            is_alive && same && !helpers.contains(&stat[open + 1..close])
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        for (minutes, text) in [
            (1, "1 min"),
            (59, "59 min"),
            (60, "1 h"),
            (500, "8 h 20 min"),
            (9999, "166 h"),
        ] {
            assert_eq!(describe(minutes), text);
        }
    }

    #[test]
    fn only_games_started_here_are_tracked() {
        let can = |source, command: &str| {
            can_track(&Game::new("x".into(), source, "X", command.into(), 0))
        };
        assert!(can("desktop", "gio launch /a.desktop") && can("imported", "pcsx2-qt a.iso"));
        assert!(!can("steam", "xdg-open steam://rungameid/1"));
        assert!(!can("imported", "steam steam://rungameid/1"));
        assert!(!can("faugus", "faugus-launcher --game x"));
    }
}
