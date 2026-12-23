//! Reading the launchers, and above all what a half read launcher must not do.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use lambda::game::Game;
use lambda::import::{Image, ImportSettings, Places, Scan, Source, plan, scan};
use rusqlite::Connection;
use serde_json::{Value, json};

struct Home {
    folder: tempfile::TempDir,
    settings: ImportSettings,
}

impl Home {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            settings: ImportSettings::default(),
        }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.folder.path().join(path)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn json(&self, path: &str, content: Value) {
        self.write(path, content.to_string());
    }

    fn places(&self) -> Places {
        Places {
            home: self.path(""),
            data: self.path(".local/share"),
            config: self.path(".config"),
            system_data: vec![self.path("usr/share")],
            system_flatpak: self.path("var/lib/flatpak"),
            programs: vec![self.path("bin")],
        }
    }

    fn scan(&self, source: Source) -> Scan {
        scan(source, &self.settings, &self.places(), 7)
    }

    /// Steam with these library folders.
    fn steam(&self, folders: &[&Path]) {
        let paths: String = folders
            .iter()
            .map(|path| format!("\"path\"\t\t\"{}\"\n", path.display()))
            .collect();
        self.write(".steam/steam/steamapps/libraryfolders.vdf", paths);
    }

    fn steam_app(&self, folder: &str, id: u32, name: &str, flags: u32) {
        self.write(
            &format!("{folder}/steamapps/appmanifest_{id}.acf"),
            format!("\"appid\"\t\"{id}\"\n\"name\"\t\"{name}\"\n\"StateFlags\"\t\"{flags}\"\n"),
        );
    }
}

fn names(scan: &Scan) -> BTreeSet<&str> {
    scan.found
        .iter()
        .map(|found| found.game.name.as_str())
        .collect()
}

fn set<const N: usize>(names: [&str; N]) -> BTreeSet<&str> {
    names.into()
}

fn known(id: &str, source: &str) -> Game {
    Game::new(id.into(), source, id, "true".into(), 1)
}

fn ids<'a>(games: impl IntoIterator<Item = &'a Game>) -> BTreeSet<&'a str> {
    games
        .into_iter()
        .map(|game| game.game_id.as_str())
        .collect()
}

const STEAM: &str = ".steam/steam";

#[test]
fn an_unplugged_disk_does_not_remove_its_games() {
    let home = Home::new();
    let disk = home.path("disk");
    home.steam(&[&home.path(STEAM), &disk]);
    home.steam_app(STEAM, 10, "Here", 4);
    home.steam_app("disk", 20, "On The Disk", 4);
    let library = vec![
        known("steam_10", "steam"),
        known("steam_20", "steam"),
        known("steam_30", "steam"),
    ];

    // Everything is there: only the one that was uninstalled goes
    let gone = plan(vec![home.scan(Source::Steam)], library.clone(), true).gone;
    assert_eq!(ids(&gone), set(["steam_30"]));
    assert!(gone[0].removed && gone[0].missing);

    fs::rename(&disk, home.path("unplugged")).unwrap();
    let scan = home.scan(Source::Steam);
    assert_eq!(names(&scan), set(["Here"]));
    assert!(
        scan.problems[0].contains("disk is not available"),
        "{:?}",
        scan.problems
    );
    assert!(plan(vec![scan], library, true).gone.is_empty());
}

#[test]
fn steam_games_being_updated_stay() {
    let home = Home::new();
    home.steam(&[&home.path(STEAM)]);
    home.steam_app(STEAM, 10, "Updating", 1026);
    home.steam_app(STEAM, 11, "Proton 9.0", 4);
    let scan = home.scan(Source::Steam);
    assert!(scan.found.is_empty());
    let plan = plan(vec![scan], vec![known("steam_10", "steam")], true);
    assert!(plan.gone.is_empty());
}

#[test]
fn a_broken_steam_manifest_costs_nothing_else() {
    let home = Home::new();
    home.steam(&[&home.path(STEAM)]);
    home.steam_app(STEAM, 10, "Fine", 4);
    home.write(
        ".steam/steam/steamapps/appmanifest_20.acf",
        "\"appid\" \"20",
    );
    let scan = home.scan(Source::Steam);
    assert_eq!(names(&scan), set(["Fine"]));
    assert!(
        scan.complete.is_empty(),
        "it is not known which game that was"
    );
}

#[test]
fn steam_covers_are_found_in_both_places() {
    let home = Home::new();
    home.steam(&[&home.path(STEAM)]);
    let cache = ".steam/steam/appcache/librarycache";
    home.steam_app(STEAM, 10, "Old", 4);
    home.write(&format!("{cache}/10/library_600x900.jpg"), "x");
    home.steam_app(STEAM, 20, "New", 4);
    home.write(&format!("{cache}/20/0a1b/library_600x900.jpg"), "x");
    home.steam_app(STEAM, 30, "None", 4);
    let scan = home.scan(Source::Steam);
    let with_cover = scan.found.iter().filter(|found| found.image.is_some());
    assert_eq!(
        ids(with_cover.map(|found| &found.game)),
        set(["steam_10", "steam_20"])
    );
}

#[test]
fn a_bad_retroarch_entry_costs_only_itself() {
    let home = Home::new();
    home.write(
        ".config/retroarch/retroarch.cfg",
        "playlist_directory = \":/lists\"\n",
    );
    let game =
        |name: &str| json!({"path": format!("/r/{name}"), "label": name, "core_path": "/c.so"});
    home.json(
        ".config/retroarch/lists/SNES.lpl",
        json!({"items": [
            game("a"),
            {"path": "/r/b", "label": "b"},
            {"label": "no path"},
            game("c"),
            game("d; reboot"),
        ]}),
    );
    home.write(".config/retroarch/lists/Broken.lpl", "{");
    let scan = home.scan(Source::Retroarch);
    assert_eq!(names(&scan), set(["a", "c", "d; reboot"]));
    assert!(scan.complete.is_empty());
    // One without a core, one unreadable playlist
    assert_eq!(scan.problems.len(), 2, "{:?}", scan.problems);
    assert_eq!(scan.present.len(), 1);
    let command = &scan
        .found
        .iter()
        .find(|found| found.game.name == "d; reboot")
        .unwrap()
        .game;
    assert_eq!(command.executable, "retroarch -L /c.so '/r/d; reboot'");
}

#[test]
fn heroic_stores_are_read_apart() {
    let mut home = Home::new();
    let game = |id: &str| json!({"app_name": id, "title": id, "runner": "x", "art_square": ""});
    home.json(".config/heroic/config.json", json!({}));
    home.json(
        ".config/heroic/store_cache/gog_library.json",
        json!({"games": [game("g1"), game("g2"), {}]}),
    );
    home.json(
        ".config/heroic/gog_store/installed.json",
        json!({"installed": [{"appName": "g1"}]}),
    );
    home.write(".config/heroic/store_cache/legendary_library.json", "{");
    home.json(".config/heroic/store_cache/nile_library.json", json!({}));
    home.json(
        ".config/heroic/sideload_apps/library.json",
        json!({"games": [game("s1")]}),
    );

    let scan = home.scan(Source::Heroic);
    assert_eq!(names(&scan), set(["g1", "s1"]));
    assert_eq!(scan.complete, ["heroic_sideload"]);
    assert_eq!(
        scan.problems.len(),
        1,
        "a store without an account is not one: {:?}",
        scan.problems
    );

    home.settings.heroic_sideload = false;
    let scan = home.scan(Source::Heroic);
    assert!(
        plan(
            vec![scan],
            vec![known("heroic_sideload_s1", "heroic_sideload")],
            true
        )
        .gone
        .is_empty()
    );
}

#[test]
fn lutris_games_that_are_not_wanted_are_not_gone() {
    let mut home = Home::new();
    fs::create_dir_all(home.path(".local/share/lutris")).unwrap();
    let database = Connection::open(home.path(".local/share/lutris/pga.db")).unwrap();
    // Not checkpointed: the games are still in the journal, like with Lutris open
    database.pragma_update(None, "journal_mode", "wal").unwrap();
    database
        .execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, slug TEXT, runner TEXT,
                                 installed INTEGER, configpath TEXT);
             CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT);
             CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);
             INSERT INTO games VALUES (1, 'Diablo II', 'd2', 'wine', 1, 'x'),
                                      (2, 'From Steam', 's', 'steam', 1, 'x'),
                                      (3, 'Uninstalled', 'u', 'wine', 0, 'x'),
                                      (4, 'Epic Games Store', 'e', 'wine', 1, 'x');
             INSERT INTO categories VALUES (1, 'favorite'), (2, '.hidden');
             INSERT INTO games_categories VALUES (1, 1), (1, 2);",
        )
        .unwrap();
    let scan = home.scan(Source::Lutris);
    assert_eq!(names(&scan), set(["Diablo II"]));
    assert!(scan.found[0].game.hidden);
    let library = vec![
        known("lutris_steam_2", "lutris_steam"),
        known("lutris_wine_3", "lutris_wine"),
    ];
    assert_eq!(
        ids(&plan(vec![scan], library, true).gone),
        set(["lutris_wine_3"])
    );

    home.settings.lutris_steam = true;
    assert_eq!(
        names(&home.scan(Source::Lutris)),
        set(["Diablo II", "From Steam"])
    );

    drop(database);
    home.write(
        ".local/share/lutris/pga.db",
        "garbage, and long enough to be read as a header",
    );
    let scan = home.scan(Source::Lutris);
    assert!(
        scan.complete.is_empty() && scan.problems.len() == 1,
        "{scan:?}"
    );
}

#[test]
fn a_bad_entry_costs_only_itself_in_the_other_launchers() {
    let home = Home::new();
    home.json(
        ".local/share/faugus-launcher/games.json",
        json!([{"gameid": "a", "title": "A"}, {"gameid": "b"}, 5, {"gameid": "../c", "title": "C"}]),
    );
    home.write(
        ".local/share/bottles/library.yml",
        "1: {id: a, name: A, bottle: {name: My Bottle, path: b}, thumbnail: null}\n2: {id: b}\n",
    );
    home.json(
        ".config/legendary/installed.json",
        json!({"a": {"app_name": "a", "title": "A"}, "b": {}, "c": {"app_name": "c", "title": "C", "is_dlc": true}}),
    );
    for source in [Source::Faugus, Source::Bottles, Source::Legendary] {
        let scan = home.scan(source);
        assert_eq!(names(&scan), set(["A"]), "{source:?}");
        assert!(scan.complete.is_empty(), "{source:?}");
    }
    let bottles = home.scan(Source::Bottles);
    assert_eq!(
        bottles.found[0].game.executable,
        "xdg-open 'bottles:run/My Bottle/A'"
    );
}

#[test]
fn desktop_entries_of_the_user_hide_the_ones_of_the_system() {
    let home = Home::new();
    let entry = |extra: &str| {
        format!("[Desktop Entry]\nType=Application\nName=Tux\nExec=tux\nCategories=Game;\n{extra}")
    };
    home.write("usr/share/applications/tux.desktop", entry(""));
    home.write(
        "usr/share/applications/no-program.desktop",
        entry("TryExec=missing\n"),
    );
    home.write("usr/share/applications/broken.desktop", "not an entry");
    home.write("usr/share/icons/hicolor/48x48/apps/tux.png", "x");
    home.write("usr/share/icons/hicolor/256x256/apps/tux.png", "x");
    assert_eq!(
        ids(home.scan(Source::Desktop).found.iter().map(|f| &f.game)),
        set(["desktop_tux"])
    );

    home.write("usr/share/applications/tux.desktop", entry("Icon=tux\n"));
    let icon = home.path("usr/share/icons/hicolor/256x256/apps/tux.png");
    assert_eq!(
        home.scan(Source::Desktop).found[0].image,
        Some(Image::Icon(icon))
    );

    home.write(
        ".local/share/applications/tux.desktop",
        entry("Hidden=true\n"),
    );
    assert!(home.scan(Source::Desktop).found.is_empty());
}

#[test]
fn a_chosen_folder_is_not_replaced_by_another() {
    let mut home = Home::new();
    home.json(
        ".local/share/faugus-launcher/games.json",
        json!([{"gameid": "other", "title": "Other"}]),
    );
    home.settings
        .locations
        .insert("faugus".into(), home.path("disk/faugus"));
    let scan = home.scan(Source::Faugus);
    assert!(scan.found.is_empty() && scan.complete.is_empty());
    assert!(scan.problems[0].contains("not available"));

    home.settings.disabled.insert("faugus".into());
    assert!(home.scan(Source::Faugus).problems.is_empty());
}

#[test]
fn plans() {
    let mut home = Home::new();
    home.json(
        ".local/share/faugus-launcher/games.json",
        json!(["new", "had", "removed", "missing"].map(|id| json!({"gameid": id, "title": id}))),
    );
    let mut removed = known("faugus_removed", "faugus");
    removed.removed = true;
    let mut missing = known("faugus_missing", "faugus");
    (missing.removed, missing.missing, missing.last_played) = (true, true, 99);
    let library = vec![
        known("faugus_had", "faugus"),
        removed,
        missing,
        known("faugus_uninstalled", "faugus"),
        known("steam_1", "steam"),
        known("imported_1", "imported"),
    ];

    let result = plan(vec![home.scan(Source::Faugus)], library.clone(), true);
    assert_eq!(
        ids(result.add.iter().map(|found| &found.game)),
        set(["faugus_new"])
    );
    // What the user removed stays removed; what was uninstalled comes back as it was
    assert_eq!(ids(&result.back), set(["faugus_missing"]));
    assert_eq!(
        (result.back[0].last_played, result.back[0].removed),
        (99, false)
    );
    // Only from the launcher that was read
    assert_eq!(ids(&result.gone), set(["faugus_uninstalled"]));

    assert!(
        plan(vec![home.scan(Source::Faugus)], library.clone(), false)
            .gone
            .is_empty()
    );
    home.settings.disabled.insert("faugus".into());
    let off = plan(vec![home.scan(Source::Faugus)], library, true);
    assert!(off.gone.is_empty() && off.add.is_empty());
}

#[test]
fn games_learn_their_emulator() {
    let home = Home::new();
    home.write(
        ".local/share/applications/gt4.desktop",
        "[Desktop Entry]\nName=GT4\nExec=pcsx2-qt gt4.iso\nCategories=Game;\n",
    );
    let had = known("desktop_gt4", "desktop");
    let learn = plan(vec![home.scan(Source::Desktop)], vec![had], true).learn;
    assert_eq!(learn[0].console.as_deref(), Some("ps2"));
    assert_eq!(learn[0].added, 1);
    assert!(
        plan(vec![home.scan(Source::Desktop)], learn, true)
            .learn
            .is_empty()
    );
}

#[test]
fn play_time_of_the_launchers_and_of_lambda() {
    let mut home = Home::new();
    home.steam(&[&home.path(STEAM)]);
    let config = |minutes: u32| {
        format!(
            "\"UserLocalConfigStore\"\n{{\n\"Software\"\n{{\n\"Valve\"\n{{\n\"Steam\"\n{{\n\"apps\"\n{{\n\"10\"\n{{\n\
             \"LastPlayed\" \"1\"\n\"Playtime2wks\" \"3\"\n\"Playtime\" \"{minutes}\"\n\"cloud\"\n{{\n\"Playtime\" \"9\"\n}}\n}}\n\
             \"20\"\n{{\n\"Playtime\" \"0\"\n}}\n}}\n}}\n}}\n}}\n\"Other\"\n{{\n\"30\"\n{{\n\"Playtime\" \"7\"\n}}\n}}\n}}\n"
        )
    };
    home.write(".steam/steam/userdata/1/config/localconfig.vdf", config(5));
    std::thread::sleep(std::time::Duration::from_millis(20));
    home.write(
        ".steam/steam/userdata/2/config/localconfig.vdf",
        config(500),
    );
    home.json(".config/heroic/config.json", json!({}));
    home.json(
        ".config/heroic/store/timestamp.json",
        json!({"g1": {"totalPlayed": 42}, "bad": 1}),
    );
    home.json(
        ".local/share/faugus-launcher/games.json",
        json!([{"gameid": "a", "title": "A", "playtime": 7265}, {"gameid": "b", "title": "B"}]),
    );
    fs::create_dir_all(home.path(".local/share/lutris")).unwrap();
    Connection::open(home.path(".local/share/lutris/pga.db"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, runner TEXT, playtime REAL);
             INSERT INTO games VALUES (1, 'wine', 1.5), (2, 'wine', NULL);",
        )
        .unwrap();
    home.write(
        "library/playtime.jsonl",
        "{\"game_id\":\"desktop_x\",\"start\":1,\"seconds\":90}\n{\"game_id\":\"des\n\
         {\"game_id\":\"desktop_x\",\"start\":2,\"seconds\":150}\n",
    );
    let read =
        |home: &Home| lambda::playtime::read(&home.path("library"), &home.settings, &home.places());
    let found = read(&home);
    for (id, minutes) in [
        ("steam_10", 500),
        ("lutris_wine_1", 90),
        ("faugus_a", 121),
        ("heroic_gog_g1", 42),
        ("desktop_x", 4),
    ] {
        assert_eq!(found.get(id), Some(&minutes), "{id}");
    }
    for id in ["steam_20", "steam_30", "faugus_b", "lutris_wine_2"] {
        assert_eq!(found.get(id), None, "{id}");
    }
    home.settings.disabled.insert("steam".into());
    assert_eq!(read(&home).get("steam_10"), None);
}
