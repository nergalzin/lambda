//! The reports of ProtonDB, from <https://github.com/nergalzin/lambda-api-proton>, which turns the
//! monthly export of ProtonDB into a file per game.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::{Failure, Services, get_json};

#[derive(Clone, Debug, PartialEq)]
pub struct GameReports {
    pub total: u64,
    pub works: u64,
    /// The ones that worked for more people first
    pub launch_options: Vec<LaunchOption>,
    /// The newest ones
    pub reports: Vec<Report>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct LaunchOption {
    pub text: String,
    /// Why it can't be applied without reading it. Without this it is not trusted
    pub problems: Vec<String>,
    pub reports: u64,
    pub works: u64,
}

impl LaunchOption {
    /// What can be given to Steam, which runs it in a shell: anyone can write a report.
    pub fn ready(&self) -> Option<String> {
        match self.problems.as_slice() {
            [] => Some(self.text.clone()),
            // Only variables: Steam needs to know where the game goes
            [problem]
                if problem == "no_command"
                    && self
                        .text
                        .split_whitespace()
                        .all(|word| word.contains('=') && !word.starts_with('-')) =>
            {
                Some(format!("{} %command%", self.text))
            }
            _ => None,
        }
    }

    pub fn warning(&self) -> Option<&'static str> {
        if self.ready().is_some() {
            return None;
        }
        let has = |name: &str| self.problems.iter().any(|problem| problem == name);
        Some(if has("text") {
            "This is an explanation, not launch options"
        } else if has("shell") {
            "It runs commands in your computer: read it before you use it"
        } else if has("unknown_program") {
            "It starts another program: read it before you use it"
        } else if has("uses_files") {
            "It uses files or folders that may not be in your computer"
        } else {
            "It has to be changed before you use it"
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Report {
    pub time: i64,
    pub works: bool,
    pub variant: String,
    pub proton: String,
    pub launch_options: String,
    pub tweaks: Vec<String>,
    pub tweak_notes: String,
    /// Each kind of problem, with what was said about it
    pub faults: BTreeMap<String, String>,
    pub summary: String,
    pub notes: String,
    pub device: String,
    pub os: String,
    pub cpu: String,
    pub gpu: String,
    pub driver: String,
    pub ram: String,
}

#[derive(Deserialize)]
struct Answer {
    app_id: String,
    total: u64,
    works: u64,
    #[serde(default)]
    launch_options: Vec<Value>,
    #[serde(default)]
    reports: Vec<Value>,
}

/// Blocks: call it from a worker.
pub fn fetch(services: &Services, app_id: &str) -> Result<GameReports, Failure> {
    if app_id.is_empty() || !app_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Failure::NotFound);
    }
    let answer: Answer = get_json(
        &format!("{}/{app_id}.json", services.protondb_reports),
        None,
    )?;
    if answer.app_id != app_id {
        return Err(Failure::later("these are the reports of another game"));
    }
    Ok(GameReports {
        total: answer.total,
        works: answer.works,
        launch_options: each(answer.launch_options),
        reports: each(answer.reports),
    })
}

/// A bad entry only costs itself.
fn each<T: for<'de> Deserialize<'de>>(values: Vec<Value>) -> Vec<T> {
    values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect()
}
