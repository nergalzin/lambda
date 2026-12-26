//! The online services, against a local server.

mod common;

use std::fs;
use std::path::Path;

use common::server::Server;
use gtk::prelude::*;
use lambda::animation;
use lambda::artwork::{self, NewCover};
use lambda::import::Image;
use lambda::online::protondb_reports;
use lambda::online::steamgriddb::{self, Kind, Request};
use lambda::online::{Failure, steam};
use serde_json::json;

const MOVING: &[u8] = include_bytes!("data/moving.webp");
const STILL: &[u8] = include_bytes!("data/still.webp");

fn ok(value: serde_json::Value) -> (u16, Vec<u8>) {
    (200, value.to_string().into_bytes())
}

#[test]
fn reports_of_protondb() {
    let server = Server::new(|path, _, _| match path {
        "/reports/620.json" => ok(json!({
            "app_id": "620", "title": "Portal 2", "total": 300, "works": 200,
            "launch_options": [
                {"text": "-dx11", "problems": [], "reports": 2, "works": 1, "new_key": 1},
                {"text": "A=1", "problems": ["no_command"], "reports": 1, "works": 1},
                {"text": "A=1 -b", "problems": ["no_command"], "reports": 1, "works": 1},
                {"text": "evil", "problems": ["shell"], "reports": 1, "works": 1},
                {"text": "nobody checked it", "reports": 1, "works": 1}
            ],
            "reports": [
                {"time": 5, "works": true, "faults": {"audio": ""}},
                "malformed", {"time": "x"}, {"time": 4, "works": false}
            ]
        })),
        "/reports/7.json" => ok(json!({"app_id": "8", "total": 1, "works": 1})),
        _ => (404, vec![]),
    });
    let folder = tempfile::tempdir().unwrap();
    let services = server.services(folder.path());
    let game = protondb_reports::fetch(&services, "620").unwrap();
    assert_eq!((game.total, game.works), (300, 200));
    let times: Vec<_> = game.reports.iter().map(|report| report.time).collect();
    assert_eq!(times, [5, 4], "a bad report costs only itself");
    let ready: Vec<_> = game.launch_options.iter().map(|o| o.ready()).collect();
    assert_eq!(
        ready,
        [
            Some("-dx11".into()),
            Some("A=1 %command%".into()),
            None,
            None
        ]
    );
    assert!(
        game.launch_options[3]
            .warning()
            .unwrap()
            .contains("commands")
    );
    for id in ["621", "x", "../620", ""] {
        assert_eq!(
            protondb_reports::fetch(&services, id),
            Err(Failure::NotFound)
        );
    }
    assert!(matches!(
        protondb_reports::fetch(&services, "7"),
        Err(Failure::Later(_))
    ));
}

#[test]
fn steam_data() {
    let server = Server::new(|path, _, _| {
        let id = path.split(['=', '&']).nth(1).unwrap().to_owned();
        match id.as_str() {
            "1" => ok(json!({"1": {"success": true, "data":
                {"type": "game", "developers": ["Valve", "Hidden Path"]}}})),
            "2" => ok(json!({"2": {"success": true, "data":
                {"type": "application", "developers": ["Someone"]}}})),
            "3" => ok(json!({"3": {"success": false}})),
            "4" => ok(json!(null)),
            "5" => (429, vec![]),
            _ => (0, vec![]),
        }
    });
    let folder = tempfile::tempdir().unwrap();
    let app = |id| steam::app(&server.services(folder.path()), id);
    let game = app("1").unwrap();
    assert_eq!(game.developer.as_deref(), Some("Valve, Hidden Path"));
    assert!(game.is_game && !app("2").unwrap().is_game);
    assert_eq!(app("3"), Err(Failure::NotFound));
    for id in ["4", "5", "6"] {
        assert!(matches!(app(id), Err(Failure::Later(_))), "{id}");
    }
}

/// SteamGridDB with one Steam game (620) and two games found by name.
fn sgdb(path: &str, key: Option<&str>, address: &str) -> (u16, Vec<u8>) {
    if let Some(image) = path.strip_prefix("/cdn/") {
        return match image {
            "moving" => (200, MOVING.into()),
            "still" => (200, STILL.into()),
            "garbage" => (200, b"garbage".into()),
            _ => (404, vec![]),
        };
    }
    if key != Some("good") {
        return (
            401,
            br#"{"success":false,"errors":["Authentication Required"]}"#.into(),
        );
    }
    let grids = |images: &[&str]| {
        let images: Vec<_> = images
            .iter()
            .map(|image| json!({"url": format!("{address}/cdn/{image}")}))
            .collect();
        ok(json!({"success": true, "data": images}))
    };
    let moving = path.contains("types=animated");
    let path = path.trim_start_matches("/sgdb/").split('?').next().unwrap();
    match path {
        "grids/steam/620" if moving => grids(&["moving"]),
        "grids/steam/620" => grids(&["still"]),
        "search/autocomplete/Two%20Games" => ok(json!({"data": [
            {"id": 1, "name": "Two Games: The Sequel"}, {"id": 2, "name": "TWO GAMES™"}]})),
        "search/autocomplete/Nothing" => ok(json!({"data": []})),
        "search/autocomplete/A%20B" => ok(json!({"data": [{"id": 3, "name": "Something"}]})),
        "grids/game/2" if moving => grids(&[]),
        "grids/game/2" => grids(&["garbage", "gone", "still"]),
        "grids/game/3" => grids(&["garbage"]),
        _ => (404, vec![]),
    }
}

fn cover(
    server: &Server,
    folder: &Path,
    name: &str,
    id: &str,
    animated: bool,
    key: &str,
) -> Result<NewCover, Failure> {
    let request = Request {
        key: key.into(),
        name: name.into(),
        steam_id: Some(id.to_owned()).filter(|id| !id.is_empty()),
        animated,
    };
    steamgriddb::cover(&server.services(folder), &request, folder, 1)
}

#[test]
fn covers_of_steamgriddb() {
    let server = Server::new(sgdb);
    let folder = tempfile::tempdir().unwrap();
    let extension = |name, id, animated| {
        cover(&server, folder.path(), name, id, animated, "good").map(|cover| cover.extension)
    };
    assert_eq!(extension("Portal 2", "620", true), Ok("webp"));
    assert_eq!(server.asked().len(), 2, "its id is enough");
    assert_eq!(extension("Portal 2", "620", false), Ok("tiff"));
    // Nothing for that id: by name. The same name goes before the first result, a still cover
    // is used when there is none that moves, and the ones that can't be used are skipped
    assert_eq!(extension("Two Games", "99", true), Ok("tiff"));
    assert_eq!(extension("Nothing", "", true), Err(Failure::NotFound));
    assert!(matches!(
        extension("A/B", "", false),
        Err(Failure::Later(_))
    ));
    // Nothing is left of the ones that were not installed
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn pictures_to_choose_from() {
    let server = Server::new(|path, key, address| {
        if path.starts_with("/cdn/") {
            return (200, STILL.into());
        }
        if key != Some("good") {
            return (401, vec![]);
        }
        let picture = |name: &str| {
            json!({"url": format!("{address}/cdn/{name}"), "thumb": format!("{address}/cdn/t"),
                "width": 1920, "height": 620})
        };
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        match path {
            "/sgdb/heroes/steam/620" if query.ends_with("page=0") => ok(json!({
                "total": 3, "limit": 2, "data": [picture("a"), {"url": 5}]})),
            "/sgdb/heroes/steam/620" => ok(json!({"total": 3, "limit": 2, "data": [picture("c")]})),
            "/sgdb/grids/steam/620" => ok(json!({"data": []})),
            "/sgdb/search/autocomplete/Portal%202" => {
                ok(json!({"data": [{"id": 9, "name": "Portal 2"}]}))
            }
            "/sgdb/grids/game/9" => ok(json!({"data": [picture("tall")]})),
            _ => (404, vec![]),
        }
    });
    let folder = tempfile::tempdir().unwrap();
    let services = server.services(folder.path());
    let request = |key: &str| Request {
        key: key.into(),
        name: "Portal 2".into(),
        steam_id: Some("620".into()),
        animated: true,
    };
    let first = steamgriddb::pictures(&services, &request("good"), Kind::Background).unwrap();
    // The one that can't be read is left out
    assert_eq!((first.pictures.len(), first.has_more), (1, true));
    let next =
        steamgriddb::more_pictures(&services, "good", &first.game, Kind::Background, 1).unwrap();
    assert!(next.pictures[0].url.ends_with("/cdn/c") && !next.has_more);
    // Nothing for its id: by name
    let covers = steamgriddb::pictures(&services, &request("good"), Kind::Cover).unwrap();
    assert_eq!(covers.game, "game/9");
    assert_eq!(
        steamgriddb::pictures(&services, &request("bad"), Kind::Cover).err(),
        Some(Failure::Denied)
    );
    server.asked();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    steamgriddb::download(&covers.pictures[0].url, &mut file).unwrap();
    assert!(server.asked().iter().all(|asked| asked.key.is_none()));
    let small = lambda::art::thumbnail(file.path(), (31, 10)).unwrap();
    assert_eq!((small.width(), small.height()), (31, 10));
}

#[test]
fn the_key_only_goes_to_steamgriddb() {
    let server = Server::new(sgdb);
    let folder = tempfile::tempdir().unwrap();
    cover(&server, folder.path(), "Two Games", "", false, "good").unwrap();
    for asked in server.asked() {
        assert_eq!(
            asked.key.is_some(),
            asked.path.starts_with("/sgdb/"),
            "{}",
            asked.path
        );
    }
    let denied = cover(&server, folder.path(), "Two Games", "620", true, "bad");
    assert_eq!(denied.err(), Some(Failure::Denied));
    assert_eq!(server.asked().len(), 1, "it does not insist with a bad key");
}

#[test]
fn animations_are_kept_and_still_images_converted() {
    let folder = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    for (name, expected) in [
        ("moving.webp", "webp"),
        ("moving.png", "png"),
        ("moving.gif", "gif"),
        ("still.webp", "tiff"),
    ] {
        // By the content, not by the name
        let file = folder.path().join("download");
        fs::copy(data.join(name), &file).unwrap();
        let cover = artwork::prepare(&Image::Cover(file.clone()), folder.path(), 1).unwrap();
        assert_eq!(cover.extension, expected, "{name}");
        assert!(cover.texture.width() >= 60);
        assert!(lambda::art::load(&file).is_some(), "{name}");
        if expected != "tiff" {
            assert_eq!(fs::read(&cover.file).unwrap(), fs::read(&file).unwrap());
            // Cut in the middle, as an interrupted copy
            let bytes = fs::read(&file).unwrap();
            fs::write(&file, &bytes[..bytes.len() / 4]).unwrap();
            let _ = animation::first_frame(&file);
        }
    }
}
