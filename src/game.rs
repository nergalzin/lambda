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
    #[serde(default)]
    pub version: f64,
    /// Keys this version does not use, written back untouched.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Game {
    /// A game added by hand.
    pub fn added_by_hand(game_id: String, added: i64) -> Self {
        Self {
            game_id,
            source: "imported".into(),
            name: String::new(),
            executable: String::new(),
            developer: None,
            added,
            last_played: 0,
            hidden: false,
            removed: false,
            blacklisted: false,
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
