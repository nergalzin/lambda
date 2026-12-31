use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use gtk::glib::DateTime;
use lambda::dates;
use lambda::emulators;
use lambda::game::Game;
use lambda::launch;
use lambda::library::Library;
use lambda::platform::{self, Icon, badge, client_command};
use lambda::query::{Keys, SortMode};
use lambda::settings::Settings;
use serde_json::{Value, json};

fn game(value: Value) -> Game {
    let mut base = json!({"game_id": "x", "source": "steam", "name": "X", "executable": "true"});
    base.as_object_mut()
        .unwrap()
        .extend(value.as_object().unwrap().clone());
    serde_json::from_value(base).unwrap()
}

fn write(root: &Path, name: &str, content: &str) {
    fs::create_dir_all(root.join("games")).unwrap();
    fs::write(root.join("games").join(name), content).unwrap();
}

const VALID: &str = r#"{"game_id":"ok","source":"steam","name":"Ok","executable":"true"}"#;

#[test]
fn bad_files_only_cost_themselves_and_nothing_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "ok.json", VALID);
    write(dir.path(), "truncated.json", r#"{"game_id": "a"#);
    write(dir.path(), "list.json", "[]");
    write(
        dir.path(),
        "no-name.json",
        r#"{"game_id":"a","source":"s","executable":"x"}"#,
    );
    write(
        dir.path(),
        "newer.json",
        &VALID.replace("}", r#","version":9}"#),
    );
    write(
        dir.path(),
        "escape.json",
        &VALID.replace("ok", "../../evil"),
    );
    write(
        dir.path(),
        "removed.json",
        &VALID.replace("}", r#","removed":true}"#),
    );
    write(dir.path(), ".ok.json.tmp", VALID);

    let games = Library::new(dir.path().into()).load();
    assert_eq!(
        games.iter().map(|g| g.game_id.as_str()).collect::<Vec<_>>(),
        ["ok"]
    );
    assert_eq!(fs::read_dir(dir.path().join("games")).unwrap().count(), 8);
}

#[test]
fn saving_keeps_unknown_keys_and_the_python_layout() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::new(dir.path().into());
    let original = game(json!({"emulator": "pcsx2", "future": [1, 2], "version": 1.5}));
    library.save(&original).unwrap();

    assert_eq!(library.load(), [original]);
    let text = fs::read_to_string(dir.path().join("games/x.json")).unwrap();
    assert!(
        text.starts_with("{\n    \"added\": 0,\n    \"blacklisted\": false,"),
        "{text}"
    );
    assert_eq!(fs::read_dir(dir.path().join("games")).unwrap().count(), 1);
}

#[test]
fn saving_refuses_an_id_that_leaves_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let evil = game(json!({"game_id": "../evil"}));
    assert!(Library::new(dir.path().into()).save(&evil).is_err());
}

#[test]
fn odd_values_of_old_files_are_accepted() {
    let old = game(json!({"executable": ["run", "a b"], "added": null, "last_played": 12.9}));
    assert_eq!(old.executable, "run 'a b'");
    assert_eq!((old.added, old.last_played), (0, 12));
}

#[test]
fn first_run_copies_the_old_library_once_and_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("cartridges"), dir.path().join("lambda"));
    write(&old, "ok.json", VALID);
    write(
        &old,
        "gone.json",
        &VALID.replace("}", r#","removed":true}"#),
    );
    fs::create_dir_all(old.join("covers")).unwrap();
    fs::write(old.join("covers/ok.tiff"), "cover").unwrap();
    let candidates = [dir.path().join("missing"), old.clone()];

    let library = Library::new(new.clone());
    library.adopt_first_run(&candidates);
    assert_eq!(library.load_all().len(), 1, "removed games are not copied");
    assert_eq!(
        fs::read_to_string(new.join("covers/ok.tiff")).unwrap(),
        "cover"
    );

    let mut changed = library.load().remove(0);
    changed.last_played = 99;
    library.save(&changed).unwrap();
    library.adopt_first_run(&candidates);
    assert_eq!(library.load()[0].last_played, 99);
    assert_eq!(
        fs::read_to_string(old.join("games/ok.json")).unwrap(),
        VALID
    );
    // No partial copy is left behind
    assert_eq!(fs::read_dir(&new).unwrap().count(), 2);
}

#[test]
fn sort_orders() {
    let games = [
        ("The Witness", 3, 0),
        ("Bayonetta", 1, 50),
        ("Zelda", 2, 0),
        ("abzu", 3, 70),
    ]
    .map(|(name, added, last_played)| {
        Keys::new(&game(
            json!({"name": name, "added": added, "last_played": last_played}),
        ))
    });
    let order = |mode| {
        let mut indexes = [0, 1, 2, 3];
        indexes.sort_by(|a, b| games[*a].compare(&games[*b], mode));
        indexes
    };
    assert_eq!(order(SortMode::AToZ), [3, 1, 0, 2]);
    assert_eq!(order(SortMode::ZToA), [2, 0, 1, 3]);
    assert_eq!(order(SortMode::Newest), [3, 0, 2, 1]);
    assert_eq!(order(SortMode::Oldest), [1, 2, 3, 0]);
    assert_eq!(order(SortMode::LastPlayed), [3, 1, 0, 2]);
    let mut games = games;
    (games[2].playtime, games[1].playtime) = (90, 5);
    let mut indexes = [0, 1, 2, 3];
    indexes.sort_by(|a, b| games[*a].compare(&games[*b], SortMode::MostPlayed));
    assert_eq!(indexes, [2, 1, 3, 0]);
}

#[test]
fn search_looks_at_name_and_developer() {
    let keys = Keys::new(&game(
        json!({"name": "The Witness", "developer": "Thekla, Inc."}),
    ));
    assert!(keys.matches("") && keys.matches("the wit") && keys.matches("thekla"));
    assert!(!keys.matches("zelda"));
}

#[test]
fn a_lone_desktop_entry_is_opened_by_the_desktop() {
    assert_eq!(
        launch::shell_command("'/a b/Game.desktop'"),
        "gio launch '/a b/Game.desktop'"
    );
    for unchanged in [
        "steam steam://rungameid/1",
        "gio launch /a.desktop",
        "it's broken",
    ] {
        assert_eq!(launch::shell_command(unchanged), unchanged);
    }
}

#[test]
fn launching_runs_the_line_in_a_session_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    launch::run("ps -o sid= -p $$ > 'the sid'; echo done > flag", dir.path()).unwrap();
    let start = Instant::now();
    while !dir.path().join("flag").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the command did not run"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let sid: i32 = fs::read_to_string(dir.path().join("the sid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_ne!(sid, unsafe { libc::getsid(0) });
}

#[test]
fn settings_survive_a_restart_and_a_broken_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lambda/settings.json");
    let mut settings = Settings::load(path.clone());
    settings.sort = "a-z".into();
    settings.save().unwrap();
    assert!(Settings::load(path.clone()) == settings);
    // Until 0.5.0 they also had a layout
    let old = json!({"layout": "split", "sort": "z-a", "cover_launches_game": true});
    fs::write(&path, old.to_string()).unwrap();
    let kept = Settings::load(path.clone());
    assert!(kept.sort == "z-a" && kept.cover_launches_game);
    fs::write(&path, "{").unwrap();
    assert_eq!(Settings::load(path).sort, "last_played");
}

#[test]
fn new_ids_skip_the_ones_of_removed_games() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::new(dir.path().into());
    assert_eq!(library.new_id(), "imported_1");
    write(dir.path(), "imported_2.json", VALID);
    write(
        dir.path(),
        "imported_10.json",
        &VALID.replace("}", r#","removed":true}"#),
    );
    write(dir.path(), "imported_x.json", VALID);
    assert_eq!(library.new_id(), "imported_11");
}

#[test]
fn dates_are_told_by_the_calendar() {
    // A Wednesday
    let now = DateTime::from_utc(2026, 12, 23, 1, 0, 0.0).unwrap();
    let told = |year, month, day| {
        dates::describe(
            &DateTime::from_utc(year, month, day, 23, 0, 0.0).unwrap(),
            &now,
        )
    };
    assert_eq!(told(2026, 12, 23), "Today");
    assert_eq!(told(2026, 12, 24), "Today");
    assert_eq!(told(2026, 12, 22), "Yesterday");
    assert!(!["Yesterday", "Last Week"].contains(&told(2026, 12, 21).as_str()));
    assert_eq!(told(2026, 12, 20), "Last Week");
    assert_eq!(told(2026, 12, 14), "Last Week");
    assert_eq!(told(2026, 12, 13), "This Month");
    assert_eq!(told(2026, 11, 30), "Last Month");
    assert_eq!(told(2025, 12, 31), "Last Year");
    assert_eq!(told(2024, 1, 1), "2024");
}

#[test]
fn platforms_and_their_apps() {
    let icon = |source| match badge(&game(json!({"source": source})))?.icon {
        Icon::Named(name) => Some(name),
        Icon::Resource(_) => None,
    };
    assert_eq!(icon("heroic_gog"), Some("gog-source-symbolic"));
    assert_eq!(icon("heroic_epic"), Some("epic-source-symbolic"));
    assert_eq!(icon("lutris_wine"), Some("lutris-source-symbolic"));
    assert_eq!(icon("desktop"), None);
    assert_eq!(platform::base_source("heroic_gog"), "heroic");

    // The console of an emulator goes before the source
    let emulated = game(json!({"source": "desktop", "emulator": "pcsx2", "console": "ps2"}));
    let badge = badge(&emulated).unwrap();
    assert_eq!(badge.client.name, "PCSX2");
    assert!(matches!(badge.icon, Icon::Resource(path) if path.ends_with("playstation.svg")));

    let command = |id, source| client_command(&game(json!({"game_id": id, "source": source})));
    assert_eq!(
        command("steam_460790", "steam").as_deref(),
        Some("xdg-open steam://nav/games/details/460790")
    );
    // Never let an id reach the shell unless it is a number
    assert!(
        !command("steam_1;reboot", "steam")
            .unwrap()
            .contains("reboot")
    );
    assert_eq!(command("legendary_x", "legendary"), None);
    assert_eq!(command("imported_1", "imported"), None);
}

#[test]
fn emulators_are_recognized_behind_wrappers() {
    let detect = |command| emulators::detect(command).map(|found| (found.id, found.console));
    for (command, expected) in [
        (
            "mangohud pcsx2-qt -fullscreen '/games/GT4.iso'",
            ("pcsx2", "ps2"),
        ),
        (
            "/usr/bin/dolphin-emu --exec=game.iso",
            ("dolphin", "gamecube"),
        ),
        (
            "flatpak run --branch=stable org.ppsspp.PPSSPP game.iso",
            ("ppsspp", "psp"),
        ),
        (
            "env MANGOHUD=1 gamemoderun yuzu game.nsp",
            ("yuzu", "switch"),
        ),
        ("melonDS rom.nds", ("melonds", "nds")),
    ] {
        assert_eq!(detect(command), Some(expected), "{command}");
    }
    for command in [
        "launcher /roms/game.iso pcsx2",
        "\"unterminated",
        "",
        "flatpak run",
        "env",
    ] {
        assert_eq!(detect(command), None, "{command}");
    }
}

#[test]
fn the_search_of_gnome() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path().into());
    for (id, name, played, hidden) in [
        ("a", "Portal", 1, false),
        ("b", "Portal 2", 5, false),
        ("c", "Portal Secret", 9, true),
        ("d", "Hades", 7, false),
    ] {
        let mut game = lambda::game::Game::new(id.into(), "imported", name, "true".into(), 1);
        (game.last_played, game.hidden) = (played, hidden);
        game.developer = (id != "d").then(|| "Valve".into());
        library.save(&game).unwrap();
    }
    let search = |text: &str| {
        let words: Vec<_> = text.split(' ').map(str::to_owned).collect();
        lambda::search_provider::search(&library, &words)
    };
    assert_eq!(search("PORTAL"), ["b", "a"]);
    assert_eq!(search("valve 2"), ["b"], "words can be apart");
    assert!(search("secret").is_empty(), "hidden");
}
