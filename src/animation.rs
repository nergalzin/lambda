//! Covers that move: GIF, WebP and animated PNG.
//!
//! A cover can have hundreds of frames, so they are never all in memory: a thread decodes the
//! next ones while the cover plays, and only the covers that are being looked at play.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use image::codecs::gif::GifDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, Frame, Frames, ImageDecoder, ImageFormat, ImageReader, ImageResult};
use image::{ImageError, RgbaImage};

/// Browsers do the same with the ones that ask for less.
const SHORTEST: Duration = Duration::from_millis(20);
const LARGEST_SIDE: u32 = 4096;

fn format(path: &Path) -> Option<ImageFormat> {
    // By its content: a download has no extension
    ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .format()
}

fn open(path: &Path) -> ImageResult<BufReader<File>> {
    Ok(BufReader::new(File::open(path)?))
}

/// The extension of an animation, or `None` if the image is a still one.
pub fn extension(path: &Path) -> Option<&'static str> {
    match format(path)? {
        ImageFormat::Gif => Some("gif"),
        ImageFormat::WebP => WebPDecoder::new(open(path).ok()?)
            .ok()?
            .has_animation()
            .then_some("webp"),
        ImageFormat::Png => PngDecoder::new(open(path).ok()?)
            .ok()?
            .is_apng()
            .ok()?
            .then_some("png"),
        _ => None,
    }
}

fn check_size(decoder: &impl ImageDecoder) -> ImageResult<()> {
    let (width, height) = decoder.dimensions();
    if width.max(height) > LARGEST_SIDE {
        return Err(ImageError::IoError(std::io::Error::other(
            "the image is too big",
        )));
    }
    Ok(())
}

fn frames(path: &Path) -> ImageResult<Frames<'static>> {
    match format(path) {
        Some(ImageFormat::WebP) => {
            let decoder = WebPDecoder::new(open(path)?)?;
            check_size(&decoder)?;
            Ok(decoder.into_frames())
        }
        Some(ImageFormat::Png) => {
            let decoder = PngDecoder::new(open(path)?)?;
            check_size(&decoder)?;
            Ok(decoder.apng()?.into_frames())
        }
        _ => {
            let decoder = GifDecoder::new(open(path)?)?;
            check_size(&decoder)?;
            Ok(decoder.into_frames())
        }
    }
}

/// The first frame, or the image itself when it is a WebP that does not move: not every system
/// can read those.
pub fn first_frame(path: &Path) -> Result<RgbaImage, String> {
    let is_still_webp = format(path) == Some(ImageFormat::WebP) && extension(path).is_none();
    if is_still_webp {
        let reader = ImageReader::open(path).and_then(|reader| reader.with_guessed_format());
        let image = reader.map_err(|error| error.to_string())?.decode();
        return image
            .map(|image| image.into_rgba8())
            .map_err(|error| error.to_string());
    }
    let mut frames = frames(path).map_err(|error| error.to_string())?;
    match frames.next() {
        Some(frame) => frame
            .map(Frame::into_buffer)
            .map_err(|error| error.to_string()),
        None => Err("the animation is empty".into()),
    }
}

/// Whether `first_frame` is the one to read this file.
pub fn reads(path: &Path) -> bool {
    matches!(format(path), Some(ImageFormat::Gif | ImageFormat::WebP)) || extension(path).is_some()
}

/// Make it as small as it can be and still fill this size.
pub fn shrink(image: RgbaImage, (width, height): (i32, i32)) -> RgbaImage {
    let (old_width, old_height) = (f64::from(image.width()), f64::from(image.height()));
    let scale = (f64::from(width) / old_width).max(f64::from(height) / old_height);
    if scale >= 1.0 {
        return image;
    }
    let size = |side: f64| ((side * scale).round() as u32).max(1);
    imageops::resize(
        &image,
        size(old_width),
        size(old_height),
        FilterType::Triangle,
    )
}

pub fn texture(image: RgbaImage) -> gdk::Texture {
    let (width, height) = (image.width(), image.height());
    let bytes = glib::Bytes::from_owned(image.into_raw());
    let format = gdk::MemoryFormat::R8g8b8a8;
    gdk::MemoryTexture::new(
        width as i32,
        height as i32,
        format,
        &bytes,
        width as usize * 4,
    )
    .upcast()
}

/// Plays an animation in a picture until it is dropped.
pub struct Player(glib::JoinHandle<()>);

impl Player {
    pub fn new(path: PathBuf, picture: &gtk::Picture, size: (i32, i32)) -> Self {
        // Two frames ahead. When the player goes away the channel closes, and with it the thread
        let (sender, receiver) = async_channel::bounded(2);
        std::thread::spawn(move || {
            loop {
                let mut count = 0;
                for frame in frames(&path).into_iter().flatten() {
                    let Ok(frame) = frame else {
                        return;
                    };
                    let delay = Duration::from(frame.delay()).max(SHORTEST);
                    let texture = texture(shrink(frame.into_buffer(), size));
                    if sender.send_blocking((texture, delay)).is_err() {
                        return;
                    }
                    count += 1;
                }
                if count < 2 {
                    return;
                }
            }
        });
        let picture = picture.downgrade();
        Self(glib::spawn_future_local(async move {
            while let Ok((texture, delay)) = receiver.recv().await {
                let Some(picture) = picture.upgrade() else {
                    break;
                };
                picture.set_paintable(Some(&texture));
                drop(picture);
                glib::timeout_future(delay).await;
            }
        }))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.0.abort();
    }
}
