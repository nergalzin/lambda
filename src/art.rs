//! The big image behind the game that is chosen, and the color that goes with it.

use std::fs;
use std::path::{Path, PathBuf};

use gtk::gdk;
use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use image::RgbaImage;
use image::imageops::{self, FilterType};

use crate::game::Game;
use crate::import::{ImportSettings, Places, Source, steam};
use crate::online::steam_id;
use crate::{animation, artwork, covers};

/// Images bigger than this do not look better, and take memory.
const LARGEST: i32 = 2560;
/// Smaller images are made bigger here: the graphics card would show their pixels.
const SMALLEST: i32 = 900;
/// How bright the color can be with white text over it: the sum of red, green and blue.
const BRIGHTEST: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Wide,
    Tall,
}

#[derive(Clone, Debug)]
pub struct Art {
    pub texture: gdk::Texture,
    pub tint: gdk::RGBA,
}

/// Where the images that were downloaded, or chosen by the user, are.
pub fn folder(library: &Path) -> PathBuf {
    library.join("art")
}

pub fn downloaded(library: &Path, game_id: &str) -> Option<PathBuf> {
    let path = folder(library).join(game_id);
    path.is_file().then_some(path)
}

/// The best image there is in this computer. Blocks, like `load`.
pub fn find(
    library: &Path,
    places: &Places,
    settings: &ImportSettings,
    game: &Game,
    shape: Shape,
) -> Option<PathBuf> {
    if game.own_background
        && let Some(chosen) = downloaded(library, &game.game_id)
    {
        return Some(chosen);
    }
    let cover = || covers::find(&library.join("covers"), &game.game_id);
    match shape {
        Shape::Wide => downloaded(library, &game.game_id)
            .or_else(|| of_steam(places, settings, game, &["library_hero.jpg"]))
            .or_else(cover),
        Shape::Tall => {
            let own = game.own_cover.then(cover).flatten();
            own.or_else(|| of_steam(places, settings, game, &steam::COVERS))
                .or_else(cover)
                .or_else(|| downloaded(library, &game.game_id))
        }
    }
}

/// Steam keeps the images of its games, bigger than the covers of the library.
pub fn of_steam(
    places: &Places,
    settings: &ImportSettings,
    game: &Game,
    names: &[&str],
) -> Option<PathBuf> {
    let id = steam_id(game)?;
    let root = places.locate(Source::Steam, settings)?;
    steam::images(&root.join("appcache/librarycache"), id, names)
        .into_iter()
        .find(|path| path.is_file())
}

pub fn load(path: &Path) -> Option<Art> {
    let image = artwork::open(path).ok()?;
    let tint = tint(&image)?;
    let (width, height) = (image.width(), image.height());
    let (longest, shortest) = (width.max(height), width.min(height));
    let texture = if longest > LARGEST {
        let size = |side: i32| (side * LARGEST / longest).max(1);
        gdk::Texture::for_pixbuf(&image.scale_simple(
            size(width),
            size(height),
            InterpType::Bilinear,
        )?)
    } else if longest < SMALLEST {
        let factor = (SMALLEST / shortest.max(1)).clamp(1, 4) as u32;
        let image = pixels(&image)?;
        let (width, height) = (image.width() * factor, image.height() * factor);
        animation::texture(imageops::resize(
            &image,
            width,
            height,
            FilterType::CatmullRom,
        ))
    } else {
        gdk::Texture::for_pixbuf(&image)
    };
    Some(Art { texture, tint })
}

fn pixels(image: &Pixbuf) -> Option<RgbaImage> {
    let image = image.add_alpha(false, 0, 0, 0).ok()?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let (stride, bytes) = (image.rowstride() as usize, image.read_pixel_bytes());
    let rows = (0..height).flat_map(|y| &bytes[y * stride..y * stride + width * 4]);
    RgbaImage::from_raw(width as u32, height as u32, rows.copied().collect())
}

/// The mean color, darker and a little more vivid.
fn tint(image: &Pixbuf) -> Option<gdk::RGBA> {
    let small = image.scale_simple(24, 24, InterpType::Bilinear)?;
    let small = pixels(&small)?;
    let mut sum = [0.0_f32; 3];
    for pixel in small.pixels() {
        for (sum, value) in sum.iter_mut().zip(pixel.0) {
            *sum += f32::from(value) / 255.0;
        }
    }
    let mean = sum.map(|sum| sum / (24.0 * 24.0));
    let gray = mean.iter().sum::<f32>() / 3.0;
    let vivid = mean.map(|value| (gray + (value - gray) * 1.5).clamp(0.02, 1.0));
    let darker = (BRIGHTEST / vivid.iter().sum::<f32>()).min(1.0);
    let [red, green, blue] = vivid.map(|value| value * darker);
    Some(gdk::RGBA::new(red, green, blue, 1.0))
}

/// A small one to choose from, cut to the shape of `size`: all of them take the same place. Blocks.
pub fn thumbnail(path: &Path, size: (i32, i32)) -> Option<gdk::Texture> {
    let image = artwork::open(path).ok()?;
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    let scale = (f64::from(size.0) / width).max(f64::from(size.1) / height);
    let side = |size: i32, whole: i32| ((f64::from(size) / scale).round() as i32).clamp(1, whole);
    let (width, height) = (side(size.0, image.width()), side(size.1, image.height()));
    let (x, y) = ((image.width() - width) / 2, (image.height() - height) / 2);
    let small = image.new_subpixbuf(x, y, width, height).scale_simple(
        size.0,
        size.1,
        InterpType::Bilinear,
    )?;
    Some(gdk::Texture::for_pixbuf(&small))
}

/// Go back to the image that is found by itself.
pub fn remove(library: &Path, game_id: &str) -> std::io::Result<()> {
    match fs::remove_file(folder(library).join(game_id)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Keep an image that was downloaded.
pub fn install(library: &Path, game_id: &str, file: tempfile::TempPath) -> std::io::Result<()> {
    file.persist(folder(library).join(game_id))?;
    Ok(())
}

/// A file in the folder, for `install`.
pub fn temporary(library: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    let folder = folder(library);
    fs::create_dir_all(&folder)?;
    tempfile::Builder::new().prefix(".").tempfile_in(folder)
}

/// In a worker, so that the window does not wait.
pub async fn find_and_load(
    library: PathBuf,
    places: Places,
    settings: ImportSettings,
    game: Game,
    shape: Shape,
) -> Option<Art> {
    let work = move || load(&find(&library, &places, &settings, &game, shape)?);
    gtk::gio::spawn_blocking(work).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(color: u32, width: i32, height: i32) -> Pixbuf {
        let colors = gtk::gdk_pixbuf::Colorspace::Rgb;
        let image = Pixbuf::new(colors, false, 8, width, height).unwrap();
        image.fill(color);
        image
    }

    #[test]
    fn white_text_can_be_read_over_the_color() {
        for color in [
            0xffff_ffff,
            0xff00_00ff,
            0x20c0_ffff,
            0x0000_00ff,
            0xffe0_40ff,
        ] {
            let tint = tint(&image(color, 60, 90)).unwrap();
            let linear = |value: f32| {
                if value <= 0.040_45 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            let light = 0.2126 * linear(tint.red())
                + 0.7152 * linear(tint.green())
                + 0.0722 * linear(tint.blue());
            assert!(1.05 / (light + 0.05) > 7.0, "{color:x}");
        }
    }

    #[test]
    fn sizes() {
        let folder = tempfile::tempdir().unwrap();
        for ((width, height), expected) in [
            ((200, 300), (800, 1200)),
            ((600, 900), (600, 900)),
            ((3840, 1240), (2560, 826)),
        ] {
            let path = folder.path().join("x.png");
            image(0x3050_70ff, width, height)
                .savev(&path, "png", &[])
                .unwrap();
            let texture = load(&path).unwrap().texture;
            let size = (
                gtk::prelude::TextureExt::width(&texture),
                gtk::prelude::TextureExt::height(&texture),
            );
            assert_eq!(size, expected);
        }
        fs::write(folder.path().join("bad"), "garbage").unwrap();
        assert!(load(&folder.path().join("bad")).is_none());
    }
}
