//! What the app remembers between runs.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::import::ImportSettings;
use crate::online::OnlineSettings;

// Not Debug: it has the key of the user
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    path: PathBuf,
    pub sort: String,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub show_sidebar: bool,
    pub exit_after_launch: bool,
    /// Swaps what a card and its button do: play and show the details.
    pub cover_launches_game: bool,
    pub import: ImportSettings,
    pub online: OnlineSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            sort: "last_played".into(),
            width: 1170,
            height: 795,
            maximized: false,
            show_sidebar: false,
            exit_after_launch: false,
            cover_launches_game: false,
            import: ImportSettings::default(),
            online: OnlineSettings::default(),
        }
    }
}

impl Settings {
    /// Missing or broken settings are the default ones.
    pub fn load(path: PathBuf) -> Self {
        let settings: Self = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, ..settings }
    }

    pub fn save(&self) -> io::Result<()> {
        let folder = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.flush()?;
        file.persist(&self.path)?;
        Ok(())
    }
}
