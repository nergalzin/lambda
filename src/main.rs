use adw::prelude::*;
use gtk::glib;
use lambda::{
    APP_ID, gamepad, import::Places, library::Library, online::Services, settings::Settings,
    ui::window::MainWindow,
};

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let library = Library::new(glib::user_data_dir().join("lambda"));
        library.adopt_first_run(&Library::previous_locations());
        let settings = Settings::load(glib::user_config_dir().join("lambda/settings.json"));
        let window = MainWindow::new(app, library, settings, Places::current(), Services::real());
        window.listen(gamepad::listen());
        window.present();
    });
    app.run()
}
