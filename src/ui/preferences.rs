//! The preferences: a page in the place of the library, with its categories beside.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::game::Game;
use crate::platform::{base_source, source_name};
use crate::settings::Layout;
use crate::ui::directions;
use crate::ui::import_page::ImportPage;
use crate::ui::online_page::OnlinePage;
use crate::update::VERSION;

/// Under this width the categories go above.
const NARROW: f64 = 620.0;
const REMOVED: &str = "removed";

pub struct Preferences {
    pub widget: adw::BreakpointBin,
    /// The name of each page is its title
    pub pages: gtk::Stack,
    pub categories: Vec<gtk::ToggleButton>,
    back: gtk::Button,
    /// The categories and the page, side by side or not
    body: gtk::Box,
    pub exit_after_launch: adw::SwitchRow,
    pub cover_launches_game: adw::SwitchRow,
    pub layout: adw::ComboRow,
    pub menu: adw::ComboRow,
    pub place: adw::ComboRow,
    pub check_updates: adw::SwitchRow,
    pub check_now: gtk::Button,
    pub hint_mode: adw::ComboRow,
    pub hint_style: adw::ComboRow,
    pub remove_all: adw::ButtonRow,
    pub import: ImportPage,
    pub online: Rc<OnlinePage>,
}

impl Preferences {
    pub fn new(import: ImportPage, online: Rc<OnlinePage>) -> Self {
        let exit_after_launch = adw::SwitchRow::builder()
            .title("Exit After Launching Games")
            .build();
        let cover_launches_game = adw::SwitchRow::builder()
            .title("Play With One Click")
            .subtitle("One click on a cover plays the game. Off, it takes two")
            .build();
        let behavior = adw::PreferencesGroup::builder().title("Behavior").build();
        behavior.add(&exit_after_launch);
        behavior.add(&cover_launches_game);
        let check_updates = adw::SwitchRow::builder()
            .title("Check When Lambda Starts")
            .subtitle("Asks GitHub for the last version, and sends nothing about you or your games")
            .build();
        let check_now = gtk::Button::builder()
            .label("Check Now")
            .valign(gtk::Align::Center)
            .build();
        let version = adw::ActionRow::builder()
            .title("Version")
            .subtitle(VERSION)
            .build();
        version.add_suffix(&check_now);
        let updates = adw::PreferencesGroup::builder().title("Updates").build();
        updates.add(&version);
        updates.add(&check_updates);

        let choice = |title: &str, subtitle: &str, choices: &[&str]| {
            adw::ComboRow::builder()
                .title(title)
                .subtitle(subtitle)
                .model(&gtk::StringList::new(choices))
                .build()
        };
        let names = Layout::ALL.map(|(.., name)| name);
        let layout = choice("Layout", "How the library is arranged", &names);
        let appearance = adw::PreferencesGroup::builder().title("Appearance").build();
        appearance.add(&layout);
        let menu = choice("Main Menu", "How it looks", &["Visual Panel", "Compact"]);
        appearance.add(&menu);
        let place = choice(
            "Preferences",
            "Where they open",
            &["Full Page", "Side Panel"],
        );
        appearance.add(&place);
        let hint_mode = choice(
            "Button Hints",
            "What each button does, at the bottom of the window",
            &["While Using a Controller", "Always", "Never"],
        );
        let hint_style = choice(
            "Button Symbols",
            "",
            &["Same as the Controller", "Xbox", "PlayStation"],
        );
        let controller = adw::PreferencesGroup::builder().title("Controller").build();
        controller.add(&hint_mode);
        controller.add(&hint_style);

        let remove_all = adw::ButtonRow::builder().title("Remove All Games").build();
        // Not in the builder: that would replace the classes of the row
        remove_all.add_css_class("destructive-action");
        let danger = adw::PreferencesGroup::builder()
            .title("Danger Zone")
            .build();
        danger.add(&remove_all);

        let page = adw::PreferencesPage::builder()
            .title("General")
            .icon_name("user-home-symbolic")
            .build();
        page.add(&appearance);
        page.add(&behavior);
        page.add(&controller);
        page.add(&updates);
        page.add(&danger);
        let pages = gtk::Stack::builder().hexpand(true).vexpand(true).build();
        let list = gtk::Box::builder()
            // Its buttons do, for when they share the width
            .hexpand(false)
            .css_classes(["categories"])
            .width_request(170)
            .spacing(2)
            .orientation(gtk::Orientation::Vertical)
            .build();
        let mut categories: Vec<gtk::ToggleButton> = Vec::new();
        for page in [&page, &import.page, &online.page] {
            let title = page.title();
            pages.add_named(page, Some(&title));
            let text = gtk::Label::builder()
                .label(title.as_str())
                .xalign(0.0)
                .build();
            let button = gtk::ToggleButton::builder()
                .child(&text)
                .hexpand(true)
                .css_classes(["category"])
                .active(categories.is_empty())
                .build();
            button.set_group(categories.first());
            // Also the one that is active: it leaves the page inside of it
            button.connect_clicked(glib::clone!(
                #[weak]
                pages,
                move |_| pages.set_visible_child_name(&title)
            ));
            list.append(&button);
            categories.push(button);
        }

        let body = gtk::Box::builder().build();
        body.append(&list);
        body.append(&pages);
        let clamp = adw::Clamp::builder().maximum_size(900).child(&body).build();
        let back = gtk::Button::builder()
            .icon_name("go-previous-symbolic")
            .tooltip_text("Back")
            .action_name("win.go-back")
            .build();
        let header = adw::HeaderBar::builder()
            .title_widget(&adw::WindowTitle::new("", ""))
            .build();
        header.pack_start(&back);
        header.pack_start(
            &gtk::Label::builder()
                .label("Preferences")
                .css_classes(["page-name"])
                .build(),
        );
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&clamp));
        let widget = adw::BreakpointBin::builder()
            .width_request(300)
            .height_request(200)
            .css_classes(["reports", "preferences"])
            .child(&view)
            .build();
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            NARROW,
            adw::LengthUnit::Px,
        ));
        narrow.add_setter(
            &body,
            "orientation",
            Some(&gtk::Orientation::Vertical.to_value()),
        );
        narrow.add_setter(
            &list,
            "orientation",
            Some(&gtk::Orientation::Horizontal.to_value()),
        );
        narrow.add_setter(&list, "width-request", Some(&(-1).to_value()));
        narrow.add_setter(&list, "homogeneous", Some(&true.to_value()));
        for button in &categories {
            if let Some(text) = button.child() {
                narrow.add_setter(&text, "xalign", Some(&0.5f32.to_value()));
            }
        }
        widget.add_breakpoint(narrow);
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            widget,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| {
                if key != gdk::Key::Escape {
                    return glib::Propagation::Proceed;
                }
                let _ = widget.activate_action("win.go-back", None);
                glib::Propagation::Stop
            }
        ));
        widget.add_controller(keys);
        Self {
            widget,
            pages,
            categories,
            back,
            body,
            exit_after_launch,
            cover_launches_game,
            layout,
            menu,
            place,
            check_updates,
            check_now,
            hint_mode,
            hint_style,
            remove_all,
            import,
            online,
        }
    }

    /// Go to one of the categories.
    pub fn show(&self, page: &adw::PreferencesPage) {
        let title = page.title();
        self.pages.set_visible_child_name(&title);
        for button in &self.categories {
            let text = button.child().and_downcast::<gtk::Label>();
            button.set_active(text.is_some_and(|text| text.label() == title));
        }
    }

    fn category(&self) -> usize {
        let active = self.categories.iter().position(|one| one.is_active());
        active.unwrap_or_default()
    }

    fn has_focus(&self) -> bool {
        let focus = self.widget.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.widget))
    }

    pub(super) fn grab_focus(&self) {
        self.categories[self.category()].grab_focus();
    }

    /// To the category before or after, if there is one.
    pub(super) fn step(&self, step: isize) {
        let next = self.category().checked_add_signed(step);
        if let Some(button) = next.and_then(|next| self.categories.get(next)) {
            button.grab_focus();
            button.emit_clicked();
        }
    }

    /// From the removed games to the page that opened them. Returns whether it was there.
    pub(super) fn leave_removed(&self) -> bool {
        if self.pages.visible_child_name().as_deref() != Some(REMOVED) {
            return false;
        }
        self.show(&self.import.page);
        self.import.removed.grab_focus();
        true
    }

    /// With the controller.
    pub(super) fn move_focus(&self, direction: gtk::DirectionType) {
        use gtk::DirectionType::{Down, Left, Right, Up};
        let is_narrow = self.body.orientation() == gtk::Orientation::Vertical;
        let focus = self.widget.root().and_then(|root| root.focus());
        let in_header = focus.is_some_and(|focus| {
            focus.is_ancestor(&self.widget)
                && focus.ancestor(adw::HeaderBar::static_type()).is_some()
        });
        if in_header {
            match direction {
                Down => self.grab_focus(),
                Left | Right => {
                    directions::move_focus(&self.widget, direction);
                }
                _ => {}
            }
        } else if self.categories.iter().any(|button| button.has_focus()) {
            match direction {
                Up | Left if self.category() == 0 && (is_narrow || direction == Up) => {
                    self.back.grab_focus();
                }
                Up if is_narrow => {
                    self.back.grab_focus();
                }
                Down if is_narrow => {
                    self.pages.child_focus(gtk::DirectionType::TabForward);
                }
                Right if !is_narrow => {
                    self.pages.child_focus(gtk::DirectionType::TabForward);
                }
                Up | Left if is_narrow || direction == Up => self.step(-1),
                Down | Right => self.step(1),
                _ => {}
            }
        } else if !self.has_focus() {
            // The library beside the panel had it
            self.grab_focus();
        } else {
            let focused = || self.widget.root().and_then(|root| root.focus());
            let focus = focused();
            // At the ends the lists of libadwaita go on through the rest of the window
            if self.pages.child_focus(direction)
                && focused().is_some_and(|focus| focus.is_ancestor(&self.pages))
            {
                return;
            }
            if direction == (if is_narrow { Up } else { Left }) {
                self.grab_focus();
            } else if let Some(focus) = focus {
                // At the ends it stays where it is
                focus.grab_focus();
            }
        }
    }

    /// Open the list of the games the user removed. `restore` returns whether it worked.
    pub fn show_removed(
        &self,
        games: Vec<Game>,
        restore: impl Fn(Game) -> bool + Clone + 'static,
    ) -> Vec<gtk::Button> {
        let group = adw::PreferencesGroup::builder()
            .title("Removed Games")
            .build();
        let mut buttons = Vec::new();
        if games.is_empty() {
            group.set_description(Some("There are no removed games"));
        }
        for game in games {
            let row = adw::ActionRow::builder()
                .title(&game.name)
                .use_markup(false)
                .subtitle(source_name(base_source(&game.source)))
                .build();
            let button = gtk::Button::builder()
                .label("Restore")
                .valign(gtk::Align::Center)
                .build();
            button.connect_clicked(glib::clone!(
                #[weak]
                row,
                #[strong]
                restore,
                move |button| {
                    if restore(game.clone()) {
                        button.set_sensitive(false);
                        row.set_subtitle("Restored");
                    }
                }
            ));
            row.add_suffix(&button);
            group.add(&row);
            buttons.push(button);
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        if let Some(old) = self.pages.child_by_name(REMOVED) {
            self.pages.remove(&old);
        }
        self.pages.add_named(&page, Some(REMOVED));
        self.pages.set_visible_child_name(REMOVED);
        page.child_focus(gtk::DirectionType::TabForward);
        buttons
    }
}
