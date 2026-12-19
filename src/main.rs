mod anim;
mod api;
mod autostart;
mod astro;
mod chart;
mod climate;
mod days;
mod detail;
mod details;
mod gauges;
mod glide;
mod hero;
mod i18n;
mod icons;
mod integration;
mod kwin_frames;
mod location;
mod places;
mod plasma_look;
mod prefs;
mod settings;
mod sky;
mod sky_view;
mod tray;
mod units;
mod view;
mod window;

use adw::prelude::*;
use i18n::gettext;
use gtk::{gdk, glib};
use std::cell::Cell;
use std::ops::ControlFlow;

thread_local! {
    /// Started with `--background`, as the login entry does: no window until asked.
    static START_HIDDEN: Cell<bool> = const { Cell::new(false) };
}

pub const APP_ID: &str = "com.github.KiwiWeather";
pub const APP_NAME: &str = "Kiwi Weather";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> glib::ExitCode {
    i18n::init_i18n();
    glib::set_application_name(APP_NAME);
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        let display = gdk::Display::default().expect("display");
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        // Installed builds find the icon in hicolor; `cargo run` finds it in the source tree.
        gtk::IconTheme::for_display(&display).add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons"));
        gtk::Window::set_default_icon_name(APP_ID);
    });
    app.add_main_option(
        "background",
        glib::Char(0),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        &gettext("Start without showing the window"),
        None,
    );
    app.connect_handle_local_options(|_, options| {
        START_HIDDEN.set(options.contains("background"));
        ControlFlow::Continue(())
    });
    app.connect_activate(|app| match app.active_window() {
        Some(w) => w.present(),
        None => {
            let ui = window::Ui::new(app);
            if !START_HIDDEN.take() {
                ui.window.present();
            }
        }
    });
    app.run()
}
