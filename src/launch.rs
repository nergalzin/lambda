//! Starting games.

use std::borrow::Cow;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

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

/// Run a command line of a game, independent from this app.
pub fn run(executable: &str, folder: &Path) -> io::Result<()> {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(shell_command(executable).as_ref())
        .current_dir(folder)
        .stdin(Stdio::null());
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
