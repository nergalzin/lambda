//! Covers, decoded in the background when a card needs them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::animation;
use crate::artwork::{self, Backdrop, NewCover};
use crate::import::Image;
use crate::online::{Failure, Services, steamgriddb};

/// All but the last are animations.
const EXTENSIONS: [&str; 4] = ["gif", "webp", "png", "tiff"];

/// Decoded covers kept so that scrolling back is instant. Cards hold their own
/// reference, so a cover on screen survives being dropped from here.
const CACHE_LIMIT: usize = 64 * 1024 * 1024;

pub struct Covers {
    folder: PathBuf,
    placeholder: Option<gdk::Texture>,
    cache: RefCell<Cache>,
}

#[derive(Default)]
struct Cache {
    /// `None` is a game without a usable cover
    entries: HashMap<String, (Option<gdk::Texture>, u64)>,
    bytes: usize,
    clock: u64,
    /// How many times each cover changed, to notice that one decoded meanwhile is old
    changes: HashMap<String, u32>,
}

impl Covers {
    pub fn new(folder: PathBuf) -> Self {
        let svg = glib::Bytes::from_static(include_bytes!("../data/library_placeholder.svg"));
        Self {
            folder,
            placeholder: gdk::Texture::from_bytes(&svg).ok(),
            cache: RefCell::default(),
        }
    }

    pub fn placeholder(&self) -> Option<&gdk::Texture> {
        self.placeholder.as_ref()
    }

    /// The outer `None` means that the cover was not decoded yet.
    pub fn cached(&self, game_id: &str) -> Option<Option<gdk::Texture>> {
        self.cache.borrow_mut().get(game_id)
    }

    pub async fn load(&self, game_id: &str) -> Option<gdk::Texture> {
        loop {
            let changes = self.cache.borrow().changes.get(game_id).copied();
            let (folder, id) = (self.folder.clone(), game_id.to_owned());
            let decoded = gio::spawn_blocking(move || decode(&folder, &id)).await;
            let mut cache = self.cache.borrow_mut();
            if cache.changes.get(game_id).copied() == changes {
                let texture = decoded.ok().flatten();
                cache.insert(game_id, texture.clone(), CACHE_LIMIT);
                return texture;
            }
        }
    }

    pub async fn backdrop(&self, game_id: &str) -> Option<Backdrop> {
        let (folder, id) = (self.folder.clone(), game_id.to_owned());
        let blurred = move || artwork::backdrop(&find(&folder, &id)?);
        gio::spawn_blocking(blurred).await.ok().flatten()
    }

    /// Make a cover from an image, to be installed or dropped.
    pub async fn prepare(&self, image: Image, scale: i32) -> Result<NewCover, String> {
        let folder = self.folder.clone();
        gio::spawn_blocking(move || artwork::prepare(&image, &folder, scale))
            .await
            .unwrap_or_else(|_| Err("the image could not be processed".into()))
    }

    pub fn exists(&self, game_id: &str) -> bool {
        find(&self.folder, game_id).is_some()
    }

    /// The file of the cover, if it moves.
    pub fn animation(&self, game_id: &str) -> Option<PathBuf> {
        find(&self.folder, game_id).filter(|path| is_animation(path))
    }

    /// Get a cover from SteamGridDB, to be installed or dropped.
    pub async fn download(
        &self,
        services: Services,
        request: steamgriddb::Request,
        scale: i32,
    ) -> Result<NewCover, Failure> {
        let folder = self.folder.clone();
        gio::spawn_blocking(move || steamgriddb::cover(&services, &request, &folder, scale))
            .await
            .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())))
    }

    /// Replace the cover of a game, or remove it.
    pub fn install(&self, game_id: &str, cover: Option<NewCover>) -> io::Result<()> {
        let path = |extension| self.folder.join(format!("{game_id}.{extension}"));
        let kept = cover.as_ref().map(|cover| cover.extension);
        if let Some(cover) = cover {
            cover.file.persist(path(cover.extension))?;
        }
        let mut cache = self.cache.borrow_mut();
        *cache.changes.entry(game_id.to_owned()).or_default() += 1;
        cache.remove(game_id);
        for extension in EXTENSIONS
            .into_iter()
            .filter(|extension| Some(*extension) != kept)
        {
            match fs::remove_file(path(extension)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Number of covers in the cache and their size in bytes.
    pub fn stats(&self) -> (usize, usize) {
        let cache = self.cache.borrow();
        (cache.entries.len(), cache.bytes)
    }
}

pub(crate) fn find(folder: &Path, game_id: &str) -> Option<PathBuf> {
    EXTENSIONS
        .map(|extension| folder.join(format!("{game_id}.{extension}")))
        .into_iter()
        .find(|path| path.is_file())
}

fn decode(folder: &Path, game_id: &str) -> Option<gdk::Texture> {
    let path = find(folder, game_id)?;
    let texture = if is_animation(&path) {
        artwork::still(&path).map(animation::texture)
    } else {
        gdk::Texture::from_filename(&path).map_err(|error| error.to_string())
    };
    texture
        .inspect_err(|error| eprintln!("Unusable cover {}: {error}", path.display()))
        .ok()
}

fn is_animation(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension != "tiff")
}

fn size(texture: &Option<gdk::Texture>) -> usize {
    texture
        .as_ref()
        .map_or(0, |t| t.width() as usize * t.height() as usize * 4)
}

impl Cache {
    fn get(&mut self, game_id: &str) -> Option<Option<gdk::Texture>> {
        self.clock += 1;
        let (texture, used) = self.entries.get_mut(game_id)?;
        *used = self.clock;
        Some(texture.clone())
    }

    fn remove(&mut self, game_id: &str) {
        if let Some((texture, _)) = self.entries.remove(game_id) {
            self.bytes -= size(&texture);
        }
    }

    fn insert(&mut self, game_id: &str, texture: Option<gdk::Texture>, limit: usize) {
        self.clock += 1;
        self.bytes += size(&texture);
        if let Some((old, _)) = self
            .entries
            .insert(game_id.to_owned(), (texture, self.clock))
        {
            self.bytes -= size(&old);
        }
        while self.bytes > limit {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, (texture, _))| texture.is_some())
                .min_by_key(|(_, (_, used))| *used)
                .map(|(id, _)| id.clone());
            let Some((texture, _)) = oldest.and_then(|id| self.entries.remove(&id)) else {
                break;
            };
            self.bytes -= size(&texture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture() -> Option<gdk::Texture> {
        let bytes = glib::Bytes::from_owned(vec![0u8; 10 * 10 * 4]);
        let format = gdk::MemoryFormat::R8g8b8a8;
        Some(gdk::MemoryTexture::new(10, 10, format, &bytes, 40).upcast())
    }

    #[test]
    fn cache_drops_the_least_recently_used() {
        let mut cache = Cache::default();
        cache.insert("a", texture(), 800);
        cache.insert("b", texture(), 800);
        cache.get("a");
        cache.insert("c", texture(), 800);
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert_eq!(cache.bytes, 800);
    }

    #[test]
    fn replacing_a_cover_does_not_count_it_twice() {
        let mut cache = Cache::default();
        cache.insert("a", texture(), 800);
        cache.insert("a", texture(), 800);
        assert_eq!(cache.bytes, 400);
    }

    #[test]
    fn a_corrupt_cover_is_no_cover() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("x.tiff"), b"garbage").unwrap();
        assert!(decode(folder.path(), "x").is_none());
        assert!(decode(folder.path(), "missing").is_none());
    }
}
