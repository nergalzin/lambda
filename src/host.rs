//! The computer outside of the Flatpak. Without one, everything is where it always is.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use gtk::glib;

/// Where a Flatpak sees the `/usr` of the computer.
const ROOT: &str = "/run/host";

pub fn is_sandboxed() -> bool {
    static SANDBOXED: LazyLock<bool> = LazyLock::new(|| Path::new("/.flatpak-info").exists());
    *SANDBOXED
}

/// A program that runs outside of the sandbox, in this folder.
pub fn command(program: &str, folder: &Path) -> Command {
    if !is_sandboxed() {
        let mut command = Command::new(program);
        command.current_dir(folder);
        return command;
    }
    let mut directory = OsString::from("--directory=");
    directory.push(folder);
    let mut command = Command::new("flatpak-spawn");
    command.arg("--host").arg(directory).arg(program);
    command
}

/// `~/.local/share`, and not the folder the Flatpak has for itself.
pub fn data_dir() -> PathBuf {
    user_dir("HOST_XDG_DATA_HOME", ".local/share", glib::user_data_dir)
}

pub fn config_dir() -> PathBuf {
    user_dir("HOST_XDG_CONFIG_HOME", ".config", glib::user_config_dir)
}

fn user_dir(variable: &str, default: &str, own: fn() -> PathBuf) -> PathBuf {
    if !is_sandboxed() {
        return own();
    }
    match std::env::var_os(variable) {
        Some(folder) if !folder.is_empty() => folder.into(),
        _ => glib::home_dir().join(default),
    }
}

pub fn system_data_dirs() -> Vec<PathBuf> {
    if is_sandboxed() {
        return ["usr/local/share", "usr/share"]
            .map(|path| Path::new(ROOT).join(path))
            .into();
    }
    glib::system_data_dirs()
}

/// The folders with programs.
pub fn programs() -> Vec<PathBuf> {
    if is_sandboxed() {
        let mut folders: Vec<_> = ["usr/local/bin", "usr/bin"]
            .map(|path| Path::new(ROOT).join(path))
            .into();
        folders.push(glib::home_dir().join(".local/bin"));
        return folders;
    }
    std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default()
}

/// The path a file has outside of the sandbox.
pub fn outside(path: &Path) -> PathBuf {
    path.strip_prefix(ROOT)
        .map_or_else(|_| path.into(), |inside| Path::new("/").join(inside))
}

/// The path to read a file of the computer with.
pub fn inside(path: &Path) -> PathBuf {
    match path.strip_prefix("/") {
        Ok(rest) if is_sandboxed() && path.starts_with("/usr") => Path::new(ROOT).join(rest),
        _ => path.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_the_sandbox_do_not_leave_it() {
        let outside = |path| outside(Path::new(path));
        assert_eq!(
            outside("/run/host/usr/share/a.desktop"),
            Path::new("/usr/share/a.desktop")
        );
        assert_eq!(
            outside("/home/me/a.desktop"),
            Path::new("/home/me/a.desktop")
        );
    }
}
