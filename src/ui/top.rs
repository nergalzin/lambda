//! The bar on top of the window: the tabs or the search, and the menus.

use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::ui::hero::menu_button;
use crate::ui::tabs::Tabs;

pub struct Top {
    pub widget: gtk::WindowHandle,
    pub tabs: Rc<Tabs>,
    pub search: gtk::SearchEntry,
    pub search_button: gtk::ToggleButton,
    pub edit_collection: gtk::Button,
    pub add: gtk::MenuButton,
    pub menu: gtk::MenuButton,
    pages: gtk::Stack,
}

impl Top {
    pub fn new(add: &gio::Menu) -> Self {
        let tabs = Tabs::new();
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search by name or developer")
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        // Instant: filtering takes less than a frame
        search.set_search_delay(0);
        let search_box = adw::Clamp::builder()
            .maximum_size(480)
            .halign(gtk::Align::Fill)
            .child(&search)
            .build();
        let pages = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(140)
            .hexpand(true)
            .hhomogeneous(false)
            .build();
        pages.add_named(&tabs.widget, Some("tabs"));
        pages.add_named(&search_box, Some("search"));

        let edit_collection = gtk::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text("Edit Collection")
            .action_name("win.edit-collection")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .visible(false)
            .build();
        let search_button = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text("Search")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let add = menu_button("list-add-symbolic", "Add Games", add);
        // What it opens is made by the window
        let menu = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .primary(true)
            .build();

        let content = gtk::Box::builder().css_classes(["top"]).spacing(2).build();
        content.append(&gtk::WindowControls::new(gtk::PackType::Start));
        content.append(&pages);
        content.append(&edit_collection);
        content.append(&search_button);
        content.append(&add);
        content.append(&menu);
        content.append(&gtk::WindowControls::new(gtk::PackType::End));
        Self {
            widget: gtk::WindowHandle::builder().child(&content).build(),
            tabs,
            search,
            search_button,
            edit_collection,
            add,
            menu,
            pages,
        }
    }

    pub fn is_searching(&self) -> bool {
        self.pages.visible_child_name().as_deref() == Some("search")
    }

    pub fn show_search(&self, search: bool) {
        self.pages
            .set_visible_child_name(if search { "search" } else { "tabs" });
        self.search_button.set_active(search);
    }
}
