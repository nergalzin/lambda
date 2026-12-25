//! A game and its file, in the format of Cartridges and Gamerdeck.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// The newest version of the file format this app understands.
pub const SPEC_VERSION: f64 = 1.5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub game_id: String,
    pub source: String,
    pub name: String,
    #[serde(deserialize_with = "command")]
    pub executable: String,
    #[serde(default)]
    pub developer: Option<String>,
    #[serde(default, deserialize_with = "timestamp")]
    pub added: i64,
    #[serde(default, deserialize_with = "timestamp")]
    pub last_played: i64,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub removed: bool,
    #[serde(default)]
    pub blacklisted: bool,
    /// Removed by an import because its launcher does not have it anymore, not
    /// by the user: it comes back when it is installed again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// The user deleted the cover: imports don't bring it back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_cover: bool,
    /// The user chose the cover: it is not replaced by a downloaded one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_cover: bool,
    /// The user chose the image behind the game: it goes before every other one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_background: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favorite: bool,
    /// The names of the collections it is in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<String>,
    /// The emulator that runs the game and its console (see `emulators`).
    #[serde(default)]
    pub emulator: Option<String>,
    #[serde(default)]
    pub console: Option<String>,
    #[serde(default)]
    pub version: f64,
    /// Keys this version does not use, written back untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Game {
    pub fn new(game_id: String, source: &str, name: &str, executable: String, added: i64) -> Self {
        Self {
            game_id,
            source: source.into(),
            name: name.into(),
            executable,
            developer: None,
            added,
            last_played: 0,
            hidden: false,
            removed: false,
            blacklisted: false,
            missing: false,
            no_cover: false,
            own_cover: false,
            own_background: false,
            favorite: false,
            collections: Vec::new(),
            emulator: None,
            console: None,
            version: SPEC_VERSION,
            extra: Map::new(),
        }
    }

    /// Whether the game belongs in the library (hidden games included).
    pub fn is_listed(&self) -> bool {
        !self.removed && !self.blacklisted
    }

    /// The id names files, so it must not be able to leave their folder.
    pub fn has_safe_id(&self) -> bool {
        !self.game_id.is_empty() && !self.game_id.contains(['/', '\0'])
    }
}

/// Old files store the command as a list of arguments.
fn command<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Command {
        Line(String),
        Arguments(Vec<String>),
    }
    match Command::deserialize(deserializer)? {
        Command::Line(line) => Ok(line),
        Command::Arguments(arguments) => {
            shlex::try_join(arguments.iter().map(String::as_str)).map_err(serde::de::Error::custom)
        }
    }
}

/// A date that is missing or not a number must not cost the user the game.
fn timestamp<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value
        .as_i64()
        .or_else(|| value.as_f64().map(|seconds| seconds as i64))
        .unwrap_or(0))
}
