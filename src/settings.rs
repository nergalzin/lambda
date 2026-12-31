//! What the app remembers between runs.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::import::ImportSettings;
use crate::online::OnlineSettings;

/// How the main menu looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MainMenu {
    /// With a drawing of each layout, and every order in view
    #[default]
    Panel,
    /// Small, with icons
    Compact,
}

/// Where the preferences open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreferencesPlace {
    /// In the place of the library
    #[default]
    Page,
    /// At its side, without hiding it
    Panel,
}

/// When to show what the buttons of the controller do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintMode {
    /// While a controller is in use
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HintStyle {
    /// The symbols of the controller in use
    #[default]
    Auto,
    Xbox,
    Playstation,
}

/// How the library is arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// The game takes the window, over a row with the others
    #[default]
    Stage,
    /// The game on the left, a grid on the right
    Split,
    /// The game on top, a grid below
    Scroll,
}

impl Layout {
    pub const ALL: [(Self, &str, &str); 3] = [
        (Self::Stage, "stage", "Stage"),
        (Self::Split, "split", "Split"),
        (Self::Scroll, "scroll", "Scroll"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let mut all = Self::ALL.iter();
        all.find(|(_, known, _)| *known == id)
            .map(|(layout, ..)| *layout)
    }
}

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
    pub layout: Layout,
    /// Look for a new version when the app starts.
    pub check_updates: bool,
    pub exit_after_launch: bool,
    /// One click on a cover plays the game, and not two.
    pub cover_launches_game: bool,
    pub main_menu: MainMenu,
    pub preferences: PreferencesPlace,
    pub hint_mode: HintMode,
    pub hint_style: HintStyle,
    pub import: ImportSettings,
    pub online: OnlineSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            sort: "last_played".into(),
            width: 1170,
            height: 900,
            maximized: false,
            layout: Layout::Stage,
            check_updates: false,
            exit_after_launch: false,
            cover_launches_game: false,
            main_menu: MainMenu::Panel,
            preferences: PreferencesPlace::Page,
            hint_mode: HintMode::Auto,
            hint_style: HintStyle::Auto,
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
