//! The page of the library: the image of the game that is chosen, and over it the bar on top, the
//! game and the others, arranged as the layout says.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

use crate::art::{Art, Shape};
use crate::settings::Layout;
use crate::ui::games::Games;
use crate::ui::hero::Hero;

const FADE: u32 = 260;
const FOLD: u32 = 200;
/// Narrower than this there is no room for two sides.
const SPLIT_ROOM: i32 = 780;
/// What is between the grid and its first cover (see style.css)
const GRID_EDGE: i32 = 27;
/// The room of the game on top when it is small
const FOLDED: i32 = 92;
const SIDE: f64 = 0.42;
/// Behind a game without images
const PLAIN: gdk::RGBA = gdk::RGBA::new(0.085, 0.12, 0.10, 1.0);
const SIZES: [&str; 5] = ["size-1", "size-2", "size-3", "size-4", "size-5"];

/// What the size of the window decides about its parts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fit {
    title: usize,
    line: bool,
    few_buttons: bool,
    zoom: f64,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Stage {
        pub top: OnceCell<gtk::Widget>,
        pub empty: OnceCell<adw::StatusPage>,
        pub hero: OnceCell<Rc<Hero>>,
        pub games: OnceCell<Rc<Games>>,
        pub layout: Cell<Layout>,
        pub is_empty: Cell<bool>,
        pub art: RefCell<Option<Art>>,
        pub old_art: RefCell<Option<Art>>,
        /// How much of the new image is seen
        pub fade: Cell<f64>,
        pub fading: RefCell<Option<adw::TimedAnimation>>,
        /// The game on top is small, because the grid is scrolled
        pub is_folded: Cell<bool>,
        pub fold: Cell<f64>,
        pub fold_from: Cell<i32>,
        pub folding: RefCell<Option<adw::TimedAnimation>>,
        pub hero_height: Cell<i32>,
        /// The grid needs the room
        pub can_fold: Cell<bool>,
        pub(super) fit: Cell<Fit>,
        pub is_fitting: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "LambdaStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("stage");
        }
    }

    impl ObjectImpl for Stage {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            match orientation {
                gtk::Orientation::Horizontal => (320, 1100, -1, -1),
                _ => (320, 760, -1, -1),
            }
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            self.obj().arrange(width, height);
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            self.obj().draw(snapshot);
            self.parent_snapshot(snapshot);
        }
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Stage {
    pub fn new(
        top: &impl IsA<gtk::Widget>,
        hero: &Rc<Hero>,
        games: &Rc<Games>,
        empty: &adw::StatusPage,
        layout: Layout,
    ) -> Self {
        let stage: Self = glib::Object::new();
        stage.set_overflow(gtk::Overflow::Hidden);
        stage.set_vexpand(true);
        let imp = stage.imp();
        // In the order of the keyboard
        for child in [
            top.upcast_ref::<gtk::Widget>(),
            hero.widget.upcast_ref(),
            games.view.upcast_ref(),
            empty.upcast_ref(),
        ] {
            child.set_parent(&stage);
        }
        let _ = imp.top.set(top.clone().upcast());
        let _ = imp.hero.set(hero.clone());
        let _ = imp.games.set(games.clone());
        let _ = imp.empty.set(empty.clone());
        imp.fade.set(1.0);
        imp.fold.set(1.0);
        games.scroll().connect_value_changed(glib::clone!(
            #[weak]
            stage,
            move |scroll| stage.follow_scroll(scroll)
        ));
        // While the game on top is big the grid goes on below the window: what is chosen there
        // has to be seen
        games.connect_select(glib::clone!(
            #[weak]
            stage,
            move |in_first_row| {
                if stage.arrangement() == Layout::Scroll {
                    stage.set_folded(!in_first_row && stage.imp().can_fold.get(), true);
                }
            }
        ));
        stage.set_layout(layout);
        stage.set_empty(false);
        stage
    }

    pub(super) fn hero(&self) -> &Rc<Hero> {
        self.imp().hero.get().expect("set by new()")
    }

    fn games(&self) -> &Rc<Games> {
        self.imp().games.get().expect("set by new()")
    }

    pub fn layout(&self) -> Layout {
        self.imp().layout.get()
    }

    pub fn set_layout(&self, layout: Layout) {
        self.imp().layout.set(layout);
        self.set_folded(false, false);
        self.games().set_grid(layout != Layout::Stage);
        self.queue_allocate();
        self.queue_draw();
    }

    /// The layout that fits in the window.
    pub fn arrangement(&self) -> Layout {
        match self.layout() {
            Layout::Split if (1..SPLIT_ROOM).contains(&self.width()) => Layout::Scroll,
            layout => layout,
        }
    }

    /// The image that is best for the place it has.
    pub fn shape(&self) -> Shape {
        if self.arrangement() == Layout::Split {
            Shape::Tall
        } else {
            Shape::Wide
        }
    }

    /// Without games, there is only an explanation.
    pub fn set_empty(&self, is_empty: bool) {
        let imp = self.imp();
        imp.is_empty.set(is_empty);
        imp.empty.get().expect("set by new()").set_visible(is_empty);
        self.hero().widget.set_visible(!is_empty);
        self.games().view.set_visible(!is_empty);
        self.queue_allocate();
    }

    pub fn is_empty(&self) -> bool {
        self.imp().is_empty.get()
    }

    pub fn art(&self) -> Option<Art> {
        self.imp().art.borrow().clone()
    }

    pub fn set_art(&self, art: Option<Art>) {
        let imp = self.imp();
        imp.old_art.replace(imp.art.replace(art));
        if let Some(old) = imp.fading.take() {
            old.pause();
        }
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = stage)]
            self,
            move |value| {
                stage.imp().fade.set(value);
                if value >= 1.0 {
                    stage.imp().old_art.take();
                }
                stage.queue_draw();
            }
        ));
        let animation = adw::TimedAnimation::new(self, 0.0, 1.0, FADE, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        animation.play();
        imp.fading.replace(Some(animation));
    }

    // Making room for the grid

    fn follow_scroll(&self, scroll: &gtk::Adjustment) {
        if self.arrangement() != Layout::Scroll || !self.games().is_grid() {
            return;
        }
        let room = scroll.upper() - scroll.page_size();
        if self.imp().can_fold.get() && scroll.value() > (room / 2.0).min(24.0) {
            self.set_folded(true, true);
        } else if scroll.value() <= 0.0 {
            self.set_folded(false, true);
        }
    }

    pub fn is_folded(&self) -> bool {
        self.imp().is_folded.get()
    }

    fn set_folded(&self, folded: bool, animate: bool) {
        let imp = self.imp();
        if imp.is_folded.replace(folded) == folded {
            return;
        }
        self.hero().set_small(folded);
        imp.fold_from.set(imp.hero_height.get());
        self.queue_fit();
        if let Some(old) = imp.folding.take() {
            old.pause();
        }
        if !animate {
            imp.fold.set(1.0);
            self.queue_allocate();
            return;
        }
        let target = adw::CallbackAnimationTarget::new(glib::clone!(
            #[weak(rename_to = stage)]
            self,
            move |value| {
                stage.imp().fold.set(value);
                stage.queue_allocate();
                stage.queue_draw();
            }
        ));
        let animation = adw::TimedAnimation::new(self, 0.0, 1.0, FOLD, target);
        animation.set_easing(adw::Easing::EaseOutCubic);
        animation.play();
        imp.folding.replace(Some(animation));
    }

    // Sizes

    /// The parts change their size after this frame: not while it is being arranged.
    fn queue_fit(&self) {
        if self.imp().is_fitting.replace(true) {
            return;
        }
        glib::idle_add_local_full(
            glib::Priority::HIGH_IDLE,
            glib::clone!(
                #[weak(rename_to = stage)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    stage.imp().is_fitting.set(false);
                    stage.apply_fit();
                    glib::ControlFlow::Break
                }
            ),
        );
    }

    fn wanted_fit(&self) -> Fit {
        let (width, height) = (self.width(), self.height());
        let is_folded = self.is_folded();
        let mut title = match (width, height) {
            (1300.., 780..) => 4,
            (1000.., 640..) => 3,
            (700.., 500..) => 2,
            (480.., 420..) => 1,
            _ => 0,
        };
        if self.arrangement() != Layout::Stage {
            title = usize::saturating_sub(title, 1);
        }
        if is_folded {
            title = 0;
        }
        Fit {
            title,
            line: height >= 440 && !(is_folded && width < 700),
            few_buttons: is_folded && width < 600,
            zoom: if height < 520 {
                0.6
            } else if height < 680 {
                0.8
            } else {
                1.0
            },
        }
    }

    fn apply_fit(&self) {
        if self.arrangement() != Layout::Scroll {
            self.set_folded(false, false);
        }
        let fit = self.wanted_fit();
        if self.imp().fit.replace(fit) == fit {
            return;
        }
        let hero = self.hero();
        for (size, class) in SIZES.iter().enumerate() {
            if size == fit.title {
                hero.title.add_css_class(class);
            } else {
                hero.title.remove_css_class(class);
            }
        }
        hero.set_line_visible(fit.line);
        hero.set_few_buttons(fit.few_buttons);
        self.games().set_zoom(fit.zoom);
        self.games().follow_current();
    }

    fn arrange(&self, width: i32, height: i32) {
        let imp = self.imp();
        // From a narrow window, which had another arrangement
        let is_misfolded = self.is_folded() && self.arrangement() != Layout::Scroll;
        if self.wanted_fit() != imp.fit.get() || is_misfolded {
            self.queue_fit();
        }
        let place = |widget: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
            if !widget.should_layout() {
                return;
            }
            let least_width = widget.measure(gtk::Orientation::Horizontal, -1).0;
            let width = width.max(least_width);
            let least_height = widget.measure(gtk::Orientation::Vertical, width).0;
            let at = graphene::Point::new(x as f32, y as f32);
            let transform = gsk::Transform::new().translate(&at);
            widget.allocate(width, height.max(least_height), -1, Some(transform));
        };
        let tall =
            |widget: &gtk::Widget, width: i32| widget.measure(gtk::Orientation::Vertical, width).1;
        let top = imp.top.get().expect("set by new()");
        let hero = self.hero().widget.upcast_ref::<gtk::Widget>();
        let games = self.games().view.upcast_ref::<gtk::Widget>();
        let bar = tall(top, width);
        let margin = match width {
            900.. => 48,
            600.. => 32,
            _ => 18,
        };
        let empty = imp.empty.get().expect("set by new()");
        place(empty.upcast_ref(), 0, bar, width, height - bar);

        match self.arrangement() {
            Layout::Stage => {
                place(top, 0, 0, width, bar);
                let row = tall(games, -1);
                place(games, 0, height - row, width, row);
                let room = (width - 2 * margin).clamp(1, 940);
                let size = tall(hero, room);
                imp.hero_height.set(size);
                let y = (height - row - 22 - size).max(bar);
                place(hero, margin, y, room, size);
            }
            Layout::Split => {
                let side = (f64::from(width) * SIDE) as i32;
                place(top, side, 0, width - side, bar);
                let room = width - side;
                self.games().fit(room - 40);
                place(games, side, bar, room, height - bar);
                let room = side - margin - 20;
                let size = tall(hero, room);
                imp.hero_height.set(size);
                place(hero, margin, (height - 34 - size).max(8), room, size);
            }
            Layout::Scroll => {
                place(top, 0, 0, width, bar);
                let is_folded = self.is_folded();
                let room = width - 2 * margin;
                let room = if is_folded { room } else { room.min(940) };
                let size = tall(hero, room);
                let (above, wanted) = if is_folded {
                    ((FOLDED - 14 - size).max(0) / 2, FOLDED)
                } else {
                    let above = (height / 11).clamp(8, 84);
                    (above, above + size + 26)
                };
                let from = f64::from(imp.fold_from.get());
                let now = from + (f64::from(wanted) - from) * imp.fold.get();
                let now = now.round() as i32;
                imp.hero_height.set(now);
                place(hero, margin, bar + above, room, size);

                // The covers start where the name does
                let side = (margin - GRID_EDGE).max(0);
                let room = width - 2 * side;
                self.games().fit(room - 40);
                let y = bar + now;
                // It has the same height in both cases, and only moves: the grid would scroll by
                // itself if it changed
                let most = height - bar - FOLDED;
                let can_fold = self.games().grid_height(room) > most;
                imp.can_fold.set(can_fold);
                place(
                    games,
                    side,
                    y,
                    room,
                    if can_fold { most } else { height - y },
                );
            }
        }
    }

    // The image

    fn draw(&self, snapshot: &gtk::Snapshot) {
        let imp = self.imp();
        let fade = imp.fade.get();
        if fade < 1.0 {
            self.draw_art(snapshot, imp.old_art.borrow().as_ref());
            snapshot.push_opacity(fade);
        }
        self.draw_art(snapshot, imp.art.borrow().as_ref());
        if fade < 1.0 {
            snapshot.pop();
        }
    }

    fn draw_art(&self, snapshot: &gtk::Snapshot, art: Option<&Art>) {
        let (width, height) = (self.width() as f32, self.height() as f32);
        let whole = graphene::Rect::new(0.0, 0.0, width, height);
        let tint = art.map_or(PLAIN, |art| art.tint);
        snapshot.append_color(&tint, &whole);
        let Some(art) = art.filter(|_| !self.is_empty()) else {
            return;
        };
        let (own_width, own_height) = (art.texture.width() as f32, art.texture.height() as f32);
        let is_wide = own_width > own_height * 1.2;
        let arrangement = self.arrangement();
        let area = match (arrangement, is_wide) {
            (Layout::Split, _) => graphene::Rect::new(0.0, 0.0, width * 0.47, height),
            (Layout::Stage, true) => graphene::Rect::new(0.0, 0.0, width, height * 0.86),
            (Layout::Stage, false) => graphene::Rect::new(width * 0.38, 0.0, width * 0.62, height),
            (Layout::Scroll, true) => graphene::Rect::new(0.0, 0.0, width, height * 0.62),
            (Layout::Scroll, false) => {
                graphene::Rect::new(width * 0.4, 0.0, width * 0.6, height * 0.74)
            }
        };
        // It fills its place. Faces are usually in the upper part of a cover
        let scale = (area.width() / own_width).max(area.height() / own_height);
        let (drawn_width, drawn_height) = (own_width * scale, own_height * scale);
        let from_top = match (arrangement, is_wide) {
            (_, true) => 0.4,
            (Layout::Split, false) => 0.0,
            _ => 0.2,
        };
        let image = graphene::Rect::new(
            area.x() + (area.width() - drawn_width) / 2.0,
            (area.height() - drawn_height) * from_top,
            drawn_width,
            drawn_height,
        );
        snapshot.push_clip(&area);
        snapshot.append_scaled_texture(&art.texture, gsk::ScalingFilter::Trilinear, &image);
        snapshot.pop();

        let fade = |from: (f32, f32), to: (f32, f32), stops: &[(f32, f32)]| {
            let stops: Vec<_> = stops
                .iter()
                .map(|(at, alpha)| gsk::ColorStop::new(*at, tint.with_alpha(*alpha)))
                .collect();
            snapshot.append_linear_gradient(
                // One pixel more, or the edge of the image could be seen
                &area.inset_r(-1.0, -1.0),
                &graphene::Point::new(from.0, from.1),
                &graphene::Point::new(to.0, to.1),
                &stops,
            );
        };
        let (left, right) = (area.x(), area.x() + area.width());
        let bottom = area.height();
        match (arrangement, is_wide) {
            (Layout::Split, _) => {
                fade((right, 0.0), (left, 0.0), &[(0.0, 1.0), (0.42, 0.0)]);
                fade(
                    (0.0, bottom),
                    (0.0, 0.0),
                    &[(0.0, 1.0), (0.32, 0.985), (0.7, 0.0)],
                );
            }
            (_, true) => {
                fade(
                    (left, 0.0),
                    (right, 0.0),
                    &[(0.0, 0.86), (0.3, 0.6), (0.72, 0.0)],
                );
                fade(
                    (0.0, bottom),
                    (0.0, 0.0),
                    &[(0.0, 1.0), (0.2, 0.8), (0.62, 0.0)],
                );
            }
            (_, false) => {
                fade((left, 0.0), (right, 0.0), &[(0.0, 1.0), (0.55, 0.0)]);
                fade(
                    (0.0, bottom),
                    (0.0, 0.0),
                    &[(0.0, 1.0), (0.24, 0.9), (0.64, 0.0)],
                );
            }
        }
        // For the bar on top
        if arrangement != Layout::Split {
            fade((0.0, 0.0), (0.0, 130.0), &[(0.0, 0.8), (1.0, 0.0)]);
        }
        if self.is_folded() {
            let color = tint.with_alpha(0.7 * self.imp().fold.get() as f32);
            snapshot.append_color(&color, &whole);
        }
    }
}
