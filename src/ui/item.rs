//! A game as an object GTK list models can hold.

use std::cell::{Ref, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::game::Game;
use crate::query::Keys;

mod imp {
    use std::sync::OnceLock;

    use gtk::glib::subclass::Signal;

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

    impl ObjectImpl for GameItem {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("changed").build()])
        }
    }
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
        let playtime = self.playtime();
        let mut keys = Keys::new(&game);
        keys.playtime = playtime;
        self.imp().keys.replace(keys);
        self.imp().game.replace(Some(game));
        self.changed();
    }

    /// In minutes, 0 if it is not known.
    pub fn playtime(&self) -> u64 {
        self.imp().keys.borrow().playtime
    }

    /// Returns whether it changed.
    pub fn set_playtime(&self, minutes: u64) -> bool {
        if self.playtime() == minutes {
            return false;
        }
        self.imp().keys.borrow_mut().playtime = minutes;
        self.changed();
        true
    }

    /// Tell the cards that show this game to draw it again.
    pub fn changed(&self) {
        self.emit_by_name::<()>("changed", &[]);
    }

    pub fn connect_changed(&self, callback: impl Fn(&Self) + 'static) -> glib::SignalHandlerId {
        self.connect_closure(
            "changed",
            false,
            glib::closure_local!(move |item: &Self| callback(item)),
        )
    }

    pub fn id(&self) -> String {
        self.game().game_id.clone()
    }

    pub fn keys(&self) -> Ref<'_, Keys> {
        self.imp().keys.borrow()
    }
}
