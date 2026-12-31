//! Moving the focus of a page with a controller, by where things are in it.

use adw::prelude::*;
use gtk::DirectionType;
use gtk::graphene::Rect;

/// GTK makes the buttons of the window (close, maximize) for the pointer only, and makes them again
/// when the settings of the desktop change.
pub fn reach_window_buttons(parent: &impl IsA<gtk::Widget>) {
    let mut child = parent.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.is::<gtk::WindowControls>() {
            // The group refuses the focus for all of them
            widget.set_can_focus(true);
            let mut button = widget.first_child();
            while let Some(one) = button {
                one.set_can_focus(true);
                one.set_focusable(one.is::<gtk::Button>());
                button = one.next_sibling();
            }
        } else if widget.is_mapped() {
            reach_window_buttons(&widget);
        }
    }
}

struct Place {
    widget: gtk::Widget,
    bounds: Rect,
    in_header: bool,
}

/// Up and down go to the nearest line, left and right stay in theirs. The ends of the first line
/// go on to the header bar, which is over it. Returns whether the focus moved.
pub fn move_focus(page: &impl IsA<gtk::Widget>, direction: DirectionType) -> bool {
    let page = page.upcast_ref::<gtk::Widget>();
    let mut places = Vec::new();
    collect(page, page, &mut places);
    let focus = page.root().and_then(|root| root.focus());
    // The last one is the innermost
    let now = focus.and_then(|focus| {
        places
            .iter()
            .rposition(|place| focus == place.widget || focus.is_ancestor(&place.widget))
    });
    let Some(now) = now else {
        return page.child_focus(DirectionType::TabForward);
    };
    let now = places.swap_remove(now);
    next(&now, &places, direction).is_some_and(|place| place.widget.grab_focus())
}

fn collect(page: &gtk::Widget, parent: &gtk::Widget, places: &mut Vec<Place>) {
    let mut child = parent.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if !widget.is_mapped() || !widget.is_sensitive() || !widget.can_focus() {
            continue;
        }
        // These have the part with the focus inside
        let is_whole = widget.is::<gtk::Editable>()
            || widget.is::<gtk::MenuButton>()
            || widget.is::<gtk::Button>();
        let is_view = widget.is::<gtk::ScrolledWindow>() || widget.is::<gtk::Viewport>();
        if (is_whole || widget.is_focusable() && !is_view)
            && let Some(bounds) = widget.compute_bounds(page)
        {
            places.push(Place {
                in_header: widget.ancestor(adw::HeaderBar::static_type()).is_some(),
                widget: widget.clone(),
                bounds,
            });
        }
        if !is_whole {
            collect(page, &widget, places);
        }
    }
}

fn next<'a>(now: &Place, places: &'a [Place], direction: DirectionType) -> Option<&'a Place> {
    let is_vertical = matches!(direction, DirectionType::Up | DirectionType::Down);
    // What is scrolled out can be behind the header bar, or over it
    let near = || {
        places
            .iter()
            .filter(|place| place.in_header == now.in_header)
    };
    let header = || places.iter().filter(|place| place.in_header);
    if !is_vertical {
        let line = near().filter(|place| same_line(&now.bounds, &place.bounds));
        if let Some(place) = nearest_aside(now, line, direction) {
            return Some(place);
        }
        let is_first = !near().any(|place| is_over(&place.bounds, &now.bounds));
        return (!now.in_header && is_first)
            .then(|| nearest_aside(now, header(), direction))
            .flatten();
    }
    let is_up = direction == DirectionType::Up;
    let is_ahead = |place: &&Place| {
        if is_up {
            is_over(&place.bounds, &now.bounds)
        } else {
            is_over(&now.bounds, &place.bounds)
        }
    };
    let mut ahead: Vec<_> = near().filter(is_ahead).collect();
    if ahead.is_empty() {
        ahead = match (is_up, now.in_header) {
            (true, false) => header().collect(),
            (false, true) => places
                .iter()
                .filter(|place| !place.in_header && is_ahead(place))
                .collect(),
            _ => return None,
        };
    }
    let distance = |place: &&&Place| {
        if is_up {
            now.bounds.y() - bottom(&place.bounds)
        } else {
            place.bounds.y() - bottom(&now.bounds)
        }
    };
    let first = ahead
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    let aside = |place: &&&Place| (middle(&place.bounds) - middle(&now.bounds)).abs();
    ahead
        .iter()
        .filter(|place| same_line(&first.bounds, &place.bounds))
        .min_by(|a, b| aside(a).total_cmp(&aside(b)))
        .copied()
}

fn nearest_aside<'a>(
    now: &Place,
    places: impl Iterator<Item = &'a Place>,
    direction: DirectionType,
) -> Option<&'a Place> {
    let distance = |place: &Place| {
        if direction == DirectionType::Right {
            place.bounds.x() - right(&now.bounds)
        } else {
            now.bounds.x() - right(&place.bounds)
        }
    };
    places
        .filter(|place| distance(place) > -1.0)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

fn right(bounds: &Rect) -> f32 {
    bounds.x() + bounds.width()
}

fn bottom(bounds: &Rect) -> f32 {
    bounds.y() + bounds.height()
}

fn middle(bounds: &Rect) -> f32 {
    bounds.x() + bounds.width() / 2.0
}

fn is_over(a: &Rect, b: &Rect) -> bool {
    bottom(a) <= b.y() + 1.0
}

fn same_line(a: &Rect, b: &Rect) -> bool {
    let shared = bottom(a).min(bottom(b)) - a.y().max(b.y());
    shared > a.height().min(b.height()) / 3.0
}
