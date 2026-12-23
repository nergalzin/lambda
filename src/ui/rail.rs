//! "Continue Playing": the games played last.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{glib, pango};

use crate::covers::Covers;
use crate::ui::item::GameItem;

const COVER: (i32, i32) = (84, 126);
pub const LENGTH: usize = 10;

pub struct Rail {
    pub widget: gtk::Box,
    row: gtk::Box,
    covers: Rc<Covers>,
    entries: RefCell<Vec<Entry>>,
}

#[derive(Clone)]
struct Entry {
    item: GameItem,
    button: gtk::Button,
    handler: Rc<RefCell<Option<glib::SignalHandlerId>>>,
}

impl Rail {
    pub fn new(covers: &Rc<Covers>) -> Self {
        let heading = |text| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .margin_start(21)
                .margin_top(12)
                .css_classes(["heading"])
                .build()
        };
        let row = gtk::Box::builder()
            .margin_start(15)
            .margin_end(15)
            .margin_top(4)
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&row)
            .build();
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        widget.append(&heading("Continue Playing"));
        widget.append(&scroller);
        widget.append(&heading("Library"));
        Self {
            widget,
            row,
            covers: covers.clone(),
            entries: RefCell::default(),
        }
    }

    /// Show these games. The buttons of the ones that were there are kept, and with them the
    /// focus: playing a game moves it to the front.
    pub fn show(&self, games: &[GameItem]) {
        let mut old = self.entries.take();
        let mut entries = Vec::with_capacity(games.len());
        let mut previous: Option<gtk::Button> = None;
        for item in games {
            let known = old.iter().position(|entry| entry.item == *item);
            let entry = match known {
                Some(position) => old.swap_remove(position),
                None => {
                    let entry = self.entry(item);
                    self.row.append(&entry.button);
                    entry
                }
            };
            self.row
                .reorder_child_after(&entry.button, previous.as_ref());
            previous = Some(entry.button.clone());
            entries.push(entry);
        }
        for entry in old {
            if let Some(handler) = entry.handler.take() {
                entry.item.disconnect(handler);
            }
            self.row.remove(&entry.button);
        }
        self.entries.replace(entries);
    }

    /// The game of the button that is, or has, this widget.
    pub fn game_at(&self, widget: &gtk::Widget) -> Option<GameItem> {
        let entries = self.entries.borrow();
        let entry = entries
            .iter()
            .find(|entry| widget == &entry.button || widget.is_ancestor(&entry.button))?;
        Some(entry.item.clone())
    }

    pub fn buttons(&self) -> Vec<gtk::Button> {
        self.entries
            .borrow()
            .iter()
            .map(|entry| entry.button.clone())
            .collect()
    }

    fn entry(&self, item: &GameItem) -> Entry {
        let cover = gtk::Picture::builder()
            .width_request(COVER.0)
            .height_request(COVER.1)
            .content_fit(gtk::ContentFit::Cover)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["rail-cover"])
            .build();
        let frame = adw::Clamp::builder()
            .maximum_size(COVER.0)
            .child(&cover)
            .build();
        let title = gtk::Label::builder()
            .ellipsize(pango::EllipsizeMode::End)
            .max_width_chars(1)
            .hexpand(true)
            .css_classes(["caption"])
            .build();
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        content.append(&frame);
        content.append(&title);
        let button = gtk::Button::builder()
            .child(&content)
            .action_name("win.launch")
            // The title expands inside of the button, not the button in the row
            .hexpand(false)
            .action_target(&item.id().to_variant())
            .css_classes(["flat", "rail-item"])
            .build();
        let hover = gtk::EventControllerMotion::new();
        hover.connect_enter(|hover, _, _| {
            if let Some(button) = hover.widget().and_downcast::<gtk::Button>()
                && let Some(id) = button.action_target_value()
            {
                let _ = button.activate_action("win.point-at", Some(&id));
            }
        });
        button.add_controller(hover);

        let covers = self.covers.clone();
        let sync = glib::clone!(
            #[weak]
            cover,
            #[weak]
            title,
            #[weak]
            button,
            move |item: &GameItem| {
                title.set_label(&item.game().name);
                button.set_tooltip_text(Some(&item.game().name));
                let (id, covers) = (item.id(), covers.clone());
                glib::spawn_future_local(async move {
                    let texture = match covers.cached(&id) {
                        Some(texture) => texture,
                        None => covers.load(&id).await,
                    };
                    cover.set_paintable(texture.as_ref().or(covers.placeholder()));
                });
            }
        );
        sync(item);
        let handler = item.connect_changed(sync);
        Entry {
            item: item.clone(),
            button,
            handler: Rc::new(RefCell::new(Some(handler))),
        }
    }
}
