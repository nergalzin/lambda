//! Prints what an import would find, without changing anything: `scan [HOME]`.
//! With a folder, it is read as the home of a user who has nothing else.

use std::path::PathBuf;

use lambda::import::{Image, ImportSettings, Places, Source, scan};
use serde_json::json;

fn main() {
    let places = match std::env::args_os().nth(1).map(PathBuf::from) {
        None => Places::current(),
        Some(home) => Places {
            data: home.join(".local/share"),
            config: home.join(".config"),
            system_data: vec![home.join("usr/share")],
            system_flatpak: home.join("var/lib/flatpak"),
            home,
            ..Places::current()
        },
    };
    for source in Source::ALL {
        let scan = scan(source, &ImportSettings::default(), &places, 0);
        for found in scan.found {
            let game = found.game;
            let (kind, image) = match found.image {
                None => ("", PathBuf::new()),
                Some(Image::Cover(path)) => ("cover", path),
                Some(Image::Icon(path)) => ("icon", path),
            };
            println!(
                "{}",
                json!([
                    game.source,
                    game.game_id,
                    game.name,
                    game.executable,
                    game.hidden,
                    game.developer,
                    game.last_played,
                    game.emulator,
                    game.console,
                    kind,
                    image
                ])
            );
        }
        eprintln!(
            "{}: read whole {:?}, also there {:?}, problems {:?}",
            source.id(),
            scan.complete,
            scan.present,
            scan.problems
        );
    }
}
