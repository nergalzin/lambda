//! Looking for a new version of Lambda, and installing it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::online::Failure;
use crate::online::releases::{self, Release};
use crate::ui::window::MainWindow;
use crate::update::{self, Install, VERSION};

const LONGEST_NOTES: usize = 1200;

/// What is open while a version is installed.
pub struct Updating {
    pub dialog: adw::AlertDialog,
    pub bar: gtk::ProgressBar,
}

impl MainWindow {
    /// Ask for the last version. An automatic check only speaks when there is a new one.
    pub fn check_updates(self: &Rc<Self>, automatic: bool) {
        if self.checking_updates.replace(true) {
            return;
        }
        if !automatic {
            self.toast("Looking for a new version…");
        }
        let services = self.services.clone();
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let answer = gio::spawn_blocking(move || releases::latest(&services)).await;
            let Some(this) = this.upgrade() else {
                return;
            };
            this.checking_updates.set(false);
            let text = match answer {
                Ok(Ok(release)) if releases::is_newer(&release.version, VERSION) => {
                    this.offer(release, automatic);
                    return;
                }
                Ok(Ok(_)) => format!("Lambda {VERSION} is the newest version"),
                Ok(Err(Failure::NotFound)) => "No version was published yet".into(),
                error => {
                    eprintln!("The versions can't be read: {error:?}");
                    "Couldn't look for a new version. Try again later".into()
                }
            };
            if !automatic {
                this.toast(&text);
            }
        });
    }

    fn offer(self: &Rc<Self>, release: Release, automatic: bool) {
        if !automatic {
            self.show_release(release);
            return;
        }
        // Not a dialog: the user came to play
        let toast = adw::Toast::builder()
            .title(format!("Lambda {} is available", release.version))
            .use_markup(false)
            .button_label("See")
            .timeout(10)
            .build();
        toast.connect_button_clicked(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| {
                this.show_release(release.clone());
            }
        ));
        self.show_toast(toast);
    }

    pub fn show_release(self: &Rc<Self>, release: Release) -> adw::AlertDialog {
        let can_apply = self.install.borrow().can_apply(&release);
        let mut notes: String = release.notes.trim().chars().take(LONGEST_NOTES).collect();
        if !can_apply {
            notes.push_str(
                "\n\nThis copy of Lambda can't update itself. The page of the version has the files.",
            );
        } else if matches!(*self.install.borrow(), Install::Source { .. }) {
            notes.push_str(
                "\n\nThe new code will be downloaded and built in this computer, which takes a few minutes.",
            );
        }
        let dialog = adw::AlertDialog::new(
            Some(&format!("Lambda {} Is Available", release.version)),
            Some(format!("You have {VERSION}.\n\n{}", notes.trim()).trim()),
        );
        dialog.add_responses(&[
            ("later", "Later"),
            ("go", if can_apply { "Update" } else { "Open the Page" }),
        ]);
        dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("go"));
        dialog.set_close_response("later");
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response != "go" {
                        return;
                    }
                    if can_apply {
                        this.install_release(release.clone());
                    } else {
                        gtk::UriLauncher::new(&release.page).launch(
                            Some(&this.window),
                            gio::Cancellable::NONE,
                            |_| {},
                        );
                    }
                }
            ),
        );
        dialog.present(Some(&self.window));
        dialog
    }

    pub fn install_release(self: &Rc<Self>, release: Release) -> Rc<Updating> {
        let install = self.install.borrow().clone();
        let is_download = !matches!(install, Install::Source { .. });
        let bar = gtk::ProgressBar::new();
        let dialog = adw::AlertDialog::new(
            Some(&format!("Installing Lambda {}", release.version)),
            Some(if is_download {
                "Your library and settings stay as they are."
            } else {
                "Building takes a few minutes. Your library and settings stay as they are."
            }),
        );
        dialog.set_extra_child(Some(&bar));
        dialog.set_can_close(false);
        if is_download {
            dialog.add_response("cancel", "Cancel");
        }
        dialog.present(Some(&self.window));
        let updating = Rc::new(Updating { dialog, bar });

        let canceled = Arc::new(AtomicBool::new(false));
        updating.dialog.connect_response(
            Some("cancel"),
            glib::clone!(
                #[strong]
                canceled,
                move |_, _| canceled.store(true, Ordering::Relaxed)
            ),
        );
        let (sender, receiver) = async_channel::bounded(1);
        glib::spawn_future_local(glib::clone!(
            #[weak]
            updating,
            async move {
                while let Ok(part) = receiver.recv().await {
                    updating.bar.set_fraction(part);
                }
            }
        ));
        // Building does not say how much is left, and neither does what comes after a download
        let pulse = RefCell::new(Some(glib::timeout_add_local(
            Duration::from_millis(120),
            glib::clone!(
                #[weak(rename_to = bar)]
                updating.bar,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if !is_download || bar.fraction() >= 1.0 {
                        bar.pulse();
                    }
                    glib::ControlFlow::Continue
                }
            ),
        )));

        let services = self.services.clone();
        let work = {
            let (install, canceled, release) = (install.clone(), canceled.clone(), release.clone());
            gio::spawn_blocking(move || {
                install.apply(&services, &release, |part| {
                    let _ = sender.try_send(part);
                    !canceled.load(Ordering::Relaxed)
                })
            })
        };
        let this = Rc::downgrade(self);
        let result = updating.clone();
        glib::spawn_future_local(async move {
            let done = work
                .await
                .unwrap_or_else(|_| Err("unexpected error".into()));
            if let Some(pulse) = pulse.take() {
                pulse.remove();
            }
            updating.dialog.force_close();
            let Some(this) = this.upgrade() else {
                return;
            };
            match done {
                Ok(()) => this.offer_restart(&release.version),
                Err(_) if canceled.load(Ordering::Relaxed) => this.toast("Update canceled"),
                Err(error) => {
                    let alert = adw::AlertDialog::new(
                        Some("Lambda Was Not Updated"),
                        Some(&format!("{error}\n\nThe version you have still works.")),
                    );
                    alert.add_response("close", "Close");
                    alert.present(Some(&this.window));
                }
            }
        });
        result
    }

    fn offer_restart(self: &Rc<Self>, version: &str) {
        let dialog = adw::AlertDialog::new(
            Some("Lambda Was Updated"),
            Some(&format!("Version {version} opens the next time.")),
        );
        dialog.add_responses(&[("later", "Later"), ("restart", "Restart Now")]);
        dialog.set_response_appearance("restart", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("restart"));
        dialog.set_close_response("later");
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_, response| {
                    if response != "restart" {
                        return;
                    }
                    if let Some(program) = this.install.borrow().program() {
                        update::start_after(program);
                    }
                    let window = this.window.clone();
                    glib::idle_add_local_once(move || window.close());
                }
            ),
        );
        dialog.present(Some(&self.window));
    }
}
