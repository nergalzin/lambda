//! Turning images into covers. Everything here blocks: call it from a worker.

use std::fs;
use std::path::Path;

use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use gtk::prelude::*;
use gtk::{gdk, glib};
use image::RgbaImage;
use tempfile::TempPath;

use crate::animation;
use crate::import::Image;

/// Size of a cover, for a screen without scaling.
pub const COVER: (i32, i32) = (200, 300);
/// An image this close to the shape of a cover is stretched to fill it.
const MAX_STRETCH: f64 = 0.12;
/// How much of the cover an icon takes.
const ICON_FILL: f64 = 0.7;

/// A cover ready to be installed. Its file goes away if that never happens.
pub struct NewCover {
    pub file: TempPath,
    pub extension: &'static str,
    pub texture: gdk::Texture,
}

/// Make a cover from an image. `folder` is where the covers live, so that
/// installing it later is a rename.
pub fn prepare(image: &Image, folder: &Path, scale: i32) -> Result<NewCover, String> {
    let (image, fill) = match image {
        Image::Cover(path) => (path, 1.0),
        Image::Icon(path) => (path, ICON_FILL),
    };
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let file = tempfile::Builder::new()
        .prefix(".")
        .suffix(".tmp")
        .tempfile_in(folder)
        .map_err(|error| error.to_string())?
        .into_temp_path();

    if let Some(extension) = animation::extension(image) {
        // Kept as it is: its frames are made smaller when it plays
        let texture = animation::texture(still(image)?);
        fs::copy(image, &file).map_err(|error| error.to_string())?;
        return Ok(NewCover {
            file,
            extension,
            texture,
        });
    }

    // The covers are also shown bigger than in the library
    let scale = scale.max(2);
    let size = (COVER.0 * scale, COVER.1 * scale);
    let is_vector = image
        .extension()
        .is_some_and(|extension| extension == "svg");
    let source = if is_vector {
        // Drawn at the size it is needed, whatever size it says
        Pixbuf::from_file_at_size(image, size.0, size.1).map_err(|error| error.to_string())?
    } else {
        open(image)?
    };
    let source = source.apply_embedded_orientation().unwrap_or(source);
    let cover = compose(&source, size, fill).ok_or("not enough memory")?;
    let texture = gdk::Texture::for_pixbuf(&cover);
    texture
        .save_to_tiff(&file)
        .map_err(|error| error.to_string())?;
    Ok(NewCover {
        file,
        extension: "tiff",
        texture,
    })
}

/// The first frame of an animation, big enough for a screen with scaling.
pub fn still(animation: &Path) -> Result<RgbaImage, String> {
    let size = (COVER.0 * 2, COVER.1 * 2);
    animation::first_frame(animation).map(|image| animation::shrink(image, size))
}

pub(crate) fn open(image: &Path) -> Result<Pixbuf, String> {
    if !animation::reads(image) {
        return Pixbuf::from_file(image).map_err(|error| error.to_string());
    }
    let image = animation::first_frame(image)?;
    let (width, height) = (image.width() as i32, image.height() as i32);
    let bytes = glib::Bytes::from_owned(image.into_raw());
    let colors = gtk::gdk_pixbuf::Colorspace::Rgb;
    Ok(Pixbuf::from_bytes(
        &bytes,
        colors,
        true,
        8,
        width,
        height,
        width * 4,
    ))
}

/// Fill the cover with the image, over a blurred version of itself when its
/// shape is too different or when it only takes a part (`fill`) of the cover.
fn compose(source: &Pixbuf, (width, height): (i32, i32), fill: f64) -> Option<Pixbuf> {
    let (x_scale, y_scale) = (
        f64::from(width) / f64::from(source.width()),
        f64::from(height) / f64::from(source.height()),
    );
    let fit = x_scale.min(y_scale);
    if fill == 1.0 && 1.0 - fit / x_scale.max(y_scale) <= MAX_STRETCH {
        return source.scale_simple(width, height, InterpType::Bilinear);
    }
    let fit = fit * fill;
    let cover = source
        .scale_simple(2, 2, InterpType::Bilinear)?
        .scale_simple(width, height, InterpType::Bilinear)?;
    let inner = (
        ((f64::from(source.width()) * fit) as i32).clamp(1, width),
        ((f64::from(source.height()) * fit) as i32).clamp(1, height),
    );
    let (x, y) = ((width - inner.0) / 2, (height - inner.1) / 2);
    source.composite(
        &cover,
        x,
        y,
        inner.0,
        inner.1,
        f64::from(x),
        f64::from(y),
        fit,
        fit,
        InterpType::Bilinear,
        255,
    );
    Some(cover)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(folder: &Path, width: i32, height: i32, color: u32) -> std::path::PathBuf {
        let colorspace = gtk::gdk_pixbuf::Colorspace::Rgb;
        let pixbuf = Pixbuf::new(colorspace, false, 8, width, height).unwrap();
        pixbuf.fill(color);
        let path = folder.join(format!("{width}x{height}.png"));
        pixbuf.savev(&path, "png", &[]).unwrap();
        path
    }

    #[test]
    fn any_shape_becomes_a_cover() {
        let dir = tempfile::tempdir().unwrap();
        for (width, height) in [(600, 900), (920, 430), (50, 900), (1, 1)] {
            let source = image(dir.path(), width, height, 0xff00_00ff);
            let cover = prepare(&Image::Cover(source), &dir.path().join("covers"), 2).unwrap();
            assert_eq!((cover.texture.width(), cover.texture.height()), (400, 600));
            let saved = gdk::Texture::from_filename(&cover.file).unwrap();
            assert_eq!((saved.width(), saved.height()), (400, 600));
        }
        // None was installed, so none is left
        assert_eq!(fs::read_dir(dir.path().join("covers")).unwrap().count(), 0);
    }

    #[test]
    fn a_file_that_is_not_an_image_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["x.png", "x.gif"] {
            let path = dir.path().join(name);
            fs::write(&path, "garbage").unwrap();
            assert!(prepare(&Image::Cover(path.clone()), dir.path(), 1).is_err());
        }
    }
}
