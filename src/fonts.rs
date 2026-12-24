//! The typeface of the names of the games, which comes inside of the program.

use std::ffi::{CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::{fs, io};

const DISPLAY: &[u8] = include_bytes!("../data/fonts/LambdaDisplay.ttf");

// Pango finds fonts with this library. It has a function of its own for this only since 1.56
#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
}

/// Let this process use the typeface. Fonts are read from files, so it is written to `cache`.
/// Without it the names are written with the font of the system.
pub fn load(cache: &Path) {
    let path = cache.join("LambdaDisplay.ttf");
    let write = || -> io::Result<()> {
        if fs::metadata(&path).is_ok_and(|file| file.len() == DISPLAY.len() as u64) {
            return Ok(());
        }
        fs::create_dir_all(cache)?;
        let file = tempfile::NamedTempFile::new_in(cache)?;
        fs::write(file.path(), DISPLAY)?;
        file.persist(&path)?;
        Ok(())
    };
    if let Err(error) = write() {
        eprintln!("Couldn't write the font: {error}");
        return;
    }
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: a null configuration is the one in use, and the name lives until it returns
    unsafe {
        FcConfigAppFontAddFile(std::ptr::null_mut(), name.as_ptr());
    }
}
