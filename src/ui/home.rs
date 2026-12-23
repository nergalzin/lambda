//! What the window shows above the library: the banner and the games played last.

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::ui::card::Card;
use crate::ui::item::GameItem;
use crate::ui::rail;
use crate::ui::window::MainWindow;

/// Changes come together (an import, a search): the banner waits for the last one.
const SETTLE: Duration = Duration::from_millis(100);
/// Going fast over the cards must not decode the cover of each one.
const POINT: Duration = Duration::from_millis(120);

impl MainWindow {
    pub(super) fn connect_home(self: &Rc<Self>) {
        self.shelf.shown.connect_items_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _, _| this.queue_home()
        ));
        self.shelf
            .search_bar
            .connect_search_mode_enabled_notify(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.refresh_home()
            ));
        self.refresh_home();
        // Without an animation the first time
        self.home
            .set_transition_type(gtk::RevealerTransitionType::SlideDown);
    }

    fn queue_home(self: &Rc<Self>) {
        if self.home_queued.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(SETTLE, move || {
            if let Some(this) = this.upgrade() {
                this.refresh_home();
            }
        });
    }

    pub(super) fn refresh_home(self: &Rc<Self>) {
        self.home_queued.set(false);
        let shown = &self.shelf.shown;
        // The results of a search need the room
        let has_room = shown.n_items() > 0 && !self.shelf.search_bar.is_search_mode();
        self.home.set_reveal_child(has_room);
        if !has_room {
            return;
        }
        let mut recent: Vec<(i64, GameItem)> = shown
            .iter::<glib::Object>()
            .flatten()
            .filter_map(|object| object.downcast::<GameItem>().ok())
            .map(|item| {
                let played = item.game().last_played;
                (played, item)
            })
            .filter(|(played, _)| *played > 0)
            .collect();
        recent.sort_by_key(|(played, _)| std::cmp::Reverse(*played));
        recent.truncate(rail::LENGTH);
        let recent: Vec<_> = recent.into_iter().map(|(_, item)| item).collect();
        let wants_rail = self.settings.borrow().show_continue_playing;
        self.rail_revealer
            .set_reveal_child(wants_rail && !recent.is_empty());

        let current = self.banner.item().filter(|item| self.is_shown(item));
        let game = current
            .or_else(|| recent.first().cloned())
            .or_else(|| shown.item(0).and_downcast());
        self.rail.show(&recent);
        if let Some(game) = game {
            self.banner.show(&game);
        }
    }

    fn is_shown(&self, item: &GameItem) -> bool {
        let shown = &self.shelf.shown;
        shown
            .iter::<glib::Object>()
            .flatten()
            .any(|object| object == *item)
    }

    /// Show a game in the banner, if it still is the one after a moment.
    pub(super) fn point_at(self: &Rc<Self>, item: &GameItem) {
        let waiting = self.pointed.replace(Some(item.clone())).is_some();
        if waiting {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(POINT, move || {
            if let Some(this) = this.upgrade()
                && let Some(item) = this.pointed.take()
                && this.home.reveals_child()
                && this.is_shown(&item)
            {
                this.banner.show(&item);
            }
        });
    }

    /// The game with the focus, in a grid or in the row of recent games.
    pub(super) fn focused_game(&self) -> Option<GameItem> {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window)?;
        self.focused_card()
            .and_then(|card| card.item())
            .or_else(|| self.rail.game_at(&focus))
    }

    /// The focus is in the cell of the grid that holds the card.
    pub(super) fn focused_card(&self) -> Option<Card> {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window)?;
        focus.first_child().and_downcast()
    }
}
