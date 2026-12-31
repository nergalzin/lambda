//! The library page of the window: the game that is chosen, its image, and the search.

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::art;
use crate::settings::Layout;
use crate::ui::item::GameItem;
use crate::ui::tabs::Shown;
use crate::ui::window::MainWindow;

/// Going fast over the games must not decode the image of each one.
const SETTLE: Duration = Duration::from_millis(90);

impl MainWindow {
    pub(super) fn connect_current(self: &Rc<Self>) {
        self.games
            .selection
            .connect_selected_item_notify(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.queue_current()
            ));
        self.games.shown.connect_items_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, _, _, _| this.queue_current()
        ));
        self.top.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |entry| {
                this.games.set_text(&entry.text());
                this.show_current();
            }
        ));
        self.top.search.connect_search_started(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.set_searching(true)
        ));
        self.top.search.connect_stop_search(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.set_searching(false)
        ));
        // Enter goes to the results, where another Enter plays the game
        self.top.search.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.games.grab_focus();
            }
        ));
        self.top.search_button.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| this.set_searching(button.is_active())
        ));
        // Typing anywhere in this page starts a search
        self.top.search.set_key_capture_widget(Some(&self.stage));
        self.show_current();
    }

    /// Changes come together, and the game in the middle of them is not the one to show.
    fn queue_current(self: &Rc<Self>) {
        if self.current_queued.replace(true) {
            return;
        }
        glib::idle_add_local_full(
            glib::Priority::HIGH_IDLE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    this.current_queued.set(false);
                    this.show_current();
                    glib::ControlFlow::Break
                }
            ),
        );
    }

    pub(super) fn show_current(self: &Rc<Self>) {
        let item = self.games.current();
        if self.hero.show(item.as_ref()) {
            self.queue_art();
        }
        let is_empty = self.games.shown.n_items() == 0;
        if is_empty {
            let (icon, title, text) = if self.games.is_searching() {
                (
                    "system-search-symbolic",
                    "No Games Found",
                    "Try a different search",
                )
            } else if self.top.tabs.selected() == Shown::Hidden {
                (
                    "view-conceal-symbolic",
                    "No Hidden Games",
                    "Games you hide will appear here",
                )
            } else {
                (
                    "applications-games-symbolic",
                    "No Games",
                    "Import them from your launchers, or add them with the + button",
                )
            };
            self.empty.set_icon_name(Some(icon));
            self.empty.set_title(title);
            self.empty.set_description(Some(text));
            if let Some(import) = self.empty.child() {
                import.set_visible(title == "No Games");
            }
        }
        if self.stage.is_empty() != is_empty {
            self.stage.set_empty(is_empty);
        }
    }

    /// Get the image of the game, once it stays.
    pub(super) fn queue_art(self: &Rc<Self>) {
        let generation = self.art_generation.get() + 1;
        self.art_generation.set(generation);
        let this = Rc::downgrade(self);
        // The first one is waited for by nobody
        let wait = if self.stage.art().is_some() {
            SETTLE
        } else {
            Duration::ZERO
        };
        glib::spawn_future_local(async move {
            glib::timeout_future(wait).await;
            let Some(work) = this.upgrade().and_then(|this| {
                let item = this.hero.item()?;
                if this.art_generation.get() != generation {
                    return None;
                }
                let work = art::find_and_load(
                    this.library.root().into(),
                    this.places.clone(),
                    this.settings.borrow().import.clone(),
                    item.game().clone(),
                    this.stage.shape(),
                );
                Some(work)
            }) else {
                return;
            };
            let art = work.await;
            // Another game may be chosen by now
            if let Some(this) = this.upgrade()
                && this.art_generation.get() == generation
            {
                this.stage.set_art(art);
            }
        });
    }

    /// After a cover or a big image of a game changed.
    pub(super) fn image_changed(self: &Rc<Self>, item: &GameItem) {
        if self.hero.item().as_ref() == Some(item) {
            self.queue_art();
        }
    }

    pub fn set_layout(self: &Rc<Self>, layout: Layout) {
        self.settings.borrow_mut().layout = layout;
        self.save_settings();
        if let Some(action) = self
            .window
            .lookup_action("layout")
            .and_downcast::<gtk::gio::SimpleAction>()
        {
            action.set_state(&layout.id().to_variant());
        }
        if self.stage.layout() == layout {
            return;
        }
        let in_menu = self.menu_focus().is_some();
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        self.stage.set_layout(layout);
        self.queue_art();
        if in_menu || self.in_other_page() || self.open_preferences.borrow().is_some() {
            // The games take it when they change places, even if they are not seen
            if let Some(focus) = focus {
                focus.grab_focus();
            }
        } else if self.window.visible_dialog().is_none() {
            self.games.grab_focus();
        }
    }

    pub(super) fn set_searching(self: &Rc<Self>, searching: bool) {
        self.top.show_search(searching);
        if searching {
            self.top.search.grab_focus();
        } else {
            self.top.search.set_text("");
            self.games.set_text("");
            self.games.grab_focus();
        }
        self.update_hints();
    }

    /// Choose a game, changing what is shown if it is not there.
    pub fn show_game(self: &Rc<Self>, item: &GameItem) {
        if !self.games.select_game(item) {
            self.top.search.set_text("");
            self.games.set_text("");
            self.top.show_search(false);
            if !self.top.tabs.selected().has(&item.game()) {
                self.top.tabs.select(&Shown::All);
            }
            self.games.select_game(item);
        }
        self.show_current();
        self.games.grab_focus();
    }

    /// After a menu or a dialog, which leave the focus nowhere or in what opened them.
    pub(super) fn focus_games_if_lost(&self) {
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        let is_lost = focus.is_none_or(|focus| {
            !focus.is_mapped() || focus.is_ancestor(&self.games.view) || focus == self.hero.more
        });
        if is_lost && self.window.visible_dialog().is_none() {
            self.games.grab_focus();
        }
    }

    pub(super) fn show_hidden(self: &Rc<Self>) {
        if self.top.tabs.selected() == Shown::Hidden {
            self.top.tabs.select(&Shown::All);
        } else {
            self.top.tabs.open_hidden();
            self.update_tabs();
            self.top.tabs.select(&Shown::Hidden);
        }
        self.games.grab_focus();
    }
}
