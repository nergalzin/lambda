//! Putting versions of Proton in the folder of Steam, and removing them.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use gtk::gio;
use gtk::prelude::*;

use crate::online::ge_proton::Version;
use crate::online::{Failure, Services, releases};
use crate::proton::{self, FOLDER, Origin, Tool};

/// What this app is working on. Steam does not take them for versions: the files are deeper.
const WORK: &str = ".lambda-";
/// A version takes about three times its download, and the download is also there
const ROOM: u64 = 4;

pub enum Step {
    /// From 0 to 1
    Downloading(f64),
    Unpacking,
}

/// Download a version and leave it ready for Steam, or nothing. `progress` stops it by returning
/// `false`. Blocks.
pub fn install(
    steam: &Path,
    services: &Services,
    version: &Version,
    progress: impl Fn(Step) -> bool,
) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let folder = steam.join(FOLDER);
    fs::create_dir_all(&folder).map_err(text)?;
    clean(&folder);
    let place = folder.join(&version.id);
    if place.symlink_metadata().is_ok() {
        return Err(format!("{} is already there", place.display()));
    }
    if let Some(free) = free_space(&folder)
        && free < version.file.size.saturating_mul(ROOM)
    {
        return Err("there is not enough space in the disk of Steam".into());
    }
    // Beside the others: putting it in its place is then all or nothing
    let work = tempfile::Builder::new()
        .prefix(WORK)
        .tempdir_in(&folder)
        .map_err(text)?;
    let archive = work.path().join("archive.tar.gz");
    releases::download(&services.ge_downloads, &version.file, &archive, |part| {
        progress(Step::Downloading(part))
    })
    .map_err(|failure| match failure {
        Failure::Later(text) => text,
        other => format!("{other:?}"),
    })?;
    let files = work.path().join("files");
    fs::create_dir(&files).map_err(text)?;
    unpack(&archive, &files, || progress(Step::Unpacking))?;
    let mut inside = fs::read_dir(&files).map_err(text)?.flatten();
    let new = match (inside.next(), inside.next()) {
        (Some(only), None) => only.path(),
        _ => return Err("the file is not a version of Proton".into()),
    };
    if !new.join("proton").is_file() || !new.join("compatibilitytool.vdf").is_file() {
        return Err("the file is not a version of Proton".into());
    }
    fs::rename(new, place).map_err(text)
}

fn unpack(archive: &Path, folder: &Path, go_on: impl Fn() -> bool) -> Result<(), String> {
    let text = |error: io::Error| format!("the file can't be unpacked: {error}");
    let mut tar = Command::new("tar")
        .args(["--extract", "--gzip", "--no-same-owner", "--file"])
        .arg(archive)
        .arg("--directory")
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(text)?;
    loop {
        if let Some(status) = tar.try_wait().map_err(text)? {
            return if status.success() {
                Ok(())
            } else {
                Err("the file can't be unpacked".into())
            };
        }
        if !go_on() {
            let _ = tar.kill();
            let _ = tar.wait();
            return Err("canceled".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What was left when the app was closed in the middle.
fn clean(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(WORK) {
            let _ = delete(&entry.path());
        }
    }
}

fn delete(path: &Path) -> io::Result<()> {
    // Of a link, only the link
    if path.symlink_metadata()?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn free_space(folder: &Path) -> Option<u64> {
    let info = gio::File::for_path(folder)
        .query_filesystem_info("filesystem::free", gio::Cancellable::NONE)
        .ok()?;
    info.has_attribute("filesystem::free")
        .then(|| info.attribute_uint64("filesystem::free"))
}

/// The folder of a version that can be removed: only the ones in the folder of Steam.
pub fn removable<'a>(steam: &Path, tool: &'a Tool) -> Option<&'a Path> {
    let folder = tool.folder.as_deref()?;
    let is_ours = tool.origin == Origin::User && folder.parent() == Some(&steam.join(FOLDER));
    is_ours.then_some(folder)
}

/// Remove a version, and leave the choice of the games that use it to Steam, which must be
/// closed. Blocks.
pub fn remove(steam: &Path, tool: &Tool) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let folder = removable(steam, tool).ok_or("it is not in the folder of Steam")?;
    let (apps, is_default) = proton::users(steam, &tool.id).map_err(text)?;
    if is_default {
        return Err("it is the default of your Steam".into());
    }
    clean(&steam.join(FOLDER));
    // Away at once: half of a version is worse than none
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let away = folder.with_file_name(format!("{WORK}{name}"));
    fs::rename(folder, &away).map_err(text)?;
    if let Err(error) = proton::forget(steam, &apps) {
        let _ = fs::rename(&away, folder);
        return Err(text(error));
    }
    delete(&away).map_err(text)
}

/// The size of everything in a folder. Blocks.
pub fn size(folder: &Path) -> u64 {
    let mut folders: Vec<PathBuf> = vec![folder.into()];
    let mut total = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            // Links are not followed
            match entry.metadata() {
                Ok(data) if data.is_dir() => folders.push(entry.path()),
                Ok(data) => total += data.len(),
                Err(_) => {}
            }
        }
    }
    total
}
