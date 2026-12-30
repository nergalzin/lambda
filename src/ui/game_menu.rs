//! What can be done with a game. The menus of GTK do not show icons beside the text.

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::game::Game;
use crate::heroic_proton::heroic_id;
use crate::online::steam_id;
use crate::platform::badge;

const WEB_SEARCHES: [(&str, &str); 6] = [
    ("IGDB", "https://www.igdb.com/search?type=1&q="),
    (
        "SteamGridDB",
        "https://www.steamgriddb.com/search/grids?term=",
    ),
    ("ProtonDB", "https://www.protondb.com/search?q="),
    (
        "PCGamingWiki",
        "https://www.pcgamingwiki.com/w/index.php?search=",
    ),
    ("Lutris", "https://lutris.net/games?q="),
    ("HowLongToBeat", "https://howlongtobeat.com/?q="),
];

const CLASS: &str = "game-menu";
const MAIN: &str = "main";
const WEB: &str = "web";

/// What the page shows now, which the menu does not repeat.
#[derive(Clone, Copy, Default)]
pub struct InPage {
    /// The buttons of the favorites and the collections
    pub quick_buttons: bool,
    /// The one of the launcher of the game
    pub client: bool,
}

/// The menu closes before the action, which may open something else.
pub fn game_menu(game: &Game, in_page: InPage) -> gtk::Popover {
    let menu = gtk::Popover::builder()
        .has_arrow(false)
        .css_classes(["background", CLASS])
        .accessible_role(gtk::AccessibleRole::Menu)
        .build();
    let pages = gtk::Stack::builder()
        .vhomogeneous(false)
        .hhomogeneous(true)
        .build();
    let id = game.game_id.to_variant();
    let action = |icon: &str, text: &str, action: &'static str, target: &glib::Variant| {
        let row = row(Some(icon).filter(|icon| !icon.is_empty()), text);
        let target = target.clone();
        row.connect_clicked(glib::clone!(
            #[weak]
            menu,
            move |_| {
                menu.popdown();
                let _ = menu.activate_action(action, Some(&target));
            }
        ));
        row
    };
    let show = |row: &gtk::Button, page: &'static str| {
        row.connect_clicked(glib::clone!(
            #[weak]
            menu,
            move |_| {
                show_page(&menu, page);
            }
        ));
    };

    let main = column();
    main.append(&action(
        "media-playback-start-symbolic",
        "Play",
        "win.launch",
        &id,
    ));
    if !in_page.quick_buttons {
        let (icon, text) = if game.favorite {
            ("starred-symbolic", "Remove From Favorites")
        } else {
            ("star-outline-symbolic", "Add to Favorites")
        };
        main.append(&action(icon, text, "win.favorite", &id));
        main.append(&action(
            "user-bookmarks-symbolic",
            "Collections…",
            "win.collections",
            &id,
        ));
    }
    if steam_id(game).is_some() || heroic_id(game).is_some() {
        main.append(&action("proton-symbolic", "Proton…", "win.proton", &id));
    }
    if let Some(badge) = badge(game).filter(|_| !in_page.client) {
        let text = format!("Open {}", badge.client.name);
        main.append(&action(
            "applications-games-symbolic",
            &text,
            "win.open-client",
            &id,
        ));
    }
    let web_row = row(Some("system-search-symbolic"), "Search on the Web");
    if let Some(content) = web_row.child().and_downcast::<gtk::Box>() {
        content.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    }
    show(&web_row, WEB);
    main.append(&web_row);
    main.append(&separator());
    main.append(&action("document-edit-symbolic", "Edit", "win.edit", &id));
    main.append(&action("cover-symbolic", "Cover…", "win.cover", &id));
    main.append(&action(
        "image-x-generic-symbolic",
        "Background…",
        "win.background",
        &id,
    ));
    main.append(&separator());
    let (icon, text) = if game.hidden {
        ("view-reveal-symbolic", "Unhide")
    } else {
        ("view-conceal-symbolic", "Hide")
    };
    main.append(&action(icon, text, "win.hide", &id));
    let remove = action("user-trash-symbolic", "Remove", "win.remove", &id);
    remove.add_css_class("danger");
    main.append(&remove);

    let web = column();
    let back = row(Some("go-previous-symbolic"), "Search on the Web");
    show(&back, MAIN);
    web.append(&back);
    web.append(&separator());
    for (name, url) in WEB_SEARCHES {
        web.append(&action("", name, "win.web-search", &url.to_variant()));
    }

    pages.add_named(&main, Some(MAIN));
    pages.add_named(&web, Some(WEB));
    menu.set_child(Some(&pages));

    add_keys(&menu);
    menu
}

fn add_keys(menu: &gtk::Popover) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        menu,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, _| {
            let direction = match key {
                gdk::Key::Up => gtk::DirectionType::Up,
                gdk::Key::Down => gtk::DirectionType::Down,
                gdk::Key::Left => gtk::DirectionType::Left,
                gdk::Key::Right => gtk::DirectionType::Right,
                _ => return glib::Propagation::Proceed,
            };
            if let Some(window) = menu.root().and_downcast::<gtk::Window>() {
                gtk::prelude::GtkWindowExt::set_focus_visible(&window, true);
            }
            move_focus(&menu, direction);
            glib::Propagation::Stop
        }
    ));
    menu.add_controller(keys);
}

/// The same menu with a list to choose from. `choose` gets the position.
pub(super) fn choices(
    options: &[String],
    current: Option<usize>,
    choose: impl Fn(usize) + 'static,
) -> gtk::Popover {
    let menu = gtk::Popover::builder()
        .has_arrow(false)
        .css_classes(["background", CLASS])
        .accessible_role(gtk::AccessibleRole::Menu)
        .build();
    let choose = std::rc::Rc::new(choose);
    let list = column();
    for (position, text) in options.iter().enumerate() {
        let row = row(Some("object-select-symbolic"), text);
        if current != Some(position)
            && let Some(mark) = row.child().and_then(|content| content.first_child())
        {
            // It keeps its place
            mark.set_opacity(0.0);
        }
        row.connect_clicked(glib::clone!(
            #[weak]
            menu,
            #[strong]
            choose,
            move |_| {
                menu.popdown();
                choose(position);
            }
        ));
        list.append(&row);
    }
    let pages = gtk::Stack::new();
    pages.add_named(&list, Some(MAIN));
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(420)
        .child(&pages)
        .build();
    menu.set_child(Some(&scrolled));
    add_keys(&menu);
    menu
}

/// The texts of the page that is shown.
pub fn texts(menu: &gtk::Popover) -> Vec<String> {
    let text = |row: gtk::Button| {
        let label = row.child()?.first_child()?;
        let label = std::iter::successors(Some(label), |widget| widget.next_sibling())
            .find_map(|widget| widget.downcast::<gtk::Label>().ok())?;
        Some(label.text().to_string())
    };
    rows(menu).into_iter().filter_map(text).collect()
}

pub(super) fn is_game_menu(menu: &gtk::Popover) -> bool {
    menu.has_css_class(CLASS)
}

/// Up and down go around; right and left open and leave the searches.
pub(super) fn move_focus(menu: &gtk::Popover, direction: gtk::DirectionType) {
    let rows = rows(menu);
    let current = rows.iter().position(|row| row.has_focus());
    let next = match (direction, current) {
        (gtk::DirectionType::Left, _) => {
            go_back(menu);
            return;
        }
        (gtk::DirectionType::Right, Some(current)) => {
            let opens = rows[current]
                .child()
                .and_then(|content| content.last_child())
                .is_some_and(|last| last.is::<gtk::Image>());
            if opens {
                show_page(menu, WEB);
            }
            return;
        }
        (gtk::DirectionType::Up, Some(current)) => (current + rows.len() - 1) % rows.len(),
        (gtk::DirectionType::Up, None) => rows.len().saturating_sub(1),
        (gtk::DirectionType::Down, Some(current)) => (current + 1) % rows.len(),
        _ => 0,
    };
    if let Some(row) = rows.get(next) {
        row.grab_focus();
    }
}

/// From the searches to the rest. Returns whether it was there.
pub(super) fn go_back(menu: &gtk::Popover) -> bool {
    let is_in_web =
        pages(menu).is_some_and(|pages| pages.visible_child_name().as_deref() == Some(WEB));
    if is_in_web {
        show_page(menu, MAIN);
    }
    is_in_web
}

fn show_page(menu: &gtk::Popover, name: &str) {
    if let Some(pages) = pages(menu) {
        pages.set_visible_child_name(name);
        let rows = rows(menu);
        // Back to the one that opened the page
        let opener = rows.iter().find(|row| {
            let last = row.child().and_then(|content| content.last_child());
            last.is_some_and(|last| last.is::<gtk::Image>())
        });
        if let Some(row) = opener.or(rows.first()) {
            row.grab_focus();
        }
    }
}

fn pages(menu: &gtk::Popover) -> Option<gtk::Stack> {
    let child = menu.child()?;
    let scrolled = child.downcast_ref::<gtk::ScrolledWindow>();
    match scrolled.and_then(|scrolled| scrolled.child()) {
        Some(view) => view.first_child().and_downcast(),
        None => child.downcast().ok(),
    }
}

fn rows(menu: &gtk::Popover) -> Vec<gtk::Button> {
    let page = pages(menu).and_then(|pages| pages.visible_child());
    let first = page.and_then(|page| page.first_child());
    std::iter::successors(first, |widget| widget.next_sibling())
        .filter_map(|widget| widget.downcast().ok())
        .collect()
}

fn row(icon: Option<&str>, text: &str) -> gtk::Button {
    let content = gtk::Box::builder().spacing(12).build();
    if let Some(icon) = icon {
        content.append(&gtk::Image::from_icon_name(icon));
    }
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .hexpand(true)
        .build();
    content.append(&label);
    let row = gtk::Button::builder()
        .child(&content)
        .accessible_role(gtk::AccessibleRole::MenuItem)
        .build();
    row.add_css_class("flat");
    row
}

fn column() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, 0)
}

fn separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}
