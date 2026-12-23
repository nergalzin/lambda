//! The dialog that adds a game or edits one.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::artwork::{COVER, NewCover};
use crate::covers::Covers;
use crate::game::Game;
use crate::import::Image;

pub enum CoverChange {
    Keep,
    Remove,
    Replace(NewCover),
}

pub struct Edit {
    pub name: String,
    pub developer: Option<String>,
    pub executable: String,
    pub cover: CoverChange,
}

pub struct Editor {
    pub dialog: adw::Dialog,
    pub name: adw::EntryRow,
    pub developer: adw::EntryRow,
    pub executable: adw::EntryRow,
    pub apply: gtk::Button,
    pub remove_cover: gtk::Button,
    cover: gtk::Picture,
    spinner: adw::Spinner,
    covers: Rc<Covers>,
    change: RefCell<CoverChange>,
    preparing: Cell<bool>,
}

const COMMAND_HELP: &str = "To launch the program \"program\", use:

<tt>\"/path/to/program\"</tt>

To open the file \"file.txt\" with its default app, use:

<tt>xdg-open \"/path/to/file.txt\"</tt>

A path with spaces needs the double quotes.";

impl Editor {
    /// `on_apply` returns whether the changes were saved: the dialog stays open if not.
    pub fn new(
        covers: &Rc<Covers>,
        game: Option<&Game>,
        on_apply: impl Fn(Edit) -> bool + 'static,
    ) -> Rc<Self> {
        let cover = gtk::Picture::builder()
            .width_request(COVER.0)
            .height_request(COVER.1)
            .content_fit(gtk::ContentFit::Cover)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["card"])
            .build();
        cover.set_paintable(covers.placeholder());
        let round = |icon: &str, tooltip: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tooltip)
                .css_classes(["circular", "osd"])
                .build()
        };
        let choose_cover = round("document-edit-symbolic", "New Cover");
        let remove_cover = round("user-trash-symbolic", "Delete Cover");
        remove_cover.set_visible(false);
        let buttons = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::End)
            .valign(gtk::Align::End)
            .margin_end(6)
            .margin_bottom(6)
            .build();
        buttons.append(&remove_cover);
        buttons.append(&choose_cover);
        let spinner = adw::Spinner::builder().visible(false).build();
        let overlay = gtk::Overlay::builder()
            .halign(gtk::Align::Center)
            .child(&cover)
            .build();
        overlay.add_overlay(&spinner);
        overlay.add_overlay(&buttons);

        let name = adw::EntryRow::builder().title("Title").build();
        let developer = adw::EntryRow::builder()
            .title("Developer (optional)")
            .build();
        let executable = adw::EntryRow::builder().title("Executable").build();
        let choose_file = gtk::Button::builder()
            .icon_name("document-open-symbolic")
            .tooltip_text("Select File")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        executable.add_suffix(&choose_file);
        let help = gtk::Label::builder()
            .label(COMMAND_HELP)
            .use_markup(true)
            .wrap(true)
            .max_width_chars(50)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        executable.add_suffix(
            &gtk::MenuButton::builder()
                .icon_name("help-about-symbolic")
                .tooltip_text("More Info")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .popover(&gtk::Popover::builder().child(&help).build())
                .build(),
        );

        let page = adw::PreferencesPage::new();
        let group = |rows: &[&gtk::Widget]| {
            let group = adw::PreferencesGroup::new();
            rows.iter().for_each(|row| group.add(*row));
            page.add(&group);
        };
        let clamp = adw::Clamp::builder()
            .maximum_size(COVER.0)
            .child(&overlay)
            .build();
        group(&[clamp.upcast_ref()]);
        group(&[name.upcast_ref(), developer.upcast_ref()]);
        group(&[executable.upcast_ref()]);

        let cancel = gtk::Button::with_label("Cancel");
        let apply = gtk::Button::builder()
            .label(if game.is_some() { "Apply" } else { "Add" })
            .css_classes(["suggested-action"])
            .build();
        let header = adw::HeaderBar::builder()
            .show_start_title_buttons(false)
            .show_end_title_buttons(false)
            .build();
        header.pack_start(&cancel);
        header.pack_end(&apply);
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title(if game.is_some() {
                "Edit Game"
            } else {
                "Add Game"
            })
            .content_width(480)
            .child(&view)
            .focus_widget(&name)
            .build();

        let this = Rc::new(Self {
            dialog,
            name,
            developer,
            executable,
            apply,
            remove_cover,
            cover,
            spinner,
            covers: covers.clone(),
            change: RefCell::new(CoverChange::Keep),
            preparing: Cell::new(false),
        });
        if let Some(game) = game {
            this.fill(game);
        }
        this.connect(&cancel, &choose_cover, &choose_file, on_apply);
        this.validate();
        this
    }

    fn fill(self: &Rc<Self>, game: &Game) {
        self.name.set_text(&game.name);
        self.developer
            .set_text(game.developer.as_deref().unwrap_or_default());
        self.executable.set_text(&game.executable);

        let (this, id) = (Rc::downgrade(self), game.game_id.clone());
        let covers = self.covers.clone();
        glib::spawn_future_local(async move {
            let texture = covers.load(&id).await;
            if let Some(this) = this.upgrade()
                && let Some(texture) = texture
                && matches!(*this.change.borrow(), CoverChange::Keep)
            {
                this.cover.set_paintable(Some(&texture));
                this.remove_cover.set_visible(true);
            }
        });
    }

    fn connect(
        self: &Rc<Self>,
        cancel: &gtk::Button,
        choose_cover: &gtk::Button,
        choose_file: &gtk::Button,
        on_apply: impl Fn(Edit) -> bool + 'static,
    ) {
        for row in [&self.name, &self.developer, &self.executable] {
            row.connect_changed(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.validate()
            ));
            // Enter applies, once there is something to apply
            row.connect_entry_activated(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| this.apply.emit_clicked()
            ));
        }
        self.apply.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| {
                if button.is_sensitive() && on_apply(this.edit()) {
                    this.dialog.close();
                }
            }
        ));
        self.remove_cover.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |button| {
                button.set_visible(false);
                this.cover.set_paintable(this.covers.placeholder());
                this.change.replace(CoverChange::Remove);
            }
        ));
        choose_cover.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let filter = gtk::FileFilter::new();
                filter.set_name(Some("Images"));
                filter.add_pixbuf_formats();
                let filters = gio::ListStore::from_iter([filter]);
                let chooser = gtk::FileDialog::builder()
                    .title("New Cover")
                    .filters(&filters)
                    .build();
                this.pick(chooser, |this, path| this.set_cover(path));
            }
        ));
        choose_file.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let chooser = gtk::FileDialog::builder().title("Select File").build();
                this.pick(chooser, |this, path| {
                    if let Ok(path) = shlex::try_quote(&path.to_string_lossy()) {
                        this.executable.set_text(&path);
                    }
                });
            }
        ));

        // The one strong reference: the dialog owns its state until it closes
        let this = RefCell::new(Some(self.clone()));
        self.dialog.connect_closed(move |_| {
            this.take();
        });
        let dialog = self.dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
    }

    fn pick(self: &Rc<Self>, chooser: gtk::FileDialog, use_path: fn(&Rc<Self>, PathBuf)) {
        let window = self.dialog.root().and_downcast::<gtk::Window>();
        chooser.open(
            window.as_ref(),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |file| {
                    // An error is the user closing the chooser
                    if let Some(path) = file.ok().and_then(|file| file.path()) {
                        use_path(&this, path);
                    }
                }
            ),
        );
    }

    /// Use an image as the cover. It is saved when the changes are applied.
    pub fn set_cover(self: &Rc<Self>, image: PathBuf) {
        self.preparing.set(true);
        self.spinner.set_visible(true);
        self.validate();
        let (this, covers) = (Rc::downgrade(self), self.covers.clone());
        let scale = self.dialog.scale_factor();
        glib::spawn_future_local(async move {
            let result = covers.prepare(Image::Cover(image), scale).await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.preparing.set(false);
            this.spinner.set_visible(false);
            this.validate();
            match result {
                Ok(cover) => {
                    this.cover.set_paintable(Some(&cover.texture));
                    this.remove_cover.set_visible(true);
                    this.change.replace(CoverChange::Replace(cover));
                }
                Err(error) => {
                    eprintln!("Unusable image: {error}");
                    let alert = adw::AlertDialog::new(
                        Some("Couldn't Use This Image"),
                        Some("The file is damaged or is not an image. The cover was not changed."),
                    );
                    alert.add_response("close", "Close");
                    alert.present(Some(&this.dialog));
                }
            }
        });
    }

    fn validate(&self) {
        let filled = |row: &adw::EntryRow| !row.text().trim().is_empty();
        self.apply
            .set_sensitive(filled(&self.name) && filled(&self.executable) && !self.preparing.get());
    }

    fn edit(&self) -> Edit {
        let text = |row: &adw::EntryRow| row.text().trim().to_owned();
        Edit {
            name: text(&self.name),
            developer: Some(text(&self.developer)).filter(|developer| !developer.is_empty()),
            executable: text(&self.executable),
            cover: self.change.replace(CoverChange::Keep),
        }
    }
}
