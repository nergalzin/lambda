//! A game as an object GTK list models can hold.

use std::cell::{Ref, RefCell};

use gtk::glib;
use gtk::subclass::prelude::*;

use crate::game::Game;
use crate::query::Keys;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct GameItem {
        pub game: RefCell<Option<Game>>,
        pub keys: RefCell<Keys>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for GameItem {
        const NAME: &'static str = "LambdaGameItem";
        type Type = super::GameItem;
    }

    impl ObjectImpl for GameItem {}
}

glib::wrapper! {
    pub struct GameItem(ObjectSubclass<imp::GameItem>);
}

impl GameItem {
    pub fn new(game: Game) -> Self {
        let item: Self = glib::Object::new();
        item.set_game(game);
        item
    }

    pub fn game(&self) -> Ref<'_, Game> {
        Ref::map(self.imp().game.borrow(), |game| {
            game.as_ref().expect("set by new()")
        })
    }

    pub fn set_game(&self, game: Game) {
        self.imp().keys.replace(Keys::new(&game));
        self.imp().game.replace(Some(game));
    }

    pub fn keys(&self) -> Ref<'_, Keys> {
        self.imp().keys.borrow()
    }
}
