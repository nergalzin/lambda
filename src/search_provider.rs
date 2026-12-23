//! The games in the search of GNOME, which starts this as `lambda --search-provider`.

use std::cell::Cell;
use std::collections::HashMap;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::gdk_pixbuf::{Colorspace, InterpType, Pixbuf};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::artwork;
use crate::covers;
use crate::game::Game;
use crate::library::Library;
use crate::query::{Keys, SortMode};

pub const NAME: &str = "io.github.nergalzin.Lambda.SearchProvider";
pub const PATH: &str = "/io/github/nergalzin/Lambda/SearchProvider";
/// It leaves after this long without questions.
const IDLE: Duration = Duration::from_secs(20);
const ICON: i32 = 64;

const INTERFACE: &str = r#"<node><interface name="org.gnome.Shell.SearchProvider2">
<method name="GetInitialResultSet"><arg type="as" direction="in"/><arg type="as" direction="out"/></method>
<method name="GetSubsearchResultSet"><arg type="as" direction="in"/><arg type="as" direction="in"/><arg type="as" direction="out"/></method>
<method name="GetResultMetas"><arg type="as" direction="in"/><arg type="aa{sv}" direction="out"/></method>
<method name="ActivateResult"><arg type="s" direction="in"/><arg type="as" direction="in"/><arg type="u" direction="in"/></method>
<method name="LaunchSearch"><arg type="as" direction="in"/><arg type="u" direction="in"/></method>
</interface></node>"#;

/// The ids of the games with every word, the ones played last first. Hidden games stay hidden.
pub fn search(library: &Library, words: &[String]) -> Vec<String> {
    let words: Vec<_> = words.iter().map(|word| word.to_lowercase()).collect();
    let mut found: Vec<_> = library
        .load()
        .into_iter()
        .filter(|game| !game.hidden)
        .map(|game| (Keys::new(&game), game.game_id))
        .filter(|(keys, _)| words.iter().all(|word| keys.matches(word)))
        .collect();
    found.sort_by(|(a, _), (b, _)| a.compare(b, SortMode::LastPlayed));
    found.into_iter().map(|(_, id)| id).collect()
}

fn describe(library: &Library, ids: &[String]) -> Vec<HashMap<String, glib::Variant>> {
    let games: HashMap<String, Game> = library
        .load()
        .into_iter()
        .map(|game| (game.game_id.clone(), game))
        .collect();
    ids.iter()
        .filter_map(|id| {
            let game = games.get(id)?;
            let mut about = HashMap::from([
                ("id".to_owned(), id.to_variant()),
                ("name".to_owned(), game.name.to_variant()),
            ]);
            if let Some(developer) = &game.developer {
                about.insert("description".into(), developer.to_variant());
            }
            if let Some(icon) = icon(library, id) {
                about.insert("icon-data".into(), icon);
            }
            Some(about)
        })
        .collect()
}

/// The cover in the middle of a transparent square, as the pixels GNOME asks for.
fn icon(library: &Library, id: &str) -> Option<glib::Variant> {
    let cover = artwork::open(&covers::find(&library.covers_dir(), id)?).ok()?;
    let scale = f64::from(ICON) / f64::from(cover.width().max(cover.height()));
    let side = |length: i32| ((f64::from(length) * scale) as i32).clamp(1, ICON);
    let (width, height) = (side(cover.width()), side(cover.height()));
    let small = cover
        .scale_simple(width, height, InterpType::Bilinear)?
        .add_alpha(false, 0, 0, 0)
        .ok()?;
    let square = Pixbuf::new(Colorspace::Rgb, true, 8, ICON, ICON)?;
    square.fill(0);
    small.copy_area(
        0,
        0,
        width,
        height,
        &square,
        (ICON - width) / 2,
        (ICON - height) / 2,
    );
    let pixels = square.read_pixel_bytes().to_vec();
    Some((ICON, ICON, square.rowstride(), true, 8, 4, pixels).to_variant())
}

/// Open the app itself with these arguments.
fn open_app(arguments: [&str; 2]) {
    let started = std::env::current_exe().and_then(|app| Command::new(app).args(arguments).spawn());
    match started {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => eprintln!("Couldn't open Lambda: {error}"),
    }
}

fn answer(library: &Library, method: &str, question: &glib::Variant) -> Option<glib::Variant> {
    let words = |index| question.try_child_value(index)?.get::<Vec<String>>();
    Some(match method {
        "GetInitialResultSet" => (search(library, &words(0)?),).to_variant(),
        "GetSubsearchResultSet" => (search(library, &words(1)?),).to_variant(),
        "GetResultMetas" => (describe(library, &words(0)?),).to_variant(),
        "ActivateResult" => {
            open_app(["--launch", &question.try_child_value(0)?.get::<String>()?]);
            ().to_variant()
        }
        "LaunchSearch" => {
            open_app(["--search", &words(0)?.join(" ")]);
            ().to_variant()
        }
        _ => return None,
    })
}

pub fn run(library: Library) -> glib::ExitCode {
    let main_loop = glib::MainLoop::new(None, false);
    let library = Rc::new(library);
    let last = Rc::new(Cell::new(Instant::now()));
    let interface = gio::DBusNodeInfo::for_xml(INTERFACE)
        .ok()
        .and_then(|node| node.lookup_interface("org.gnome.Shell.SearchProvider2"))
        .expect("the interface is valid");

    let quit = main_loop.clone();
    let asked = last.clone();
    let owner = gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        // Before having the name: the first question comes right after it
        move |connection, _| {
            let (library, asked) = (library.clone(), asked.clone());
            let object = connection.register_object(PATH, &interface).method_call(
                move |_, _, _, _, method, question, invocation| {
                    asked.set(Instant::now());
                    match answer(&library, method, &question) {
                        Some(answer) => invocation.return_value(Some(&answer)),
                        None => invocation.return_dbus_error(
                            "org.freedesktop.DBus.Error.InvalidArgs",
                            "unexpected question",
                        ),
                    }
                },
            );
            if let Err(error) = object.build() {
                eprintln!("Couldn't answer searches: {error}");
            }
        },
        |_, _| {},
        move |_, _| quit.quit(),
    );
    let quit = main_loop.clone();
    glib::timeout_add_seconds_local(5, move || {
        if last.get().elapsed() > IDLE {
            quit.quit();
        }
        glib::ControlFlow::Continue
    });
    main_loop.run();
    gio::bus_unown_name(owner);
    glib::ExitCode::SUCCESS
}
