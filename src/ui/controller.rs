//! Using the window with a controller.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::gamepad::{Action, Event, Family, Input};
use crate::settings::{HintMode, HintStyle, Layout};
use crate::ui::directions;
use crate::ui::game_menu;
use crate::ui::hints::{Context, hints};
use crate::ui::main_menu;
use crate::ui::preferences::Preferences;
use crate::ui::tabs::Shown;
use crate::ui::window::MainWindow;

/// A direction that is held repeats after this long, and then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(110);
/// The pointer has to move this much to count as using the mouse.
const POINTER_MOVES: f64 = 12.0;
/// The controller moves the games under a pointer that is still, which looks like the pointer
/// moving over them.
const POINTER_GRACE: Duration = Duration::from_millis(300);

#[derive(Default)]
pub(super) struct Controller {
    input: RefCell<Input>,
    /// The ones that are connected, the last used at the end
    pads: RefCell<Vec<(usize, Family)>>,
    /// Whether the user is using it now, and not the mouse or the keyboard
    in_use: Cell<bool>,
    last_input: Cell<Option<Instant>>,
    repeating: RefCell<Option<(Action, glib::JoinHandle<()>)>>,
}

impl Controller {
    pub fn was_just_used(&self) -> bool {
        self.last_input
            .get()
            .is_some_and(|last| last.elapsed() < POINTER_GRACE)
    }
}

impl MainWindow {
    pub fn listen(self: &Rc<Self>, events: async_channel::Receiver<Event>) {
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(event) = events.recv().await {
                let Some(this) = this.upgrade() else {
                    break;
                };
                this.on_pad(event);
            }
        });
    }

    pub fn on_pad(self: &Rc<Self>, event: Event) {
        let controller = &self.controller;
        match event {
            Event::Connected(pad, family) => {
                controller.pads.borrow_mut().push((pad, family));
            }
            Event::Disconnected(pad) => {
                controller
                    .pads
                    .borrow_mut()
                    .retain(|(known, _)| *known != pad);
                if controller.pads.borrow().is_empty() {
                    controller.in_use.set(false);
                }
            }
            _ => {}
        }
        // Controllers also send what is meant for the game in front of this window
        if !self.window.is_active() {
            controller.input.borrow_mut().release_all();
            controller
                .repeating
                .take()
                .inspect(|(_, timer)| timer.abort());
            return self.update_hints();
        }
        let action = controller.input.borrow_mut().handle(event);
        if let Some(action) = action {
            let mut pads = controller.pads.borrow_mut();
            if let Some(position) = pads.iter().position(|(pad, _)| *pad == event.pad()) {
                let last = pads.remove(position);
                pads.push(last);
            }
            drop(pads);
            self.act(action);
        }
        self.repeat_held();
        self.update_hints();
    }

    /// Follow the direction that is held.
    fn repeat_held(self: &Rc<Self>) {
        let held = self.controller.input.borrow().held();
        let mut repeating = self.controller.repeating.borrow_mut();
        if repeating.as_ref().map(|(action, _)| *action) == held {
            return;
        }
        if let Some((_, timer)) = repeating.take() {
            timer.abort();
        }
        let Some(action) = held else {
            return;
        };
        let this = Rc::downgrade(self);
        let timer = glib::spawn_future_local(async move {
            glib::timeout_future(REPEAT_AFTER).await;
            while let Some(this) = this.upgrade().filter(|this| this.window.is_active()) {
                this.act(action);
                drop(this);
                glib::timeout_future(REPEAT_EVERY).await;
            }
        });
        *repeating = Some((action, timer));
    }

    fn act(self: &Rc<Self>, action: Action) {
        self.controller.last_input.set(Some(Instant::now()));
        self.controller.in_use.set(true);
        gtk::prelude::GtkWindowExt::set_focus_visible(&self.window, true);
        match action {
            Action::Up => self.move_focus(gtk::DirectionType::Up),
            Action::Down => self.move_focus(gtk::DirectionType::Down),
            Action::Left => self.move_focus(gtk::DirectionType::Left),
            Action::Right => self.move_focus(gtk::DirectionType::Right),
            Action::Accept => self.accept(),
            Action::Back => self.back(),
            Action::GameMenu => {
                if self.in_a_page() && self.in_games() {
                    // Its tile is there because it has the focus
                    if let Some(tile) = self.games.current_tile() {
                        tile.open_menu(None);
                    }
                }
            }
            Action::PreviousSource | Action::NextSource
                if self.in_a_page() && self.current_preferences().is_some() =>
            {
                let step = if action == Action::NextSource { 1 } else { -1 };
                if let Some(preferences) = self.current_preferences() {
                    preferences.step(step);
                }
            }
            Action::PreviousSource | Action::NextSource
                if self.in_a_page()
                    && self.pages.visible_child_name().as_deref() == Some("proton") =>
            {
                let step = if action == Action::NextSource { 1 } else { -1 };
                self.proton_page.step(step);
            }
            Action::PreviousSource | Action::NextSource
                if self.in_a_page() && self.is_in_proton_games() =>
            {
                let step = if action == Action::NextSource { 1 } else { -1 };
                self.proton_games.step(step);
            }
            // The rest is about the library, not about what is open over them
            _ if !self.in_a_page()
                || self.in_other_page()
                || self.current_preferences().is_some() => {}
            Action::Search => self.set_searching(!self.top.is_searching()),
            Action::PreviousSource => self.step_source(-1),
            Action::NextSource => self.step_source(1),
            Action::MainMenu => {
                self.top.menu.grab_focus();
                self.top.menu.popup();
            }
        }
    }

    fn focus_widget(&self) -> Option<gtk::Widget> {
        gtk::prelude::GtkWindowExt::focus(&self.window)
    }

    /// The menu that is open around the focus.
    fn open_menu(&self) -> Option<gtk::Popover> {
        let focus = self.focus_widget()?;
        let menus = std::iter::successors(
            focus
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>(),
            // From a submenu to the menu it belongs to
            |menu| {
                menu.parent()?
                    .ancestor(gtk::Popover::static_type())
                    .and_downcast()
            },
        );
        menus.last().or_else(|| {
            // The button keeps the focus until something moves it into the menu
            let button = focus.ancestor(gtk::MenuButton::static_type());
            let button = button.and_downcast::<gtk::MenuButton>()?;
            button.popover().filter(|_| button.is_active())
        })
    }

    fn current_preferences(&self) -> Option<Rc<Preferences>> {
        self.open_preferences.borrow().clone()
    }

    /// The focus, when it is in a menu that stays open.
    pub(super) fn menu_focus(&self) -> Option<gtk::Widget> {
        self.open_menu().and_then(|_| self.focus_widget())
    }

    fn is_in_proton_games(&self) -> bool {
        self.current_preferences().is_none()
            && self.pages.visible_child_name().as_deref() == Some("proton-games")
    }

    fn in_a_page(&self) -> bool {
        self.open_menu().is_none() && self.window.visible_dialog().is_none()
    }

    fn is_in(&self, parent: &impl IsA<gtk::Widget>) -> bool {
        self.focus_widget()
            .is_some_and(|focus| focus.is_ancestor(parent))
    }

    pub(super) fn in_games(&self) -> bool {
        self.is_in(&self.games.view)
    }

    fn move_focus(self: &Rc<Self>, direction: gtk::DirectionType) {
        if let Some(menu) = self.open_menu() {
            if game_menu::is_game_menu(&menu) {
                game_menu::move_focus(&menu, direction);
            } else {
                menu.child_focus(direction);
            }
            return;
        }
        if let Some(dialog) = self.window.visible_dialog() {
            dialog.child_focus(direction);
            return;
        }
        directions::reach_window_buttons(&self.window);
        if let Some(preferences) = self.current_preferences() {
            preferences.move_focus(direction);
            return;
        }
        if self.in_other_page() {
            match self.pages.visible_child_name().as_deref() {
                Some("proton") => {
                    directions::move_focus(&self.proton_page.widget, direction);
                }
                Some("proton-games") => {
                    directions::move_focus(&self.proton_games.widget, direction);
                }
                _ => self.protondb_page.move_focus(direction),
            }
            return;
        }
        if self.in_games() {
            if !self.leave_games(direction) {
                self.step_game(direction);
            }
        } else if self.is_in(&self.hero.widget) {
            self.move_in_hero(direction);
        } else if self.is_in(&self.top.widget) {
            self.move_in_top(direction);
        } else if !self.games.grab_focus() {
            self.empty.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// To the next game in this direction, if there is one.
    fn step_game(&self, direction: gtk::DirectionType) {
        let (position, columns) = (self.games.position(), self.games.columns());
        let last = self.games.shown.n_items().saturating_sub(1);
        let is_rtl = self.window.direction() == gtk::TextDirection::Rtl;
        let next = match direction {
            gtk::DirectionType::Left if !is_rtl => position.saturating_sub(1),
            gtk::DirectionType::Right if is_rtl => position.saturating_sub(1),
            gtk::DirectionType::Left | gtk::DirectionType::Right => (position + 1).min(last),
            gtk::DirectionType::Up => position.checked_sub(columns).unwrap_or(position),
            // The last row may be shorter
            gtk::DirectionType::Down if position / columns < last / columns => {
                (position + columns).min(last)
            }
            _ => position,
        };
        if next != position {
            self.games.select(next);
        }
    }

    /// Go from the edge of the games to what is around them. GTK stops there. Returns whether
    /// there was something.
    pub(super) fn leave_games(&self, direction: gtk::DirectionType) -> bool {
        let (position, columns) = (self.games.position(), self.games.columns());
        let is_split = self.stage.arrangement() == Layout::Split;
        match direction {
            gtk::DirectionType::Up if position < columns => {
                if is_split {
                    self.focus_top();
                } else {
                    self.hero.play.grab_focus();
                }
                true
            }
            gtk::DirectionType::Left if is_split && position.is_multiple_of(columns) => {
                self.hero.play.grab_focus()
            }
            // It would only make a noise
            gtk::DirectionType::Down if !self.games.is_grid() => true,
            _ => false,
        }
    }

    fn focus_top(&self) {
        if self.top.is_searching() {
            self.top.search.grab_focus();
        } else {
            self.top.tabs.grab_focus();
        }
    }

    fn move_in_hero(&self, direction: gtk::DirectionType) {
        let is_split = self.stage.arrangement() == Layout::Split;
        let is_on_the_line = [&self.hero.rating, &self.hero.client]
            .iter()
            .any(|button| button.has_focus());
        let moved = match direction {
            gtk::DirectionType::Left | gtk::DirectionType::Right => {
                self.hero.widget.child_focus(direction)
            }
            gtk::DirectionType::Up if !is_on_the_line => self.hero.widget.child_focus(direction),
            gtk::DirectionType::Down if is_on_the_line => self.hero.play.grab_focus(),
            _ => false,
        };
        if moved {
            return;
        }
        match direction {
            gtk::DirectionType::Up => self.focus_top(),
            gtk::DirectionType::Right if is_split => {
                self.games.grab_focus();
            }
            gtk::DirectionType::Down if !is_split => {
                self.games.grab_focus();
            }
            // From the edge to nowhere: the focus stays
            _ => {}
        }
    }

    fn move_in_top(&self, direction: gtk::DirectionType) {
        match direction {
            gtk::DirectionType::Down => {
                let to_play = self.stage.arrangement() != Layout::Split && !self.top.is_searching();
                if self.stage.is_empty() {
                    self.empty.child_focus(gtk::DirectionType::TabForward);
                } else if to_play {
                    self.hero.play.grab_focus();
                } else {
                    self.games.grab_focus();
                }
            }
            gtk::DirectionType::Up => {}
            _ => {
                self.top.widget.child_focus(direction);
            }
        }
    }

    fn accept(self: &Rc<Self>) {
        let Some(focus) = self.focus_widget() else {
            return;
        };
        match self.games.current() {
            // Whatever the clicks do
            Some(item) if self.in_a_page() && self.in_games() => self.launch(&item),
            _ => {
                focus.activate();
            }
        }
    }

    fn back(self: &Rc<Self>) {
        if let Some(menu) = self.open_menu() {
            if !game_menu::is_game_menu(&menu) || !game_menu::go_back(&menu) {
                menu.popdown();
            }
        } else if let Some(dialog) = self.window.visible_dialog() {
            dialog.close();
        } else if self.in_other_page() || self.current_preferences().is_some() {
            self.leave_page();
        } else if self.top.is_searching() {
            self.set_searching(false);
        } else if self.top.tabs.selected() == Shown::Hidden {
            self.show_hidden();
        } else if self.in_games() || !self.games.grab_focus() {
            // Nothing to go back to: the way out, which still has to be pressed
            self.top.menu.grab_focus();
            self.top.menu.popup();
            if let Some(menu) = self.top.menu.popover().and_downcast::<gtk::Popover>() {
                main_menu::focus_quit(&menu);
            }
        }
    }

    fn step_source(&self, step: i32) {
        let in_tabs = self.is_in(&self.top.tabs.widget);
        self.top.tabs.step(step);
        if in_tabs {
            self.top.tabs.grab_focus();
        } else {
            self.games.grab_focus();
        }
    }

    // The legend

    /// Know when the user goes back to the mouse or the keyboard.
    pub(super) fn connect_controller(self: &Rc<Self>) {
        let leave = glib::clone!(
            #[weak(rename_to = this)]
            self,
            move || this.leave_controller()
        );
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[strong]
            leave,
            move |_, _, _, _| {
                leave();
                glib::Propagation::Proceed
            }
        ));
        let clicks = gtk::GestureClick::builder().button(0).build();
        clicks.connect_pressed(glib::clone!(
            #[strong]
            leave,
            move |_, _, _, _| leave()
        ));
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.connect_scroll(glib::clone!(
            #[strong]
            leave,
            move |_, _, _| {
                leave();
                glib::Propagation::Proceed
            }
        ));
        let motion = gtk::EventControllerMotion::new();
        let start = Cell::new(None::<(f64, f64)>);
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, x, y| {
                let (from_x, from_y) = start.get().unwrap_or((x, y));
                let moved = (x - from_x).hypot(y - from_y) >= POINTER_MOVES;
                if !this.controller.in_use.get() || moved && !this.controller.was_just_used() {
                    start.set(Some((x, y)));
                    this.leave_controller();
                } else if start.get().is_none() {
                    start.set(Some((x, y)));
                }
            }
        ));
        for controller in [
            keys.upcast_ref::<gtk::EventController>(),
            clicks.upcast_ref(),
            wheel.upcast_ref(),
            motion.upcast_ref(),
        ] {
            // Looks first and takes nothing: the widgets get every event as always
            controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        }
        self.window.add_controller(keys);
        self.window.add_controller(clicks);
        self.window.add_controller(wheel);
        self.window.add_controller(motion);

        self.window.connect_focus_widget_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.update_hints()
        ));
        self.window.connect_is_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                // The release of a button may go to another window
                this.controller.input.borrow_mut().release_all();
                this.repeat_held();
            }
        ));
        self.window.connect_visible_dialog_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.update_hints()
        ));
        self.connect_keys();
        self.connect_proton_games();
        self.update_hints();
    }

    /// What the arrows and Delete do over the games, besides what GTK gives them.
    fn connect_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                // Not in the menu of a game, which is inside of its tile
                let plain = (modifiers & gtk::accelerator_get_default_mod_mask()).is_empty();
                if !plain || this.open_menu().is_some() {
                    return glib::Propagation::Proceed;
                }
                let direction = match key {
                    gdk::Key::Up => gtk::DirectionType::Up,
                    gdk::Key::Down => gtk::DirectionType::Down,
                    gdk::Key::Left => gtk::DirectionType::Left,
                    gdk::Key::Right => gtk::DirectionType::Right,
                    gdk::Key::Delete => {
                        if let Some(item) = this.games.current() {
                            this.remove(&item);
                        }
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Menu => {
                        if let Some(tile) = this.games.current_tile() {
                            tile.open_menu(None);
                        }
                        return glib::Propagation::Stop;
                    }
                    _ => return glib::Propagation::Proceed,
                };
                if !this.leave_games(direction) {
                    this.step_game(direction);
                }
                glib::Propagation::Stop
            }
        ));
        self.games.view.add_controller(keys);
    }

    pub fn leave_controller(&self) {
        if self.controller.in_use.replace(false) {
            self.update_hints();
        }
    }

    pub(super) fn update_hints(&self) {
        let (mode, style) = {
            let settings = self.settings.borrow();
            (settings.hint_mode, settings.hint_style)
        };
        let visible = match mode {
            HintMode::Auto => self.controller.in_use.get(),
            HintMode::Always => true,
            HintMode::Never => false,
        };
        self.hint_bar.widget.set_reveal_child(visible);
        if !visible {
            return;
        }
        let family = match style {
            HintStyle::Auto => {
                let pads = self.controller.pads.borrow();
                pads.last().map_or(Family::Xbox, |(_, family)| *family)
            }
            HintStyle::Xbox => Family::Xbox,
            HintStyle::Playstation => Family::Playstation,
        };
        self.hint_bar.show(hints(self.context()), family);
    }

    fn context(&self) -> Context {
        if self.open_menu().is_some() {
            return Context::Menu;
        }
        if self.window.visible_dialog().is_some() {
            return Context::Dialog;
        }
        if self.current_preferences().is_some() {
            return Context::Preferences;
        }
        if self.is_in_proton_games() {
            return Context::Protons;
        }
        if self.in_other_page() {
            return Context::Page;
        }
        let on_game = self.in_games();
        if self.top.is_searching() {
            Context::Search { on_game }
        } else if self.top.tabs.selected() == Shown::Hidden {
            Context::Hidden { on_game }
        } else {
            Context::Library { on_game }
        }
    }
}
