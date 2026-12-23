//! Finding the games of other launchers.
//!
//! `scan` reads one launcher and says what it found and, just as important, what it could read:
//! `plan` only removes a game when its launcher was read whole and does not have it. A disk that
//! is not mounted or a broken file must not cost the user a library.

mod desktop;
mod heroic;
mod launchers;
mod not_games;
mod steam;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use gtk::glib;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::game::Game;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Steam,
    Lutris,
    Faugus,
    Heroic,
    Bottles,
    Itch,
    Legendary,
    Retroarch,
    Flatpak,
    Desktop,
}

/// A preference of one source: its label and where it is kept.
pub type SourceOption = (&'static str, fn(&mut ImportSettings) -> &mut bool);

impl Source {
    pub const ALL: [Self; 10] = [
        Self::Steam,
        Self::Lutris,
        Self::Faugus,
        Self::Heroic,
        Self::Bottles,
        Self::Itch,
        Self::Legendary,
        Self::Retroarch,
        Self::Flatpak,
        Self::Desktop,
    ];

    /// The first part of the `source` of its games.
    pub fn id(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Lutris => "lutris",
            Self::Faugus => "faugus",
            Self::Heroic => "heroic",
            Self::Bottles => "bottles",
            Self::Itch => "itch",
            Self::Legendary => "legendary",
            Self::Retroarch => "retroarch",
            Self::Flatpak => "flatpak",
            Self::Desktop => "desktop",
        }
    }

    pub fn options(self) -> &'static [SourceOption] {
        match self {
            Self::Lutris => &[
                ("Import Steam Games", |s| &mut s.lutris_steam),
                ("Import Flatpak Games", |s| &mut s.lutris_flatpak),
            ],
            Self::Heroic => &[
                ("Import Epic Games", |s| &mut s.heroic_epic),
                ("Import GOG Games", |s| &mut s.heroic_gog),
                ("Import Amazon Games", |s| &mut s.heroic_amazon),
                ("Import Sideloaded Games", |s| &mut s.heroic_sideload),
            ],
            Self::Flatpak => &[("Import Game Launchers", |s| &mut s.flatpak_launchers)],
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportSettings {
    /// Import when the app starts.
    pub automatic: bool,
    pub remove_missing: bool,
    /// Ids of the sources that are turned off.
    pub disabled: BTreeSet<String>,
    /// The folders the user chose, by the id of the source.
    pub locations: BTreeMap<String, PathBuf>,
    pub lutris_steam: bool,
    pub lutris_flatpak: bool,
    pub heroic_epic: bool,
    pub heroic_gog: bool,
    pub heroic_amazon: bool,
    pub heroic_sideload: bool,
    pub flatpak_launchers: bool,
}

impl Default for ImportSettings {
    fn default() -> Self {
        Self {
            automatic: false,
            remove_missing: true,
            disabled: BTreeSet::new(),
            locations: BTreeMap::new(),
            lutris_steam: false,
            lutris_flatpak: false,
            heroic_epic: true,
            heroic_gog: true,
            heroic_amazon: true,
            heroic_sideload: true,
            flatpak_launchers: false,
        }
    }
}

impl ImportSettings {
    pub fn is_enabled(&self, source: Source) -> bool {
        !self.disabled.contains(source.id())
    }
}

/// The folders of the user and of the system.
#[derive(Clone, Debug)]
pub struct Places {
    pub home: PathBuf,
    pub data: PathBuf,
    pub config: PathBuf,
    pub system_data: Vec<PathBuf>,
    pub system_flatpak: PathBuf,
    /// Where programs are.
    pub programs: Vec<PathBuf>,
}

impl Places {
    pub fn current() -> Self {
        Self {
            home: glib::home_dir(),
            data: glib::user_data_dir(),
            config: glib::user_config_dir(),
            system_data: glib::system_data_dirs(),
            system_flatpak: "/var/lib/flatpak".into(),
            programs: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        }
    }

    /// The folder of the data of a Flatpak app.
    fn flatpak_app(&self, id: &str) -> PathBuf {
        self.home.join(".var/app").join(id)
    }

    /// Where the launcher keeps its library: the folder the user chose, or the first of the
    /// usual ones that has it. A chosen folder that is not there is not replaced by another:
    /// the games of a different library would take the place of the ones of the user.
    pub fn locate(&self, source: Source, settings: &ImportSettings) -> Option<PathBuf> {
        if let Some(chosen) = settings.locations.get(source.id()) {
            return is_library(source, chosen).then(|| chosen.clone());
        }
        self.candidates(source)
            .into_iter()
            .find(|folder| is_library(source, folder))
    }

    fn candidates(&self, source: Source) -> Vec<PathBuf> {
        let (data, config) = (&self.data, &self.config);
        match source {
            Source::Steam => vec![
                self.home.join(".steam/steam"),
                data.join("Steam"),
                self.flatpak_app("com.valvesoftware.Steam")
                    .join("data/Steam"),
            ],
            Source::Lutris => {
                vec![
                    self.flatpak_app("net.lutris.Lutris").join("data/lutris"),
                    data.join("lutris"),
                ]
            }
            Source::Faugus => {
                let flatpak = self.flatpak_app(launchers::FAUGUS_FLATPAK);
                vec![
                    flatpak.join("data/faugus-launcher"),
                    data.join("faugus-launcher"),
                    // Before Faugus moved its files to the data folder
                    flatpak.join("config/faugus-launcher"),
                    config.join("faugus-launcher"),
                ]
            }
            Source::Heroic => vec![
                config.join("heroic"),
                self.flatpak_app("com.heroicgameslauncher.hgl")
                    .join("config/heroic"),
            ],
            Source::Bottles => vec![
                self.flatpak_app("com.usebottles.bottles")
                    .join("data/bottles"),
                data.join("bottles"),
            ],
            Source::Itch => {
                vec![
                    self.flatpak_app("io.itch.itch").join("config/itch"),
                    config.join("itch"),
                ]
            }
            Source::Legendary => vec![config.join("legendary")],
            Source::Retroarch => vec![
                self.flatpak_app("org.libretro.RetroArch")
                    .join("config/retroarch"),
                config.join("retroarch"),
            ],
            Source::Flatpak | Source::Desktop => Vec::new(),
        }
    }
}

/// Whether a folder is the one of the library of a launcher.
pub fn is_library(source: Source, folder: &Path) -> bool {
    let file = match source {
        Source::Steam => "steamapps/libraryfolders.vdf",
        Source::Lutris => "pga.db",
        Source::Faugus => "games.json",
        Source::Heroic => "config.json",
        Source::Bottles => "library.yml",
        Source::Itch => "db/butler.db",
        Source::Legendary => "installed.json",
        Source::Retroarch => "retroarch.cfg",
        Source::Flatpak | Source::Desktop => return false,
    };
    folder.join(file).is_file()
}

/// An image to make the cover of a game from.
#[derive(Clone, Debug, PartialEq)]
pub enum Image {
    Cover(PathBuf),
    /// Shown smaller, over a background made of its colors.
    Icon(PathBuf),
}

impl Image {
    fn cover(path: PathBuf) -> Option<Self> {
        path.is_file().then_some(Self::Cover(path))
    }
}

#[derive(Clone, Debug)]
pub struct Found {
    pub game: Game,
    pub image: Option<Image>,
}

/// What reading a launcher gave.
#[derive(Debug, Default)]
pub struct Scan {
    pub found: Vec<Found>,
    /// Sources (`steam`, `heroic_gog`...) that were read whole: a game of theirs that was not
    /// found is not there anymore.
    pub complete: Vec<String>,
    /// Games that are there but are not imported, like one that is being updated.
    pub present: HashSet<String>,
    /// What the user should know.
    pub problems: Vec<String>,
}

impl Scan {
    fn add(&mut self, game: Game, image: Option<Image>) {
        if !not_games::is_not_a_game_name(&game.name) {
            self.add_unfiltered(game, image);
        }
    }

    fn add_unfiltered(&mut self, game: Game, image: Option<Image>) {
        if game.has_safe_id() && !game.name.trim().is_empty() {
            self.found.push(Found { game, image });
        }
    }

    fn problem(&mut self, source: &str, what: impl std::fmt::Display) {
        self.problems.push(format!("{source}: {what}"));
    }
}

/// Read a launcher. Blocks: call it from a worker. `now` is the date new games get.
pub fn scan(source: Source, settings: &ImportSettings, places: &Places, now: i64) -> Scan {
    let mut scan = Scan::default();
    if !settings.is_enabled(source) {
        return scan;
    }
    match source {
        Source::Flatpak => desktop::flatpak(settings, places, now, &mut scan),
        Source::Desktop => desktop::entries(places, now, &mut scan),
        _ => {
            let Some(root) = places.locate(source, settings) else {
                if let Some(chosen) = settings.locations.get(source.id()) {
                    let name = crate::platform::source_name(source.id());
                    scan.problem(name, format_args!("{} is not available", chosen.display()));
                }
                return scan;
            };
            let read = match source {
                Source::Steam => steam::read,
                Source::Heroic => heroic::read,
                Source::Lutris => launchers::lutris,
                Source::Faugus => launchers::faugus,
                Source::Bottles => launchers::bottles,
                Source::Itch => launchers::itch,
                Source::Legendary => launchers::legendary,
                _ => launchers::retroarch,
            };
            read(
                &Reader {
                    root: &root,
                    settings,
                    places,
                    now,
                },
                &mut scan,
            );
        }
    }
    scan
}

/// What the functions that read a launcher get.
struct Reader<'a> {
    root: &'a Path,
    settings: &'a ImportSettings,
    places: &'a Places,
    now: i64,
}

impl Reader<'_> {
    fn is_flatpak(&self) -> bool {
        self.root.starts_with(self.places.home.join(".var/app"))
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// One word of a command line.
fn quote(word: &str) -> String {
    // Fails only for a NUL, which no command can have
    shlex::try_quote(word).map(String::from).unwrap_or_default()
}

/// What an import changes in the library.
#[derive(Debug, Default)]
pub struct Plan {
    pub add: Vec<Found>,
    /// Games that were missing and are installed again, with everything they had.
    pub back: Vec<Game>,
    /// Games that are not installed anymore.
    pub gone: Vec<Game>,
    /// Games imported before emulators were recognized.
    pub learn: Vec<Game>,
}

/// Compare what was found with every game that has a file, removed ones included.
pub fn plan(scans: Vec<Scan>, known: Vec<Game>, remove_missing: bool) -> Plan {
    let mut plan = Plan::default();
    let mut present = HashSet::new();
    let mut complete = Vec::new();
    let known: HashMap<String, Game> = known
        .into_iter()
        .map(|game| (game.game_id.clone(), game))
        .collect();

    for scan in scans {
        present.extend(scan.present);
        complete.extend(scan.complete);
        for found in scan.found {
            if !present.insert(found.game.game_id.clone()) {
                continue;
            }
            match known.get(&found.game.game_id) {
                None => plan.add.push(found),
                Some(game) if game.removed && game.missing => {
                    plan.back.push(Game {
                        removed: false,
                        missing: false,
                        ..game.clone()
                    });
                }
                Some(game) if game.is_listed() && found.game.emulator.is_some() => {
                    let (emulator, console) = (found.game.emulator, found.game.console);
                    if (&game.emulator, &game.console) != (&emulator, &console) {
                        plan.learn.push(Game {
                            emulator,
                            console,
                            ..game.clone()
                        });
                    }
                }
                // Already there, or removed by the user, who does not want it back
                Some(_) => {}
            }
        }
    }

    if remove_missing {
        let is_complete = |source: &str| {
            complete.iter().any(|whole| {
                source
                    .strip_prefix(whole.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
            })
        };
        plan.gone = known
            .into_values()
            .filter(|game| game.is_listed() && game.source != "imported")
            .filter(|game| !present.contains(&game.game_id) && is_complete(&game.source))
            .map(|game| Game {
                removed: true,
                missing: true,
                ..game
            })
            .collect();
    }
    plan
}
