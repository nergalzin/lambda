use std::cell::RefCell;
use std::ops::ControlFlow;
use std::path::Path;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gio, glib};
use lambda::dates::now;
use lambda::game::Game;
use lambda::import::Places;
use lambda::library::Library;
use lambda::online::Services;
use lambda::settings::Settings;
use lambda::ui::window::MainWindow;
use lambda::{APP_ID, fonts, gamepad, launch, playtime, search_provider, update};

fn library() -> Library {
    Library::new(glib::user_data_dir().join("lambda"))
}

/// Launch a game without opening the window.
fn launch_only(id: &str) -> Result<(), String> {
    let library = library();
    let mut games = library.load().into_iter();
    let game = games
        .find(|game| game.game_id == id)
        .ok_or_else(|| format!("there is no game with the id {id}"))?;
    launch::play(&game, library.root()).map_err(|error| error.to_string())?;
    let played = Game {
        last_played: now(),
        ..game
    };
    library.save(&played).map_err(|error| error.to_string())
}

/// `--track FOLDER ID COMMAND`, which only this app uses (see `playtime`).
fn track() -> Option<glib::ExitCode> {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next()? != "--track" {
        return None;
    }
    let root = arguments.next()?;
    let (id, command) = (arguments.next()?, arguments.next()?);
    let result = playtime::track(
        Path::new(&root),
        id.to_str()?,
        command.to_str()?,
        playtime::SHORTEST,
    );
    if let Err(error) = result {
        eprintln!("Couldn't run the game: {error}");
        return Some(glib::ExitCode::FAILURE);
    }
    Some(glib::ExitCode::SUCCESS)
}

fn main() -> glib::ExitCode {
    update::enter_appimage();
    if let Some(code) = track() {
        return code;
    }
    launch::enable_tracking();
    fonts::load(&glib::user_cache_dir().join("lambda"));
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    let option = |name: &str, kind, description: &str, value| {
        app.add_main_option(
            name,
            0.into(),
            glib::OptionFlags::NONE,
            kind,
            description,
            value,
        );
    };
    option(
        "launch",
        glib::OptionArg::String,
        "Launch a game",
        Some("ID"),
    );
    option(
        "search",
        glib::OptionArg::String,
        "Open with a search",
        Some("TEXT"),
    );
    option("version", glib::OptionArg::None, "Show the version", None);
    option(
        "search-provider",
        glib::OptionArg::None,
        "Answer the search of GNOME",
        None,
    );
    app.connect_handle_local_options(|_, options| {
        if options.contains("version") {
            println!("Lambda {}", update::VERSION);
            return ControlFlow::Break(glib::ExitCode::SUCCESS);
        }
        if options.contains("search-provider") {
            return ControlFlow::Break(search_provider::run(library()));
        }
        ControlFlow::Continue(())
    });

    let current: RefCell<Weak<MainWindow>> = RefCell::default();
    app.connect_command_line(move |app, line| {
        let options = line.options_dict();
        let text = |name| options.lookup::<String>(name).ok().flatten();
        let is_open = app.active_window().is_some();
        let open = current.borrow().upgrade().filter(|_| is_open);
        if let Some(id) = text("launch") {
            match open {
                Some(window) => window.launch_id(&id),
                None => {
                    if let Err(error) = launch_only(&id) {
                        eprintln!("Couldn't launch the game: {error}");
                        return glib::ExitCode::FAILURE;
                    }
                }
            }
            return glib::ExitCode::SUCCESS;
        }
        let window = open.unwrap_or_else(|| {
            let window = open_window(app);
            current.replace(Rc::downgrade(&window));
            window
        });
        window.window.present();
        if let Some(text) = text("search") {
            window.search_for(&text);
        }
        glib::ExitCode::SUCCESS
    });
    let code = app.run();
    update::start_next();
    code
}

fn open_window(app: &adw::Application) -> Rc<MainWindow> {
    let library = library();
    library.adopt_first_run(&Library::previous_locations());
    let settings = Settings::load(glib::user_config_dir().join("lambda/settings.json"));
    let window = MainWindow::new(app, library, settings, Places::current(), Services::real());
    window.listen(gamepad::listen());
    window.present();
    window
}
