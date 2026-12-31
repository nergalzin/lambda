//! Choosing the cover of a game, or the image behind it: from SteamGridDB, or a file.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::art;
use crate::artwork::{self, NewCover};
use crate::import::Image;
use crate::online::Failure;
use crate::online::steamgriddb::{self, Kind, Picture, Results};
use crate::ui::item::GameItem;
use crate::ui::online::request;
use crate::ui::window::MainWindow;

/// How many small images are downloaded at the same time.
const WORKERS: usize = 6;
/// Typing a name must not ask for each letter.
const SEARCH_DELAY: u32 = 600;

pub struct ImageDialog {
    pub dialog: adw::Dialog,
    pub search: gtk::SearchEntry,
    pub backgrounds: gtk::ToggleButton,
    pub covers: gtk::ToggleButton,
    pub pictures: gtk::FlowBox,
    pub more: gtk::Button,
    pub automatic: gtk::Button,
    pub status: adw::StatusPage,
    preferences: gtk::Button,
    pub scrolled: gtk::ScrolledWindow,
    title: adw::WindowTitle,
    pages: gtk::Stack,
    toasts: adw::ToastOverlay,
    window: Weak<MainWindow>,
    item: GameItem,
    /// What is shown, in the order of `pictures`
    found: RefCell<Vec<Picture>>,
    /// The name and the kind that were asked last
    asked: RefCell<Option<(String, Kind)>>,
    /// What the service calls the game, and the next page
    next: RefCell<Option<(String, u64)>>,
    /// Grows with every search, to drop answers that arrive late
    generation: Cell<u64>,
    /// While the image that was chosen arrives
    choosing: Cell<bool>,
}

enum Chosen {
    Background(tempfile::TempPath),
    Cover(NewCover),
}

fn size(kind: Kind) -> (i32, i32) {
    match kind {
        Kind::Background => (320, 103),
        Kind::Cover => (150, 225),
    }
}

fn failed(error: std::io::Error) -> Failure {
    Failure::Later(error.to_string())
}

impl ImageDialog {
    fn new(window: &Rc<MainWindow>, item: &GameItem, kind: Kind) -> Rc<Self> {
        let name = item.game().name.clone();
        let search = gtk::SearchEntry::builder()
            .text(&name)
            .placeholder_text("Name of the game")
            .search_delay(SEARCH_DELAY)
            .hexpand(true)
            .build();
        let backgrounds = gtk::ToggleButton::builder()
            .label("Backgrounds")
            .active(kind == Kind::Background)
            .build();
        let covers = gtk::ToggleButton::builder()
            .label("Covers")
            .group(&backgrounds)
            .active(kind == Kind::Cover)
            .build();
        let kinds = gtk::Box::builder().css_classes(["linked"]).build();
        kinds.append(&covers);
        kinds.append(&backgrounds);
        let bar = gtk::Box::builder()
            .spacing(8)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(8)
            .build();
        bar.append(&search);
        bar.append(&kinds);

        let pictures = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .column_spacing(6)
            .row_spacing(6)
            .max_children_per_line(8)
            .valign(gtk::Align::Start)
            .halign(gtk::Align::Center)
            .build();
        let more = gtk::Button::builder()
            .label("Show More")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .build();
        let list = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_start(12)
            .margin_end(12)
            .margin_top(6)
            .margin_bottom(12)
            .build();
        list.append(&pictures);
        list.append(&more);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build();
        let preferences = gtk::Button::builder()
            .label("Open Preferences")
            .halign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        let status = adw::StatusPage::builder().child(&preferences).build();
        let spinner = adw::Spinner::builder()
            .width_request(48)
            .height_request(48)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let pages = gtk::Stack::builder().vexpand(true).build();
        pages.add_named(&spinner, Some("loading"));
        pages.add_named(&scrolled, Some("pictures"));
        pages.add_named(&status, Some("status"));

        let automatic = gtk::Button::builder()
            .label("Use Automatic")
            .tooltip_text("Stop using the image you chose")
            .build();
        let file = gtk::Button::with_label("Choose a File…");
        let bottom = gtk::ActionBar::new();
        bottom.pack_start(&automatic);
        bottom.pack_end(&file);

        let title = adw::WindowTitle::new("", &name);
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.add_top_bar(&bar);
        view.add_bottom_bar(&bottom);
        view.set_content(Some(&pages));
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&view));
        let dialog = adw::Dialog::builder()
            .content_width(740)
            .content_height(640)
            .child(&toasts)
            // The search would take the arrows
            .focus_widget(match kind {
                Kind::Background => &backgrounds,
                Kind::Cover => &covers,
            })
            .build();

        let this = Rc::new(Self {
            dialog,
            search,
            backgrounds,
            covers,
            pictures,
            more,
            automatic,
            status,
            preferences,
            scrolled,
            title,
            pages,
            toasts,
            window: Rc::downgrade(window),
            item: item.clone(),
            found: RefCell::default(),
            asked: RefCell::default(),
            next: RefCell::default(),
            generation: Cell::default(),
            choosing: Cell::default(),
        });
        this.connect(&file);
        this.show_kind();
        this
    }

    fn connect(self: &Rc<Self>, file: &gtk::Button) {
        self.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.look()
        ));
        self.search.connect_activate(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.look()
        ));
        // The other one changes with it
        self.covers.connect_toggled(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.show_kind();
                this.look();
            }
        ));
        self.more.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.look_for_more()
        ));
        self.pictures.connect_child_activated(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_, child| this.choose(child)
        ));
        self.preferences.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.dialog.close();
                if let Some(window) = this.window.upgrade() {
                    let preferences = window.preferences();
                    preferences.show(&preferences.online.page);
                    preferences.grab_focus();
                }
            }
        ));
        self.automatic.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                let Some(window) = this.window.upgrade() else {
                    return;
                };
                match this.kind() {
                    Kind::Background => {
                        if !window.set_background(&this.item, None) {
                            return;
                        }
                    }
                    Kind::Cover => {
                        let item = this.item.clone();
                        glib::spawn_future_local(async move { window.find_cover(&item).await });
                    }
                }
                this.dialog.close();
            }
        ));
        file.connect_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.pick_file()
        ));
        // The dialog owns its state until it closes
        let owner = RefCell::new(Some(self.clone()));
        self.dialog.connect_closed(move |_| {
            owner.take();
        });
    }

    fn kind(&self) -> Kind {
        if self.covers.is_active() {
            Kind::Cover
        } else {
            Kind::Background
        }
    }

    /// What is changed here: the title and the button to undo it follow.
    fn show_kind(&self) {
        let game = self.item.game();
        let (title, is_chosen) = match self.kind() {
            Kind::Background => ("Background", game.own_background),
            Kind::Cover => ("Cover", game.own_cover || game.no_cover),
        };
        self.title.set_title(title);
        self.dialog.set_title(title);
        self.automatic.set_sensitive(is_chosen);
    }

    fn explain(&self, icon: &str, title: &str, text: &str, preferences: bool) {
        self.status.set_icon_name(Some(icon));
        self.status.set_title(title);
        self.status.set_description(Some(text));
        self.preferences.set_visible(preferences);
        self.pages.set_visible_child_name("status");
    }

    fn explain_failure(&self, failure: &Failure) {
        match failure {
            Failure::NotFound => self.explain(
                "system-search-symbolic",
                "No Images Found",
                "Try another name, or the other kind of image",
                false,
            ),
            Failure::Denied => self.explain(
                "dialog-password-symbolic",
                "SteamGridDB Did Not Accept the Key",
                "Check the API key in Preferences, under Online",
                true,
            ),
            Failure::Later(error) => {
                eprintln!("SteamGridDB does not answer: {error}");
                self.explain(
                    "network-error-symbolic",
                    "SteamGridDB Does Not Answer",
                    "Check your connection and search again",
                    false,
                );
                // The same search is another try
                self.asked.take();
            }
        }
    }

    /// Search what the user asks for, if it is not what is shown.
    fn look(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let online = window.settings.borrow().online.clone();
        if !online.uses_sgdb() {
            self.search.set_sensitive(false);
            return self.explain(
                "network-offline-symbolic",
                "SteamGridDB Is Off",
                "To search for images, add your key and turn on Download Covers and Backgrounds \
                 in Preferences, under Online. A file of yours works without it.",
                true,
            );
        }
        let (name, kind) = (self.search.text().trim().to_owned(), self.kind());
        let wanted = Some((name.clone(), kind));
        if name.is_empty() || *self.asked.borrow() == wanted {
            return;
        }
        self.asked.replace(wanted);
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        self.next.take();
        self.found.borrow_mut().clear();
        if self.pictures.focus_child().is_some() {
            // GTK would give it to what is left, and scroll the next list to it
            let button = if self.covers.is_active() {
                &self.covers
            } else {
                &self.backgrounds
            };
            button.grab_focus();
        }
        self.pictures.remove_all();
        // Another list starts at its top
        self.scrolled.vadjustment().set_value(0.0);
        self.pages.set_visible_child_name("loading");

        let mut request = request(&online, &self.item.game());
        if name != request.name {
            // The user looks for another game
            request.steam_id = None;
            request.name = name;
        }
        let services = window.services.clone();
        let work = move || steamgriddb::pictures(&services, &request, kind);
        self.wait_for(generation, 0, work);
    }

    fn look_for_more(self: &Rc<Self>) {
        let (Some(window), Some((game, page))) = (self.window.upgrade(), self.next.take()) else {
            return;
        };
        self.more.set_sensitive(false);
        let key = window.settings.borrow().online.sgdb_key.clone();
        let (services, kind) = (window.services.clone(), self.kind());
        let work = move || steamgriddb::more_pictures(&services, &key, &game, kind, page);
        self.wait_for(self.generation.get(), page, work);
    }

    fn wait_for(
        self: &Rc<Self>,
        generation: u64,
        page: u64,
        work: impl FnOnce() -> Result<Results, Failure> + Send + 'static,
    ) {
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let results = gio::spawn_blocking(work)
                .await
                .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
            let Some(this) = this.upgrade() else {
                return;
            };
            if this.generation.get() != generation {
                return;
            }
            this.more.set_sensitive(true);
            match results {
                Ok(results) if results.pictures.is_empty() && page == 0 => {
                    this.explain_failure(&Failure::NotFound);
                }
                Ok(results) => this.show(results, page),
                Err(failure) if page == 0 => this.explain_failure(&failure),
                Err(failure) => {
                    eprintln!("No more images: {failure:?}");
                    this.more.set_visible(false);
                    this.toast("Couldn't get more images");
                }
            }
        });
    }

    fn show(self: &Rc<Self>, results: Results, page: u64) {
        let kind = self.kind();
        let (width, height) = size(kind);
        self.more.set_visible(results.has_more);
        if results.has_more {
            self.next.replace(Some((results.game, page + 1)));
        }
        let mut waiting = VecDeque::new();
        for picture in results.pictures {
            let image = gtk::Picture::builder()
                .content_fit(gtk::ContentFit::Cover)
                .width_request(width)
                .height_request(height)
                .overflow(gtk::Overflow::Hidden)
                .css_classes(["card"])
                .build();
            let spinner = adw::Spinner::builder()
                .width_request(32)
                .height_request(32)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();
            let overlay = gtk::Overlay::builder().child(&image).build();
            overlay.add_overlay(&spinner);
            let child = gtk::FlowBoxChild::builder().child(&overlay).build();
            if picture.width > 0 && picture.height > 0 {
                let text = format!("{} × {}", picture.width, picture.height);
                child.set_tooltip_text(Some(&text));
            }
            self.pictures.append(&child);
            waiting.push_back((picture.thumb.clone(), image, spinner));
            self.found.borrow_mut().push(picture);
        }
        self.pages.set_visible_child_name("pictures");
        // The button that had the focus may be gone: go on with the first of the new ones
        let first = self.found.borrow().len() as i32 - waiting.len() as i32;
        if page > 0
            && let Some(child) = self.pictures.child_at_index(first)
        {
            child.grab_focus();
        }
        self.fill(waiting, (width, height));
    }

    /// Get the small images, a few at a time, while they are the ones shown.
    fn fill(
        self: &Rc<Self>,
        waiting: VecDeque<(String, gtk::Picture, adw::Spinner)>,
        (width, height): (i32, i32),
    ) {
        let waiting = Rc::new(RefCell::new(waiting));
        let generation = self.generation.get();
        let scale = self.dialog.scale_factor();
        let size = (width * scale, height * scale);
        for _ in 0..WORKERS {
            let (this, waiting) = (Rc::downgrade(self), waiting.clone());
            glib::spawn_future_local(async move {
                loop {
                    let is_shown = this
                        .upgrade()
                        .is_some_and(|this| this.generation.get() == generation);
                    let next = waiting.borrow_mut().pop_front();
                    let Some((url, image, spinner)) = next.filter(|_| is_shown) else {
                        break;
                    };
                    let texture = gio::spawn_blocking(move || thumbnail(&url, size)).await;
                    match texture.ok().flatten() {
                        Some(texture) => image.set_paintable(Some(&texture)),
                        None => image.set_paintable(gdk::Paintable::NONE),
                    }
                    spinner.set_visible(false);
                }
            });
        }
    }

    fn toast(&self, text: &str) {
        self.toasts.add_toast(adw::Toast::new(text));
    }

    fn choose(self: &Rc<Self>, child: &gtk::FlowBoxChild) {
        let picture = self.found.borrow().get(child.index() as usize).cloned();
        let Some(picture) = picture else {
            return;
        };
        self.install(
            move |file| steamgriddb::download(&picture.url, file),
            "Couldn't download this image",
        );
    }

    fn pick_file(self: &Rc<Self>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Images"));
        filter.add_pixbuf_formats();
        let chooser = gtk::FileDialog::builder()
            .title(self.title.title())
            .filters(&gio::ListStore::from_iter([filter]))
            .build();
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
                        this.use_file(path);
                    }
                }
            ),
        );
    }

    /// Use an image of the user. It is copied.
    pub fn use_file(self: &Rc<Self>, path: PathBuf) {
        self.install(
            move |file| {
                let mut image = std::fs::File::open(path).map_err(failed)?;
                std::io::copy(&mut image, file).map_err(failed)?;
                Ok(())
            },
            "This image can't be used",
        );
    }

    /// Get an image with `write`, check it, and make it the cover or the background.
    fn install(
        self: &Rc<Self>,
        write: impl FnOnce(&mut tempfile::NamedTempFile) -> Result<(), Failure> + Send + 'static,
        problem: &'static str,
    ) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.choosing.replace(true) {
            return;
        }
        // Not insensitive: that would lose the focus
        self.pages.set_opacity(0.5);
        let kind = self.kind();
        let (library, folder) = (
            window.library.root().to_owned(),
            window.library.covers_dir(),
        );
        let scale = self.dialog.scale_factor();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let chosen = gio::spawn_blocking(move || match kind {
                Kind::Background => {
                    let mut file = art::temporary(&library).map_err(failed)?;
                    write(&mut file)?;
                    art::load(file.path())
                        .map(|_| Chosen::Background(file.into_temp_path()))
                        .ok_or(Failure::Later("it is not an image".into()))
                }
                Kind::Cover => {
                    let mut file = tempfile::NamedTempFile::new().map_err(failed)?;
                    write(&mut file)?;
                    artwork::prepare(&Image::Cover(file.path().into()), &folder, scale)
                        .map(Chosen::Cover)
                        .map_err(Failure::Later)
                }
            })
            .await
            .unwrap_or_else(|_| Err(Failure::Later("unexpected error".into())));
            // Closing the dialog meanwhile is changing one's mind
            let Some(this) = this.upgrade() else {
                return;
            };
            this.choosing.set(false);
            this.pages.set_opacity(1.0);
            let is_saved = match chosen {
                Ok(Chosen::Background(file)) => window.set_background(&this.item, Some(file)),
                Ok(Chosen::Cover(cover)) => window.set_cover(&this.item, cover, true),
                Err(failure) => {
                    eprintln!("{problem}: {failure:?}");
                    this.toast(problem);
                    false
                }
            };
            if is_saved {
                this.dialog.close();
            }
        });
    }
}

fn thumbnail(url: &str, size: (i32, i32)) -> Option<gdk::Texture> {
    let mut file = tempfile::NamedTempFile::new().ok()?;
    steamgriddb::download(url, &mut file).ok()?;
    art::thumbnail(file.path(), size)
}

impl MainWindow {
    pub fn choose_image(self: &Rc<Self>, item: &GameItem, kind: Kind) -> Rc<ImageDialog> {
        let dialog = ImageDialog::new(self, item, kind);
        dialog.dialog.present(Some(&self.window));
        dialog.look();
        dialog
    }

    /// `is_chosen` is whether the user picked it, which keeps the downloads from replacing it.
    pub(super) fn set_cover(
        self: &Rc<Self>,
        item: &GameItem,
        cover: NewCover,
        is_chosen: bool,
    ) -> bool {
        let mut game = item.game().clone();
        (game.no_cover, game.own_cover) = (false, is_chosen);
        if let Err(error) = self.covers.install(&game.game_id, Some(cover)) {
            self.toast(&format!(
                "Couldn't save the cover of {}: {error}",
                game.name
            ));
            return false;
        }
        if !self.update(item, game) {
            return false;
        }
        // Without another image, the cover is also behind the game
        self.image_changed(item);
        true
    }

    /// Use an image behind a game, or go back to the one that is found by itself.
    fn set_background(self: &Rc<Self>, item: &GameItem, file: Option<tempfile::TempPath>) -> bool {
        let mut game = item.game().clone();
        let library = self.library.root();
        game.own_background = file.is_some();
        let result = match file {
            Some(file) => art::install(library, &game.game_id, file),
            None => art::remove(library, &game.game_id),
        };
        if let Err(error) = result {
            self.toast(&format!(
                "Couldn't change the background of {}: {error}",
                game.name
            ));
            return false;
        }
        let is_automatic = !game.own_background;
        if !self.update(item, game) {
            return false;
        }
        self.image_changed(item);
        if is_automatic {
            let (this, item) = (self.clone(), item.clone());
            glib::spawn_future_local(async move { this.find_background(&item).await });
        }
        true
    }
}
