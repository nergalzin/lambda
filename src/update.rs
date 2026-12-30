//! Putting a new version of Lambda in the place of this one. How depends on how it was installed.

use std::ffi::{CString, OsString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::{env, fs, io};

use gtk::glib;

use crate::online::Services;
use crate::online::releases::{self, File, Release};
use crate::{APP_ID, host};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub enum Install {
    /// The file of the AppImage
    AppImage(PathBuf),
    Flatpak {
        /// For every user of the computer
        system: bool,
    },
    /// `scripts/install.sh` built it from the code in `code`
    Source { prefix: PathBuf, code: PathBuf },
    /// Something else, like a package of the system, which updates it
    Other,
}

impl Install {
    pub fn current() -> Self {
        if host::is_sandboxed() {
            let info = fs::read_to_string("/.flatpak-info").unwrap_or_default();
            let path = info.lines().find_map(|line| line.strip_prefix("app-path="));
            let home = glib::home_dir();
            let system = path.is_some_and(|path| !Path::new(path).starts_with(home));
            return Self::Flatpak { system };
        }
        if let Some(file) = appimage() {
            return Self::AppImage(file);
        }
        env::current_exe().map_or(Self::Other, |exe| Self::from_program(&exe))
    }

    fn from_program(program: &Path) -> Self {
        let prefix = program.parent().and_then(Path::parent);
        let code = prefix.and_then(|prefix| {
            let text = fs::read_to_string(prefix.join("share/lambda-launcher/source")).ok()?;
            Some(PathBuf::from(text.trim()))
        });
        match (prefix, code) {
            (Some(prefix), Some(code)) if code.join("scripts/update.sh").is_file() => {
                Self::Source {
                    prefix: prefix.into(),
                    code,
                }
            }
            _ => Self::Other,
        }
    }

    /// The file of a release that is for this computer.
    pub fn file<'a>(&self, release: &'a Release) -> Option<&'a File> {
        let end = match self {
            Self::AppImage(_) => "AppImage",
            Self::Flatpak { .. } => "flatpak",
            _ => return None,
        };
        let end = format!("-{}.{end}", env::consts::ARCH);
        release.files.iter().find(|file| file.name.ends_with(&end))
    }

    /// Whether `apply` can install this release.
    pub fn can_apply(&self, release: &Release) -> bool {
        matches!(self, Self::Source { .. }) || self.file(release).is_some()
    }

    /// Install a release. The user data stays where it is. `progress` is the one of
    /// `releases::download`. Blocks.
    pub fn apply(
        &self,
        services: &Services,
        release: &Release,
        progress: impl Fn(f64) -> bool,
    ) -> Result<(), String> {
        let text = |error: io::Error| error.to_string();
        let download = |file: &File, path: &Path| {
            releases::download(&services.downloads, file, path, &progress).map_err(|failure| {
                match failure {
                    crate::online::Failure::Later(text) => text,
                    other => format!("{other:?}"),
                }
            })
        };
        let missing = "this version has no file for your computer";
        match self {
            Self::AppImage(old) => {
                let file = self.file(release).ok_or(missing)?;
                // Beside the old one: putting it in its place is then all or nothing
                let folder = old.parent().ok_or("the AppImage is not there anymore")?;
                let new = tempfile::Builder::new()
                    .prefix(".lambda-")
                    .tempfile_in(folder)
                    .map_err(|error| {
                        format!("{} can\u{2019}t be changed: {error}", folder.display())
                    })?
                    .into_temp_path();
                download(file, &new)?;
                let mode = fs::metadata(old).map_or(0o755, |old| old.permissions().mode());
                fs::set_permissions(&new, fs::Permissions::from_mode(mode | 0o500))
                    .map_err(text)?;
                new.persist(old).map_err(|error| error.to_string())
            }
            Self::Flatpak { system } => {
                let file = self.file(release).ok_or(missing)?;
                // This folder has the same path outside of the sandbox
                fs::create_dir_all(&services.cache).map_err(text)?;
                let bundle = services.cache.join("update.flatpak");
                let result = download(file, &bundle).and_then(|()| {
                    let mut command = host::command("flatpak", Path::new("/"));
                    command.args(["install", if *system { "--system" } else { "--user" }]);
                    command
                        .args(["--noninteractive", "--assumeyes"])
                        .arg(&bundle);
                    run(command)
                });
                let _ = fs::remove_file(&bundle);
                result
            }
            Self::Source { prefix, code } => {
                let mut command = Command::new("bash");
                command.arg(code.join("scripts/update.sh"));
                command.arg("--prefix").arg(prefix).current_dir(code);
                // It must fail, and not wait for a password nobody can write
                command.env("GIT_TERMINAL_PROMPT", "0");
                let mut path = env::var_os("PATH").unwrap_or_default();
                path.push(":");
                path.push(glib::home_dir().join(".cargo/bin"));
                command.env("PATH", path);
                run(command)
            }
            Self::Other => Err(missing.into()),
        }
    }

    /// What starts the version that is installed.
    pub fn program(&self) -> Option<Vec<OsString>> {
        Some(match self {
            Self::AppImage(file) => vec![file.into()],
            Self::Flatpak { .. } => ["flatpak-spawn", "--host", "flatpak", "run", APP_ID]
                .map(OsString::from)
                .into(),
            Self::Source { prefix, .. } => vec![prefix.join("bin/lambda").into()],
            Self::Other => return None,
        })
    }
}

fn run(mut command: Command) -> Result<(), String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    eprintln!("{text}");
    let last: Vec<_> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    Err(last[last.len().saturating_sub(4)..].join("\n"))
}

static APPIMAGE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The file of the AppImage this runs from.
pub fn appimage() -> Option<PathBuf> {
    APPIMAGE.lock().ok()?.clone()
}

static ICONS: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The icons that come in the AppImage, for a computer that does not have the ones of GNOME.
pub fn appimage_icons() -> Option<PathBuf> {
    ICONS.lock().ok()?.clone()
}

/// Get what an AppImage needs ready, and forget the variables that say so: the games that are
/// started from here use the libraries of the computer. Call it first of all, before there are
/// threads.
pub fn enter_appimage() {
    let (Some(folder), Some(file)) = (env::var_os("APPDIR"), env::var_os("APPIMAGE")) else {
        return;
    };
    // An AppImage that starts this program leaves its variables here
    let folder = PathBuf::from(folder);
    if !env::current_exe().is_ok_and(|exe| exe.starts_with(&folder)) {
        return;
    }
    if let Ok(mut appimage) = APPIMAGE.lock() {
        *appimage = Some(file.into());
    }
    if let Ok(mut icons) = ICONS.lock() {
        *icons = Some(folder.join("usr/share/icons"));
    }
    let schemas = folder.join("usr/share/glib-2.0/schemas");
    // SAFETY: nothing else runs yet
    unsafe {
        for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
            env::remove_var(name);
        }
        let before = env::var_os("GSETTINGS_SCHEMA_DIR");
        env::set_var("GSETTINGS_SCHEMA_DIR", schemas);
        // It is read once, here
        let _ = gtk::gio::SettingsSchemaSource::default();
        match before {
            Some(before) => env::set_var("GSETTINGS_SCHEMA_DIR", before),
            None => env::remove_var("GSETTINGS_SCHEMA_DIR"),
        }
    }
    if let Err(error) = load_image_modules(&folder.join("usr/lib/gdk-pixbuf")) {
        eprintln!("Some images can't be read: {error}");
    }
}

// The bindings do not have it
unsafe extern "C" {
    fn gdk_pixbuf_init_modules(path: *const c_char, error: *mut *mut c_void) -> c_int;
}

/// The list of the modules has whole paths, and an AppImage is in another place each time.
fn load_image_modules(folder: &Path) -> io::Result<()> {
    let list = fs::read_to_string(folder.join("loaders.cache.in"))?;
    let place = tempfile::tempdir()?;
    let list = list.replace("@FOLDER@", &folder.to_string_lossy());
    fs::write(place.path().join("loaders.cache"), list)?;
    let path = CString::new(place.path().as_os_str().as_bytes())?;
    // SAFETY: the path lives until it returns, and a null error is one nobody wants
    if unsafe { gdk_pixbuf_init_modules(path.as_ptr(), std::ptr::null_mut()) } == 0 {
        return Err(io::Error::other("the modules were not accepted"));
    }
    Ok(())
}

static NEXT: Mutex<Option<Vec<OsString>>> = Mutex::new(None);

/// Start this when the app ends.
pub fn start_after(program: Vec<OsString>) {
    if let Ok(mut next) = NEXT.lock() {
        *next = Some(program);
    }
}

/// Call it at the very end: with a program to start, it does not return.
pub fn start_next() {
    let next = NEXT.lock().ok().and_then(|mut next| next.take());
    if let Some([program, arguments @ ..]) = next.as_deref() {
        let error = Command::new(program).args(arguments).exec();
        eprintln!("Couldn't start the new version: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_it_was_installed() {
        let root = tempfile::tempdir().unwrap();
        let (prefix, code) = (root.path().join("local"), root.path().join("code"));
        let program = prefix.join("bin/lambda");
        fs::create_dir_all(prefix.join("share/lambda-launcher")).unwrap();
        fs::create_dir_all(code.join("scripts")).unwrap();
        assert_eq!(Install::from_program(&program), Install::Other);
        let note = prefix.join("share/lambda-launcher/source");
        fs::write(note, format!("{}\n", code.display())).unwrap();
        // The folder with the code was deleted
        assert_eq!(Install::from_program(&program), Install::Other);
        fs::write(code.join("scripts/update.sh"), "").unwrap();
        assert_eq!(
            Install::from_program(&program),
            Install::Source { prefix, code }
        );
    }

    #[test]
    fn each_one_has_its_file() {
        let file = |name: &str| File {
            name: name.into(),
            url: String::new(),
            size: 1,
            digest: None,
        };
        let arch = env::consts::ARCH;
        let release = Release {
            version: "9.0.0".into(),
            notes: String::new(),
            page: String::new(),
            files: vec![
                file("Lambda-9.0.0-other.AppImage"),
                file(&format!("Lambda-9.0.0-{arch}.AppImage")),
                file(&format!("Lambda-9.0.0-{arch}.flatpak")),
            ],
        };
        let name = |install: Install| install.file(&release).map(|file| file.name.clone());
        assert!(
            name(Install::AppImage("x".into()))
                .unwrap()
                .ends_with(&format!("{arch}.AppImage"))
        );
        assert!(
            name(Install::Flatpak { system: false })
                .unwrap()
                .ends_with("flatpak")
        );
        assert!(!Install::Other.can_apply(&release));
    }
}
