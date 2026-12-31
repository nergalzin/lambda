//! The main menu, in one of two styles. What it has does not change with the style.

use adw::prelude::*;
use gtk::glib;

use crate::query::SortMode;
use crate::settings::{Layout, MainMenu};
use crate::update::VERSION;

const COLUMNS: usize = 3;
const QUIT: &str = "quit";

/// It is made each time it opens. Layouts and orders are changed with the menu open, and the rest
/// closes it.
pub fn main_menu(style: MainMenu, sort: SortMode, shows_hidden: bool) -> gtk::Popover {
    let menu = gtk::Popover::builder()
        .has_arrow(false)
        .halign(gtk::Align::End)
        .css_classes(["background", "main-menu"])
        .build();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let hidden = row(&menu, "view-conceal-symbolic", "Show Hidden", "show-hidden");
    // Only says how it is: the whole row is the button
    let switch = gtk::Switch::builder()
        .active(shows_hidden)
        .can_focus(false)
        .can_target(false)
        .valign(gtk::Align::Center)
        .build();
    add_end(&hidden, &switch);
    let proton = row(&menu, "proton-symbolic", "Proton", "proton-games");
    let preferences = row(
        &menu,
        "applications-system-symbolic",
        "Preferences",
        "preferences",
    );
    add_end(&preferences, &note("Ctrl+,"));
    let quit = row(&menu, "application-exit-symbolic", "Quit Lambda", "quit");
    add_end(&quit, &note("Ctrl+Q"));
    quit.set_widget_name(QUIT);

    match style {
        MainMenu::Panel => {
            list.append(&heading("Layout"));
            let layouts = gtk::Box::builder().spacing(6).homogeneous(true).build();
            for (layout, id, name) in Layout::ALL {
                let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
                content.append(&picture(layout, 60, 42));
                content.append(&gtk::Label::new(Some(name)));
                let button = choice("win.layout", id);
                button.set_child(Some(&content));
                button.add_css_class("layout");
                layouts.append(&button);
            }
            list.append(&layouts);
            list.append(&heading("Sort"));
            list.append(&orders(|_| {}));
            list.append(&separator());
            list.append(&hidden);
            list.append(&proton);
            list.append(&preferences);
            list.append(&quit);
            list.append(&separator());
            let foot = gtk::Box::builder().css_classes(["foot"]).build();
            let version = note(&format!("Lambda {VERSION}"));
            version.set_hexpand(true);
            version.set_xalign(0.0);
            foot.append(&version);
            foot.append(&button(
                &menu,
                &gtk::Label::new(Some("Check for Updates")),
                "check-updates",
            ));
            foot.append(&button(&menu, &gtk::Label::new(Some("About")), "about"));
            list.append(&foot);
        }
        MainMenu::Compact => {
            let layouts = content("view-grid-symbolic", "Layout");
            layouts.add_css_class("line");
            for (layout, id, name) in Layout::ALL {
                let button = choice("win.layout", id);
                button.set_child(Some(&picture(layout, 23, 16)));
                button.set_tooltip_text(Some(name));
                button.set_valign(gtk::Align::Center);
                layouts.append(&button);
            }
            list.append(&layouts);

            let line = content("view-sort-descending-symbolic", "Sort");
            let current = note(label_of(sort));
            line.append(&current);
            let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
            line.append(&arrow);
            let sort = gtk::ToggleButton::builder().child(&line).build();
            let orders = orders(move |mode| current.set_label(label_of(mode)));
            orders.set_visible(false);
            sort.bind_property("active", &orders, "visible").build();
            sort.connect_active_notify(move |sort| {
                arrow.set_icon_name(Some(if sort.is_active() {
                    "pan-up-symbolic"
                } else {
                    "pan-down-symbolic"
                }));
            });
            sort.add_css_class("opener");
            list.append(&sort);
            list.append(&orders);
            list.append(&hidden);
            list.append(&separator());
            list.append(&proton);
            list.append(&preferences);
            list.append(&separator());
            list.append(&row(
                &menu,
                "software-update-available-symbolic",
                "Check for Updates",
                "check-updates",
            ));
            list.append(&row(&menu, "help-about-symbolic", "About Lambda", "about"));
            list.append(&separator());
            list.append(&quit);
        }
    }
    menu.set_child(Some(&list));
    menu
}

/// The focus goes to the button that closes Lambda.
pub fn focus_quit(menu: &gtk::Popover) {
    let mut child = menu.child().and_then(|list| list.first_child());
    while let Some(widget) = child {
        if widget.widget_name() == QUIT {
            widget.grab_focus();
            return;
        }
        child = widget.next_sibling();
    }
}

fn label_of(mode: SortMode) -> &'static str {
    let mut all = SortMode::ALL.into_iter();
    all.find(|(one, ..)| *one == mode)
        .map_or("", |(.., label)| label)
}

fn orders(chosen: impl Fn(SortMode) + Clone + 'static) -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_homogeneous(true)
        .column_spacing(6)
        .row_spacing(6)
        .css_classes(["orders"])
        .build();
    for (position, (mode, id, label)) in SortMode::ALL.into_iter().enumerate() {
        let button = choice("win.sort", id);
        button.set_child(Some(&gtk::Label::new(Some(label))));
        let chosen = chosen.clone();
        button.connect_clicked(move |_| chosen(mode));
        let (column, line) = (position % COLUMNS, position / COLUMNS);
        grid.attach(&button, column as i32, line as i32, 1, 1);
    }
    grid
}

/// One of the values of an action, which also says which one is active.
fn choice(action: &str, id: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.set_action_target_value(Some(&id.to_variant()));
    button.set_action_name(Some(action));
    button.add_css_class("choice");
    button
}

/// A button that closes the menu before its action, which may open something else.
fn button(menu: &gtk::Popover, child: &impl IsA<gtk::Widget>, action: &str) -> gtk::Button {
    let button = gtk::Button::builder().child(child).build();
    let action = format!("win.{action}");
    button.connect_clicked(glib::clone!(
        #[weak]
        menu,
        move |_| {
            menu.popdown();
            let _ = menu.activate_action(&action, None);
        }
    ));
    button
}

fn row(menu: &gtk::Popover, icon: &str, text: &str, action: &str) -> gtk::Button {
    button(menu, &content(icon, text), action)
}

fn content(icon: &str, text: &str) -> gtk::Box {
    let content = gtk::Box::builder().spacing(12).build();
    content.append(&gtk::Image::from_icon_name(icon));
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .hexpand(true)
        .build();
    content.append(&label);
    content
}

fn add_end(row: &gtk::Button, widget: &impl IsA<gtk::Widget>) {
    if let Some(content) = row.child().and_downcast::<gtk::Box>() {
        content.append(widget);
    }
}

fn note(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(["note"])
        .build()
}

fn heading(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .css_classes(["title"])
        .build()
}

fn separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

/// A drawing of the layout, in the color of the text.
fn picture(layout: Layout, width: i32, height: i32) -> gtk::DrawingArea {
    // In a page of 60 by 42
    let grid = |x: f64, y: f64, columns: u32, width: f64, height: f64| {
        (0..columns * 2).map(move |n| {
            let (column, line) = (f64::from(n % columns), f64::from(n / columns));
            let gap = 3.0;
            (
                x + column * (width + gap),
                y + line * (height + gap),
                width,
                height,
            )
        })
    };
    let mut parts = Vec::new();
    match layout {
        Layout::Stage => {
            parts.push((0.0, 0.0, 60.0, 26.0));
            parts.extend((0..5).map(|n| (f64::from(n) * 12.5, 29.0, 10.0, 13.0)));
        }
        Layout::Split => {
            parts.push((0.0, 0.0, 25.0, 42.0));
            parts.extend(grid(28.0, 0.0, 2, 14.5, 19.5));
        }
        Layout::Scroll => {
            parts.push((0.0, 0.0, 60.0, 12.0));
            parts.extend(grid(0.0, 15.0, 4, 12.75, 12.0));
        }
    }
    let area = gtk::DrawingArea::builder()
        .content_width(width)
        .content_height(height)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |area, context, width, height| {
        let color = area.color();
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            f64::from(color.alpha()) * 0.65,
        );
        context.scale(f64::from(width) / 60.0, f64::from(height) / 42.0);
        for &(x, y, width, height) in &parts {
            context.rectangle(x, y, width, height);
        }
        let _ = context.fill();
    });
    area
}
