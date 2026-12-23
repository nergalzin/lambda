//! Searching and sorting, on keys that are computed once per game.

use std::cmp::Ordering;

use crate::game::Game;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortMode {
    AToZ,
    ZToA,
    Newest,
    Oldest,
    #[default]
    LastPlayed,
    MostPlayed,
}

impl SortMode {
    pub const ALL: [(Self, &str, &str); 6] = [
        (Self::AToZ, "a-z", "A-Z"),
        (Self::ZToA, "z-a", "Z-A"),
        (Self::Newest, "newest", "Newest"),
        (Self::Oldest, "oldest", "Oldest"),
        (Self::LastPlayed, "last_played", "Last Played"),
        (Self::MostPlayed, "most_played", "Most Played"),
    ];

    pub fn id(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(mode, ..)| *mode == self)
            .map_or("", |(_, id, _)| id)
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, known, _)| *known == id)
            .map(|(mode, ..)| *mode)
    }
}

/// What searching and sorting need to know about a game.
#[derive(Clone, Debug, Default)]
pub struct Keys {
    name: String,
    title: String,
    developer: String,
    added: i64,
    last_played: i64,
    /// In minutes. It is not in the file of the game.
    pub playtime: u64,
}

impl Keys {
    pub fn new(game: &Game) -> Self {
        let name = game.name.to_lowercase();
        Self {
            title: name.strip_prefix("the ").unwrap_or(&name).to_owned(),
            name,
            developer: game.developer.as_deref().unwrap_or_default().to_lowercase(),
            added: game.added,
            last_played: game.last_played,
            playtime: 0,
        }
    }

    /// `text` must be lowercase.
    pub fn matches(&self, text: &str) -> bool {
        self.name.contains(text) || self.developer.contains(text)
    }

    pub fn compare(&self, other: &Self, mode: SortMode) -> Ordering {
        let by_title = self.title.cmp(&other.title);
        match mode {
            SortMode::AToZ => by_title,
            SortMode::ZToA => by_title.reverse(),
            SortMode::Newest => other.added.cmp(&self.added).then(by_title),
            SortMode::Oldest => self.added.cmp(&other.added).then(by_title),
            SortMode::LastPlayed => other.last_played.cmp(&self.last_played).then(by_title),
            SortMode::MostPlayed => other.playtime.cmp(&self.playtime).then(by_title),
        }
    }
}
