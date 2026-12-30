//! What is asked to the internet. Every service is off until the user turns it on, and nothing
//! outside of this folder uses the network.

pub mod ge_proton;
pub mod protondb;
pub mod protondb_reports;
pub mod releases;
pub mod steam;
pub mod steamgriddb;

use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

use gtk::glib;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::game::Game;

const JSON_LIMIT: u64 = 8 * 1024 * 1024;
const IMAGE_LIMIT: u64 = 40 * 1024 * 1024;

#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OnlineSettings {
    /// Show how well games run on Linux.
    pub protondb: bool,
    /// Complete the games of Steam with data of the store.
    pub steam: bool,
    pub sgdb: bool,
    pub sgdb_key: String,
    /// Before the cover of the launcher.
    pub sgdb_prefer: bool,
    pub sgdb_animated: bool,
    /// Look for versions of GE-Proton.
    pub ge_proton: bool,
}

impl OnlineSettings {
    pub fn uses_sgdb(&self) -> bool {
        self.sgdb && !self.sgdb_key.is_empty()
    }
}

/// Where the services are. The tests have their own.
#[derive(Clone, Debug)]
pub struct Services {
    pub steam: String,
    pub protondb: String,
    pub protondb_reports: String,
    pub sgdb: String,
    /// The last version of Lambda
    pub releases: String,
    /// The files of every version start with this
    pub downloads: String,
    /// The versions of GE-Proton, and what their files start with
    pub ge_proton: String,
    pub ge_downloads: String,
    /// The folder of the answers that are kept.
    pub cache: PathBuf,
}

impl Services {
    pub fn real() -> Self {
        Self {
            steam: "https://store.steampowered.com/api".into(),
            protondb: "https://www.protondb.com/api/v1/reports/summaries".into(),
            protondb_reports: "https://nergalzin.github.io/lambda-api-proton/v1/apps".into(),
            sgdb: "https://www.steamgriddb.com/api/v2".into(),
            releases: "https://api.github.com/repos/nergalzin/lambda/releases/latest".into(),
            downloads: "https://github.com/nergalzin/lambda/releases/download/".into(),
            ge_proton:
                "https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=30"
                    .into(),
            ge_downloads: "https://github.com/GloriousEggroll/proton-ge-custom/releases/download/"
                .into(),
            cache: glib::user_cache_dir().join("lambda"),
        }
    }
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// The service does not know it.
    NotFound,
    /// The key is not valid.
    Denied,
    /// The network or the service failed: it may work later.
    Later(String),
}

impl Failure {
    fn later(error: impl ToString) -> Self {
        Self::Later(error.to_string())
    }
}

fn agent(https_only: bool) -> Agent {
    Agent::config_builder()
        .https_only(https_only)
        .http_status_as_error(false)
        .max_redirects(5)
        .timeout_connect(Some(Duration::from_secs(6)))
        .timeout_global(Some(Duration::from_secs(40)))
        .user_agent(concat!("Lambda/", env!("CARGO_PKG_VERSION")))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// Download something. Blocks: call it from a worker.
fn get(url: &str, key: Option<&str>, limit: u64) -> Result<Vec<u8>, Failure> {
    static AGENT: LazyLock<Agent> = LazyLock::new(|| agent(true));
    // The services of the tests are in this computer
    let local = url.starts_with("http://127.0.0.1:").then(|| agent(false));
    let mut request = local.as_ref().unwrap_or(&AGENT).get(url);
    if let Some(key) = key {
        request = request.header("Authorization", format!("Bearer {key}"));
    }
    let mut response = request.call().map_err(Failure::later)?;
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(Failure::later),
        404 => Err(Failure::NotFound),
        401 | 403 if key.is_some() => Err(Failure::Denied),
        status => Err(Failure::Later(format!("HTTP {status}"))),
    }
}

fn get_json<T: for<'de> Deserialize<'de>>(url: &str, key: Option<&str>) -> Result<T, Failure> {
    serde_json::from_slice(&get(url, key, JSON_LIMIT)?).map_err(Failure::later)
}

fn escape(text: &str) -> String {
    glib::Uri::escape_string(text, None, true).into()
}

/// The Steam id of a game imported from Steam.
pub fn steam_id(game: &Game) -> Option<&str> {
    let id = game.game_id.strip_prefix("steam_")?;
    let is_number = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    (game.source == "steam" && is_number).then_some(id)
}

/// To compare titles: only letters and digits, lowercase and without accents.
pub fn normalize_title(title: &str) -> String {
    title
        // Not NFKD: it turns the trademark sign into letters
        .nfd()
        .filter(|character| !is_combining_mark(*character))
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        for (title, expected) in [
            ("Street Fighter™ 6", "street fighter 6"),
            ("Pokémon Red", "pokemon red"),
            ("The Witcher® 3: Wild Hunt", "the witcher 3 wild hunt"),
            ("  Hades  ", "hades"),
            // Two of these must not look the same
            ("東方紅魔郷", "東方紅魔郷"),
            ("™", ""),
        ] {
            assert_eq!(normalize_title(title), expected);
        }
    }
}
