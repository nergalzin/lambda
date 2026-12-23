//! Starting games.

use std::borrow::Cow;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use gtk::glib;

use crate::game::Game;
use crate::host;
use crate::playtime::can_track;

/// A game added by hand may be just the path of a desktop entry, which is not
/// a program: it has to be opened by the desktop.
pub fn shell_command(executable: &str) -> Cow<'_, str> {
    if let Some(words) = shlex::split(executable)
        && let [entry] = words.as_slice()
        && entry.to_lowercase().ends_with(".desktop")
        && let Ok(entry) = shlex::try_quote(entry)
    {
        return format!("gio launch {entry}").into();
    }
    executable.into()
}

/// This app, if it can count the time of the games.
static TRACKER: OnceLock<PathBuf> = OnceLock::new();

/// Let `play` count how long games are played, with this same program.
pub fn enable_tracking() {
    if let Ok(app) = std::env::current_exe() {
        let _ = TRACKER.set(app);
    }
}

/// Start a game. `root` is the folder of the library.
pub fn play(game: &Game, root: &Path) -> io::Result<()> {
    // An update while the app is open replaces its file
    let tracker = TRACKER.get().filter(|app| app.exists() && can_track(game));
    let Some(tracker) = tracker else {
        return run(&game.executable, &glib::home_dir());
    };
    let mut command = Command::new(tracker);
    command
        .arg("--track")
        .arg(root)
        .arg(&game.game_id)
        .arg(shell_command(&game.executable).as_ref())
        .current_dir(glib::home_dir());
    spawn(command)
}

/// Run a command line, independent from this app.
pub fn run(executable: &str, folder: &Path) -> io::Result<()> {
    let mut command = host::command("/bin/sh", folder);
    command.arg("-c").arg(shell_command(executable).as_ref());
    spawn(command)
}

fn spawn(mut command: Command) -> io::Result<()> {
    command.stdin(Stdio::null());
    // SAFETY: setsid is async-signal-safe and touches no memory of the parent.
    // A session of its own keeps the game alive when this app or its terminal closes
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    // Collect the exit status, or a zombie stays behind for every game
    std::thread::spawn(move || child.wait());
    Ok(())
}
