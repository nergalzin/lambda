//! Using the window with a controller.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;

use crate::gamepad::{Action, Event, Family, Input};
use crate::settings::{HintMode, HintStyle};
use crate::ui::hints::{Context, hints};
use crate::ui::window::MainWindow;

/// A direction that is held repeats after this long, and then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(110);
/// The pointer has to move this much to count as using the mouse.
const POINTER_MOVES: f64 = 12.0;
/// The controller scrolls the library under a pointer that is still, which looks like the
/// pointer moving over it.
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
                if let Some(card) = self.focused_card().filter(|_| self.in_a_page()) {
                    card.open_menu();
                }
            }
            // The rest is about the pages, not about what is open over them
            _ if !self.in_a_page() => {}
            Action::Search => self.search_action(),
            Action::PreviousSource => self.step_source(-1),
            Action::NextSource => self.step_source(1),
            Action::Sidebar => self.sidebar_action(),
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

    fn in_a_page(&self) -> bool {
        self.open_menu().is_none() && self.window.visible_dialog().is_none()
    }

    fn in_sidebar(&self) -> bool {
        self.shows(&self.library_page)
            && self
                .focus_widget()
                .is_some_and(|focus| focus.is_ancestor(&self.sidebar.page))
    }

    fn move_focus(&self, direction: gtk::DirectionType) {
        if let Some(menu) = self.open_menu() {
            menu.child_focus(direction);
            return;
        }
        if let Some(dialog) = self.window.visible_dialog() {
            dialog.child_focus(direction);
            return;
        }
        let Some(focus) = self.focus_widget().filter(WidgetExt::is_mapped) else {
            self.focus_page();
            return;
        };
        let shelf = self.visible_shelf();
        let place = shelf.and_then(|shelf| shelf.place_of(&focus));
        if let (Some(shelf), Some((_, 0)), gtk::DirectionType::Up) = (shelf, place, direction) {
            shelf.focus_above();
            return;
        }
        if !self.shows(&self.library_page) {
            if let Some(page) = self.navigation.visible_page() {
                page.child_focus(direction);
            }
            return;
        }

        let is_rtl = self.window.direction() == gtk::TextDirection::Rtl;
        let (to_sidebar, to_library) = if is_rtl {
            (gtk::DirectionType::Right, gtk::DirectionType::Left)
        } else {
            (gtk::DirectionType::Left, gtk::DirectionType::Right)
        };
        if self.in_sidebar() {
            if direction == to_library {
                self.leave_sidebar();
            } else if direction != to_sidebar {
                self.sidebar.list.child_focus(direction);
            }
            return;
        }
        // GTK would look for something further to that side, like a button of the header
        let at_the_edge = direction == to_sidebar && place.is_some_and(|(column, _)| column == 0);
        if (at_the_edge || !self.shelf.view.child_focus(direction)) && direction == to_sidebar {
            self.focus_sidebar();
        }
    }

    fn focus_page(&self) {
        match self.visible_shelf() {
            Some(shelf) => shelf.grid.grab_focus(),
            None => self.details.play.grab_focus(),
        };
    }

    fn focus_sidebar(&self) {
        if self.split.shows_sidebar()
            && let Some(row) = self
                .sidebar
                .list
                .selected_row()
                .or(self.sidebar.list.row_at_index(0))
        {
            row.grab_focus();
        }
    }

    fn leave_sidebar(&self) {
        if self.split.is_collapsed() {
            self.split.set_show_sidebar(false);
        }
        self.focus_page();
    }

    fn accept(self: &Rc<Self>) {
        let Some(focus) = self.focus_widget() else {
            return;
        };
        match self.focused_card().and_then(|card| card.item()) {
            // Even when a click shows the details: those are in the menu
            Some(item) if self.in_a_page() => self.launch(&item),
            _ if self.in_sidebar() => self.leave_sidebar(),
            _ => {
                focus.activate();
            }
        }
    }

    fn back(&self) {
        if let Some(menu) = self.open_menu() {
            menu.popdown();
        } else if let Some(dialog) = self.window.visible_dialog() {
            // The preferences have pages inside
            let preferences = dialog.downcast_ref::<adw::PreferencesDialog>();
            if !preferences.is_some_and(|preferences| preferences.pop_subpage()) {
                dialog.close();
            }
        } else if let Some(shelf) = self
            .visible_shelf()
            .filter(|shelf| shelf.search_bar.is_search_mode())
        {
            shelf.search_bar.set_search_mode(false);
            shelf.grid.grab_focus();
        } else if !self.shows(&self.library_page) {
            self.navigation.pop();
        } else if self.split.is_collapsed() && self.split.shows_sidebar() {
            self.leave_sidebar();
        }
    }

    fn search_action(&self) {
        if let Some(shelf) = self.visible_shelf() {
            shelf.toggle_search();
            if !shelf.search_bar.is_search_mode() {
                shelf.grid.grab_focus();
            }
        }
    }

    fn step_source(&self, step: i32) {
        if self.shows(&self.library_page) {
            let in_sidebar = self.in_sidebar();
            self.sidebar.step(step);
            if in_sidebar {
                self.focus_sidebar();
            }
        }
    }

    fn sidebar_action(&self) {
        if !self.shows(&self.library_page) {
            return;
        }
        let was_inside = self.in_sidebar();
        let _ = gtk::prelude::WidgetExt::activate_action(&self.window, "win.sidebar", None);
        if self.split.shows_sidebar() {
            self.focus_sidebar();
        } else if was_inside {
            self.focus_page();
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
            move |_| {
                if let Some(item) = this.focused_game() {
                    this.point_at(&item);
                }
                this.update_hints();
            }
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
        self.navigation.connect_visible_page_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.update_hints()
        ));
        // The page may have been opened from the menu of a card, which is gone: go to the card
        self.navigation.connect_popped(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, page| {
                if *page != this.details.page {
                    return;
                }
                glib::idle_add_local_once(move || {
                    let focus = this.focus_widget().filter(WidgetExt::is_mapped);
                    if focus.is_none()
                        && let (Some(shelf), Some(item)) =
                            (this.visible_shelf(), this.details.item())
                    {
                        shelf.focus_game(&item);
                    }
                });
            }
        ));
        self.window.connect_visible_dialog_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.update_hints()
        ));
        self.update_hints();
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
        let Some(shelf) = self.visible_shelf() else {
            return Context::Details;
        };
        let has_menu = self.focused_card().is_some();
        if shelf.search_bar.is_search_mode() {
            Context::Search { on_game: has_menu }
        } else if self.shows(&self.hidden_page) {
            Context::Hidden { on_game: has_menu }
        } else if self.in_sidebar() {
            Context::Sidebar
        } else {
            Context::Library {
                on_game: self.focused_game().is_some(),
                has_menu,
            }
        }
    }
}
