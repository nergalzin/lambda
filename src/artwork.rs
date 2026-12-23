//! Turning images into covers and backdrops. Everything here blocks: call it from a worker.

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
const BACKDROP: (i32, i32) = (100, 150);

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

/// The blurred cover behind the details of a game.
#[derive(Clone)]
pub struct Backdrop {
    pub texture: gdk::Texture,
    /// How opaque it can be with the text still readable over it.
    pub opacity_dark: f64,
    pub opacity_light: f64,
}

pub fn backdrop(cover: &Path) -> Option<Backdrop> {
    let (width, height) = BACKDROP;
    let small = open(cover)
        .ok()?
        .scale_simple(width, height, InterpType::Bilinear)?;
    let (channels, stride) = (small.n_channels() as usize, small.rowstride() as usize);
    let (width, height) = (width as usize, height as usize);
    let source = small.read_pixel_bytes();
    let mut pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| y * stride + x * channels))
        .flat_map(|at| [source[at], source[at + 1], source[at + 2]])
        .collect();
    // Three box blurs look like a gaussian one
    for _ in 0..3 {
        pixels = blur(&pixels, width, height, 16);
    }

    let luminance =
        |p: &[u8; 3]| 0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2]);
    let (mut sum, mut darkest, mut lightest) = (0.0, 255.0_f64, 0.0_f64);
    for value in pixels.as_chunks().0.iter().map(luminance) {
        sum += value;
        darkest = darkest.min(value);
        lightest = lightest.max(value);
    }
    let mean = sum / (width * height) as f64;

    let bytes = glib::Bytes::from_owned(pixels);
    let format = gdk::MemoryFormat::R8g8b8;
    let texture =
        gdk::MemoryTexture::new(width as i32, height as i32, format, &bytes, width * 3).upcast();
    Some(Backdrop {
        texture,
        opacity_dark: 1.0 - ((mean + darkest) / 510.0).min(0.7),
        opacity_light: ((mean + lightest) / 510.0).max(0.3),
    })
}

/// Box blur of RGB pixels, repeating the border.
fn blur(pixels: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    let pass = |source: &[u8], length: usize, step: usize, starts: &[usize]| {
        let mut out = vec![0; source.len()];
        let window = 2 * radius + 1;
        for start in starts {
            let at = |i: isize| {
                usize::from(source[start + i.clamp(0, length as isize - 1) as usize * step])
            };
            let mut sum: usize = (-(radius as isize)..=radius as isize).map(at).sum();
            for i in 0..length {
                out[start + i * step] = (sum / window) as u8;
                let i = i as isize;
                sum = sum + at(i + radius as isize + 1) - at(i - radius as isize);
            }
        }
        out
    };
    let rows: Vec<_> = (0..height)
        .flat_map(|y| (0..3).map(move |c| y * width * 3 + c))
        .collect();
    let columns: Vec<_> = (0..width * 3).collect();
    let horizontal = pass(pixels, width, 3, &rows);
    pass(&horizontal, height, width * 3, &columns)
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
            assert!(backdrop(&path).is_none());
        }
    }

    #[test]
    fn backdrops_leave_room_for_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let white = backdrop(&image(dir.path(), 200, 300, 0xffff_ffff)).unwrap();
        let black = backdrop(&image(dir.path(), 200, 301, 0x0000_00ff)).unwrap();
        assert!((white.opacity_dark - 0.3).abs() < 0.01 && white.opacity_light > 0.99);
        assert!(black.opacity_dark > 0.99 && (black.opacity_light - 0.3).abs() < 0.01);
    }

    #[test]
    fn blur_keeps_a_flat_color_and_spreads_an_edge() {
        assert_eq!(blur(&[7; 5 * 4 * 3], 5, 4, 2), [7; 5 * 4 * 3]);
        let edge: Vec<u8> = [0, 0, 0, 0, 240, 240, 240, 240]
            .iter()
            .flat_map(|v| [*v; 3])
            .collect();
        let row: Vec<u8> = blur(&edge, 8, 1, 1).chunks(3).map(|p| p[0]).collect();
        assert_eq!(row, [0, 0, 0, 80, 160, 240, 240, 240]);
    }
}
