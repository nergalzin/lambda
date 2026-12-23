//! The data the Steam store has about its games.

use std::collections::HashMap;

use serde::Deserialize;

use super::{Failure, Services, get_json};

#[derive(Debug, PartialEq)]
pub struct App {
    pub developer: Option<String>,
    /// `false` only when the store says that it is something else.
    pub is_game: bool,
}

#[derive(Deserialize)]
struct Answer {
    success: bool,
    #[serde(default)]
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    developers: Vec<String>,
}

/// `NotFound` is also what the store says about a game that is not sold anymore.
pub fn app(services: &Services, id: &str) -> Result<App, Failure> {
    let url = format!(
        "{}/appdetails?appids={id}&filters=basic,developers",
        services.steam
    );
    let mut answers: HashMap<String, Answer> = get_json(&url, None)?;
    let data = answers
        .remove(id)
        .filter(|answer| answer.success)
        .and_then(|answer| answer.data)
        .ok_or(Failure::NotFound)?;
    let developer = data.developers.join(", ");
    Ok(App {
        developer: Some(developer).filter(|developer| !developer.trim().is_empty()),
        is_game: matches!(data.kind.as_str(), "" | "game" | "demo" | "mod"),
    })
}
