//! The legend at the bottom of the window: what each button of the controller does right now.

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::{cairo, pango};

use crate::gamepad::Family;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pad {
    South,
    East,
    West,
    North,
    Previous,
    Next,
    Start,
}

impl Pad {
    /// What is written on the button, or the name of the symbol that is drawn on it.
    pub fn name(self, family: Family) -> &'static str {
        match (family, self) {
            (Family::Xbox, Self::South) => "A",
            (Family::Xbox, Self::East) => "B",
            (Family::Xbox, Self::West) => "X",
            (Family::Xbox, Self::North) => "Y",
            (Family::Xbox, Self::Previous) => "LB",
            (Family::Xbox, Self::Next) => "RB",
            (Family::Xbox, Self::Start) => "Menu",
            (Family::Playstation, Self::South) => "Cross",
            (Family::Playstation, Self::East) => "Circle",
            (Family::Playstation, Self::West) => "Square",
            (Family::Playstation, Self::North) => "Triangle",
            (Family::Playstation, Self::Previous) => "L1",
            (Family::Playstation, Self::Next) => "R1",
            (Family::Playstation, Self::Start) => "OPTIONS",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::North => "north",
            _ => "pill",
        }
    }
}

/// Where the user is, as far as the buttons care.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Context {
    Menu,
    Dialog,
    /// The reports, or the versions of Proton
    Page,
    /// The games with their versions
    Protons,
    Preferences,
    Library {
        on_game: bool,
    },
    Hidden {
        on_game: bool,
    },
    Search {
        on_game: bool,
    },
}

pub type Hint = (&'static [Pad], &'static str);

pub fn hints(context: Context) -> Vec<Hint> {
    const MENU: Hint = (&[Pad::West], "Game Menu");
    const SOURCES: Hint = (&[Pad::Previous, Pad::Next], "Sources");
    const CATEGORIES: Hint = (&[Pad::Previous, Pad::Next], "Categories");
    const MAIN_MENU: Hint = (&[Pad::Start], "Main Menu");
    let accept = |on_game| -> Hint { (&[Pad::South], if on_game { "Play" } else { "Select" }) };
    let back = |label| -> Hint { (&[Pad::East], label) };
    let search: Hint = (&[Pad::North], "Search");
    match context {
        Context::Menu | Context::Dialog => vec![accept(false), back("Close")],
        Context::Preferences => vec![accept(false), CATEGORIES, back("Back")],
        Context::Page => vec![accept(false), back("Back")],
        Context::Protons => vec![
            accept(false),
            (&[Pad::Previous, Pad::Next], "Launchers"),
            back("Back"),
        ],
        Context::Library { on_game } => {
            let mut hints = vec![accept(on_game)];
            hints.extend(on_game.then_some(MENU));
            hints.extend([search, SOURCES, MAIN_MENU]);
            hints.extend(on_game.then_some(back("Quit")));
            hints
        }
        Context::Hidden { on_game: true } => vec![accept(true), MENU, search, back("Back")],
        Context::Hidden { on_game: false } => vec![accept(false), search, back("Back")],
        Context::Search { on_game: true } => vec![accept(true), MENU, back("Close Search")],
        Context::Search { on_game: false } => vec![back("Close Search")],
    }
}

pub struct HintBar {
    /// As wide as the window, with the legend in its center.
    pub widget: gtk::Revealer,
    pub items: gtk::Box,
    shown: RefCell<Option<(Vec<Hint>, Family)>>,
}

impl HintBar {
    pub fn new() -> Self {
        let items = gtk::Box::builder()
            .halign(gtk::Align::Center)
            .css_classes(["hint-items"])
            .build();
        // A legend that does not fit is cut: it must not make the window wider
        let strip = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&items)
            .hexpand(true)
            .can_target(false)
            .can_focus(false)
            .css_classes(["hint-strip"])
            .build();
        let widget = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::SlideUp)
            .child(&strip)
            .build();
        Self {
            widget,
            items,
            shown: RefCell::default(),
        }
    }

    pub fn show(&self, hints: Vec<Hint>, family: Family) {
        let new = Some((hints, family));
        if *self.shown.borrow() == new {
            return;
        }
        while let Some(child) = self.items.first_child() {
            self.items.remove(&child);
        }
        for (pads, label) in new.as_ref().map(|(hints, _)| hints).into_iter().flatten() {
            let item = gtk::Box::builder().spacing(6).css_classes(["hint"]).build();
            for pad in *pads {
                item.append(&glyph(*pad, family));
            }
            item.append(&gtk::Label::new(Some(label)));
            self.items.append(&item);
        }
        self.shown.replace(new);
    }

    /// The legend as text: `["A Play", "LB RB Sources"]`.
    pub fn text(&self) -> Vec<String> {
        let shown = self.shown.borrow();
        let Some((hints, family)) = shown.as_ref() else {
            return Vec::new();
        };
        let text = |(pads, label): &Hint| {
            let mut words: Vec<_> = pads.iter().map(|pad| pad.name(*family)).collect();
            words.push(label);
            words.join(" ")
        };
        hints.iter().map(text).collect()
    }
}

impl Default for HintBar {
    fn default() -> Self {
        Self::new()
    }
}

const SIZE: i32 = 22;
const LINE: f64 = 1.8;

/// A button. Its symbol is drawn: fonts put letters off the center, and have the symbols of
/// PlayStation in other sizes and weights.
fn glyph(pad: Pad, family: Family) -> gtk::DrawingArea {
    let name = pad.name(family);
    let brand = match family {
        Family::Xbox => "xbox",
        Family::Playstation => "playstation",
    };
    let area = gtk::DrawingArea::builder()
        .content_height(SIZE)
        .content_width(SIZE)
        .valign(gtk::Align::Center)
        .css_classes(["pad", brand, pad.class()])
        .build();
    area.update_property(&[gtk::accessible::Property::Label(name)]);
    if pad.class() == "pill" && name != "Menu" {
        let (ink, _) = text(&area, name).pixel_extents();
        area.set_content_width(ink.width() + 14);
    }
    area.set_draw_func(move |area, context, width, height| {
        let color = area.color();
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            color.alpha().into(),
        );
        context.set_line_width(LINE);
        context.set_line_join(cairo::LineJoin::Round);
        context.set_line_cap(cairo::LineCap::Round);
        let (x, y) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        match name {
            "Cross" => {
                context.move_to(x - 4.0, y - 4.0);
                context.line_to(x + 4.0, y + 4.0);
                context.move_to(x + 4.0, y - 4.0);
                context.line_to(x - 4.0, y + 4.0);
            }
            "Circle" => context.arc(x, y, 4.8, 0.0, std::f64::consts::TAU),
            "Square" => context.rectangle(x - 4.1, y - 4.1, 8.2, 8.2),
            "Triangle" => {
                // It is heavy at the bottom: it looks centered a little higher
                context.move_to(x, y - 5.2);
                context.line_to(x + 5.0, y + 3.4);
                context.line_to(x - 5.0, y + 3.4);
                context.close_path();
            }
            "Menu" => {
                for line in [-3.5, 0.0, 3.5] {
                    context.move_to(x - 4.5, y + line);
                    context.line_to(x + 4.5, y + line);
                }
            }
            _ => {
                let layout = text(area, name);
                let (ink, _) = layout.pixel_extents();
                context.move_to(
                    x - f64::from(ink.x()) - f64::from(ink.width()) / 2.0,
                    y - f64::from(ink.y()) - f64::from(ink.height()) / 2.0,
                );
                pangocairo::functions::show_layout(context, &layout);
                return;
            }
        }
        let _ = context.stroke();
    });
    area
}

fn text(area: &gtk::DrawingArea, text: &str) -> pango::Layout {
    let layout = area.create_pango_layout(Some(text));
    let mut font = pango::FontDescription::new();
    font.set_family("Sans");
    font.set_weight(pango::Weight::Bold);
    font.set_absolute_size(f64::from(11 * pango::SCALE));
    layout.set_font_description(Some(&font));
    layout
}
