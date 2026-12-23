//! The folder with the games (`games/*.json`) and their covers (`covers/`).

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gtk::glib;
use serde::Serialize;

use crate::game::{Game, SPEC_VERSION};
use crate::host;

pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.root.join("covers")
    }

    fn games_dir(&self) -> PathBuf {
        self.root.join("games")
    }

    /// Where Gamerdeck and Cartridges keep their libraries, and, for the Flatpak, where Lambda
    /// installed without it keeps its own.
    pub fn previous_locations() -> Vec<PathBuf> {
        let flatpaks = glib::home_dir().join(".var/app");
        let data = host::data_dir();
        let mut folders = vec![
            data.join("cartridges"),
            flatpaks.join("io.github.nergalzin.Gamerdeck/data/cartridges"),
            flatpaks.join("page.kramo.Cartridges/data/cartridges"),
        ];
        if host::is_sandboxed() {
            folders.insert(0, data.join("lambda"));
        }
        folders
    }

    /// On the first run, start from a copy of the first library found.
    /// The original is only read.
    pub fn adopt_first_run(&self, candidates: &[PathBuf]) {
        if self.games_dir().exists() {
            return;
        }
        let Some(source) = candidates
            .iter()
            .find(|path| has_games(&path.join("games")))
        else {
            return;
        };
        match self.copy_from(source) {
            Ok(()) => eprintln!("Copied the library of {}", source.display()),
            Err(error) => eprintln!("Couldn't copy {}: {error}", source.display()),
        }
    }

    fn copy_from(&self, source: &Path) -> io::Result<()> {
        // The games go last and by a rename: if the copy is interrupted there
        // is no games folder, so the next run starts it again
        copy_files(&source.join("covers"), &self.covers_dir(), |_| true)?;
        let partial = tempfile::tempdir_in(&self.root)?;
        // There a removed game comes back with the next import; here it would not
        let is_kept = |path: &Path| read_game(path).map_or(true, |game| !game.removed);
        copy_files(&source.join("games"), partial.path(), is_kept)?;
        fs::rename(partial.path(), self.games_dir())
    }

    /// Every game that can be shown.
    pub fn load(&self) -> Vec<Game> {
        self.load_all()
            .into_iter()
            .filter(Game::is_listed)
            .collect()
    }

    /// Every game with a file, removed ones included. A bad file only costs its
    /// own game, and nothing is ever deleted here.
    pub fn load_all(&self) -> Vec<Game> {
        let Ok(entries) = fs::read_dir(self.games_dir()) else {
            return Vec::new();
        };
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| is_game_file(path))
            .filter_map(|path| match read_game(&path) {
                Ok(game) => Some(game),
                Err(error) => {
                    eprintln!("Skipping {}: {error}", path.display());
                    None
                }
            })
            .collect()
    }

    /// An id for a game added by hand. Removed games keep their files, so
    /// their numbers are not used again either.
    pub fn new_id(&self) -> String {
        let last = fs::read_dir(self.games_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                name.strip_prefix("imported_")?
                    .strip_suffix(".json")?
                    .parse::<u64>()
                    .ok()
            })
            .max()
            .unwrap_or(0);
        format!("imported_{}", last.saturating_add(1))
    }

    /// Write a game without ever leaving a truncated file behind.
    pub fn save(&self, game: &Game) -> io::Result<()> {
        if !game.has_safe_id() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsafe game id",
            ));
        }
        let folder = self.games_dir();
        fs::create_dir_all(&folder)?;

        // Through a Value, so that the keys come out sorted
        let value = serde_json::to_value(game)?;
        let mut file = tempfile::Builder::new()
            .prefix(".")
            .suffix(".tmp")
            .tempfile_in(&folder)?;
        let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
        value.serialize(&mut serde_json::Serializer::with_formatter(
            &mut file, formatter,
        ))?;
        file.flush()?;
        file.persist(folder.join(format!("{}.json", game.game_id)))?;
        Ok(())
    }
}

fn is_game_file(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
    path.extension() == Some(OsStr::new("json")) && !hidden
}

fn has_games(folder: &Path) -> bool {
    fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|e| is_game_file(&e.path())))
}

fn read_game(path: &Path) -> Result<Game, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let game: Game = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if game.version > SPEC_VERSION {
        return Err(format!("written by a newer version ({})", game.version));
    }
    if !game.has_safe_id() {
        return Err("unsafe game id".into());
    }
    Ok(game)
}

fn copy_files(from: &Path, to: &Path, is_kept: impl Fn(&Path) -> bool) -> io::Result<()> {
    fs::create_dir_all(to)?;
    if !from.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && is_kept(&entry.path()) {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}
