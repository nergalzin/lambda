//! Covers made by the community of SteamGridDB. It needs a key of the user.

use std::io::Write;
use std::path::Path;

use serde::Deserialize;

use super::{Failure, IMAGE_LIMIT, Services, escape, get, get_json, normalize_title};
use crate::artwork::{self, NewCover};
use crate::import::Image;

/// How many covers are tried when some can't be used.
const ATTEMPTS: usize = 3;

pub struct Request {
    pub key: String,
    pub name: String,
    pub steam_id: Option<String>,
    /// Look for one that moves first.
    pub animated: bool,
}

#[derive(Deserialize)]
struct List<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Deserialize)]
struct Found {
    id: u64,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct Grid {
    url: String,
}

/// Find a cover, download it and get it ready in `folder`. Blocks.
pub fn cover(
    services: &Services,
    request: &Request,
    folder: &Path,
    scale: i32,
) -> Result<NewCover, Failure> {
    // The id of Steam can't be mistaken; a name can
    if let Some(id) = &request.steam_id {
        match cover_of(services, request, &format!("steam/{id}"), folder, scale) {
            Err(Failure::NotFound) => {}
            result => return result,
        }
    }
    let id = search(services, request)?;
    cover_of(services, request, &format!("game/{id}"), folder, scale)
}

/// Find a wide image for the background, and write it to `file`. Blocks.
pub fn hero(services: &Services, request: &Request, file: &mut impl Write) -> Result<(), Failure> {
    let of = |game: &str| -> Result<Vec<Grid>, Failure> {
        let url = format!(
            "{}/heroes/{game}?dimensions=1920x620,3840x1240&types=static&nsfw=false&humor=false",
            services.sgdb
        );
        let heroes: List<Grid> = get_json(&url, Some(&request.key))?;
        Ok(heroes.data)
    };
    let by_id = match &request.steam_id {
        Some(id) => match of(&format!("steam/{id}")) {
            Err(Failure::NotFound) => vec![],
            result => result?,
        },
        None => vec![],
    };
    let heroes = if by_id.is_empty() {
        of(&format!("game/{}", search(services, request)?))?
    } else {
        by_id
    };
    let hero = heroes.first().ok_or(Failure::NotFound)?;
    let bytes = get(&hero.url, None, IMAGE_LIMIT)?;
    file.write_all(&bytes).map_err(Failure::later)
}

fn search(services: &Services, request: &Request) -> Result<u64, Failure> {
    // It goes in the path, where a slash would mean something else
    let name = escape(request.name.replace('/', " ").trim());
    let url = format!("{}/search/autocomplete/{name}", services.sgdb);
    let found: List<Found> = get_json(&url, Some(&request.key))?;
    let wanted = normalize_title(&request.name);
    let exact = found
        .data
        .iter()
        .find(|game| normalize_title(&game.name) == wanted);
    exact
        .or(found.data.first())
        .map(|game| game.id)
        .ok_or(Failure::NotFound)
}

fn cover_of(
    services: &Services,
    request: &Request,
    game: &str,
    folder: &Path,
    scale: i32,
) -> Result<NewCover, Failure> {
    let kinds: &[&str] = if request.animated {
        &["animated", "static"]
    } else {
        &["static"]
    };
    let mut failure = Failure::NotFound;
    for kind in kinds {
        let url = format!(
            "{}/grids/{game}?dimensions=600x900&types={kind}&nsfw=false&humor=false",
            services.sgdb
        );
        let grids: List<Grid> = match get_json(&url, Some(&request.key)) {
            Err(Failure::NotFound) => continue,
            result => result?,
        };
        for grid in grids.data.iter().take(ATTEMPTS) {
            // The images are somewhere else, which must not get the key
            let image = get(&grid.url, None, IMAGE_LIMIT).and_then(|bytes| {
                let mut file = tempfile::NamedTempFile::new().map_err(Failure::later)?;
                file.write_all(&bytes).map_err(Failure::later)?;
                artwork::prepare(&Image::Cover(file.path().into()), folder, scale)
                    .map_err(Failure::Later)
            });
            match image {
                Ok(cover) => return Ok(cover),
                Err(error) => failure = error,
            }
        }
    }
    Err(failure)
}
