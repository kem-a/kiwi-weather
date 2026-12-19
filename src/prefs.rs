//! Preferences and About dialogs.

use crate::i18n::{gettext, i18n_f};
use crate::settings::Settings;
use crate::{APP_ID, APP_NAME, VERSION};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

const WEBSITE: &str = "https://github.com/kem-a/kiwi-weather";
/// The Kiwi GNOME Shell extension, which draws the top bar button and the date menu section.
const KIWI_URL: &str = "https://extensions.gnome.org/extension/8276/kiwi-is-not-apple/";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desktop {
    Gnome,
    Kde,
    Other,
}

pub fn desktop() -> Desktop {
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    if d.contains("GNOME") {
        Desktop::Gnome
    } else if d.contains("KDE") {
        Desktop::Kde
    } else {
        Desktop::Other
    }
}

/// The preferences dialog. Every change calls `changed` with the new settings.
pub fn dialog(current: &Settings, changed: impl Fn(Settings) + 'static) -> adw::PreferencesDialog {
    let state = Rc::new(RefCell::new(current.clone()));
    let changed = Rc::new(changed);
    let update = {
        let (state, changed) = (state.clone(), changed.clone());
        move |f: &dyn Fn(&mut Settings)| {
            f(&mut state.borrow_mut());
            changed(state.borrow().clone());
        }
    };
    let update = Rc::new(update);

    let page = adw::PreferencesPage::new();

    let units = adw::PreferencesGroup::builder().title(gettext("Units")).build();
    let toggle = adw::ToggleGroup::builder().valign(gtk::Align::Center).build();
    toggle.add_css_class("round");
    toggle.add(adw::Toggle::builder().name("metric").label("°C").tooltip(gettext("Metric")).build());
    toggle.add(adw::Toggle::builder().name("imperial").label("°F").tooltip(gettext("Imperial")).build());
    toggle.set_active_name(Some(if current.imperial { "imperial" } else { "metric" }));
    toggle.connect_active_name_notify(glib::clone!(#[strong] update, move |t| {
        let imperial = t.active_name().as_deref() == Some("imperial");
        update(&|s| s.imperial = imperial);
    }));
    let row = adw::ActionRow::builder()
        .title(gettext("Temperature"))
        .subtitle(gettext("°F also switches to mph, inches, miles and inHg"))
        .build();
    row.add_suffix(&toggle);
    units.add(&row);
    page.add(&units);

    let look = adw::PreferencesGroup::builder().title(gettext("Appearance")).build();
    let anim = adw::SwitchRow::builder()
        .title(gettext("Weather Animations"))
        .subtitle(gettext("Moving rain, snow, clouds and stars behind the forecast"))
        .active(current.animations)
        .sensitive(!current.adwaita)
        .build();
    anim.connect_active_notify(glib::clone!(#[strong] update, move |r| {
        let on = r.is_active();
        update(&|s| s.animations = on);
    }));
    let style = adw::ToggleGroup::builder().valign(gtk::Align::Center).can_shrink(false).build();
    style.add_css_class("round");
    style.add(adw::Toggle::builder().name("sky").label(gettext("Sky")).build());
    let (native, hint) = match desktop() {
        Desktop::Kde => (
            "Plasma",
            gettext("Plasma uses your color scheme, Breeze controls and KWin title bars. Title bars change after a restart."),
        ),
        _ => ("Adwaita", gettext("Adwaita follows the system’s light or dark style")),
    };
    style.add(adw::Toggle::builder().name("adwaita").label(native).build());
    style.set_active_name(Some(if current.adwaita { "adwaita" } else { "sky" }));
    style.connect_active_name_notify(glib::clone!(#[strong] update, #[weak] anim, move |t| {
        let adwaita = t.active_name().as_deref() == Some("adwaita");
        anim.set_sensitive(!adwaita);
        update(&|s| s.adwaita = adwaita);
    }));
    let row = adw::ActionRow::builder()
        .title(gettext("Style"))
        .subtitle(hint)
        .build();
    row.add_suffix(&style);
    look.add(&row);
    look.add(&anim);
    page.add(&look);

    let location = adw::PreferencesGroup::builder().title(gettext("Location")).build();
    let loc = adw::SwitchRow::builder()
        .title(gettext("Use My Location"))
        .subtitle(gettext(
            "Shows the weather where you are, from the system location service. Only coordinates rounded to about 1 km go to Open-Meteo.",
        ))
        .active(current.location)
        .build();
    loc.set_widget_name("location");
    loc.connect_active_notify(glib::clone!(#[strong] update, move |r| {
        let on = r.is_active();
        update(&|s| s.location = on);
    }));
    location.add(&loc);
    page.add(&location);

    let desk = desktop();
    let kiwi = desk == Desktop::Gnome && crate::integration::kiwi_active();
    let shell = adw::PreferencesGroup::builder().title(gettext("Desktop")).build();
    let top_hint = if kiwi {
        gettext(
            "A weather button with the temperature, drawn by the Kiwi extension. Click it to open Kiwi Weather, which keeps running when its window is closed.",
        )
    } else if crate::tray::host_available() {
        gettext("A tray icon with the weather and temperature. Click it to open Kiwi Weather, which keeps running when its window is closed.")
    } else if desk == Desktop::Gnome {
        gettext("Needs the Kiwi extension or a tray extension, such as AppIndicator Support.")
    } else {
        gettext("Needs a system tray, which isn't running.")
    };
    let top = adw::SwitchRow::builder().title(gettext("Show in Top Bar")).subtitle(top_hint).active(current.top_bar).build();
    top.set_widget_name("top_bar");
    top.connect_active_notify(glib::clone!(#[strong] update, move |r| {
        let on = r.is_active();
        update(&|s| s.top_bar = on);
    }));
    shell.add(&top);

    let background = adw::SwitchRow::builder()
        .title(gettext("Run in Background"))
        .subtitle(gettext("Keep running when the window is closed, so the top bar and date menu stay up to date"))
        .active(current.background)
        .build();
    background.connect_active_notify(glib::clone!(#[strong] update, move |r| {
        let on = r.is_active();
        update(&|s| s.background = on);
    }));
    shell.add(&background);

    let login = adw::SwitchRow::builder()
        .title(gettext("Start on Login"))
        .subtitle(gettext("Start without a window when you log in"))
        .active(current.autostart)
        .build();
    login.set_widget_name("autostart");
    login.connect_active_notify(glib::clone!(#[strong] update, move |r| {
        let on = r.is_active();
        update(&|s| s.autostart = on);
    }));
    shell.add(&login);
    page.add(&shell);

    // GNOME's date menu has no app API; the Kiwi extension shows these hours there.
    if desk == Desktop::Gnome {
        let menu = adw::PreferencesGroup::builder()
            .title(gettext("Date Menu"))
            .description(gettext("GNOME only. The Kiwi GNOME Shell extension shows the next five hours in the date and calendar menu."))
            .build();
        let show = adw::SwitchRow::builder()
            .title(gettext("Show in Date Menu"))
            .subtitle(if kiwi { String::new() } else { gettext("Needs the Kiwi extension, which isn’t running") })
            .active(current.date_menu)
            .build();
        if !kiwi {
            let get = gtk::LinkButton::with_label(KIWI_URL, &gettext("Get Kiwi"));
            get.set_valign(gtk::Align::Center);
            show.add_suffix(&get);
        }
        let what = adw::ComboRow::builder()
            .title(gettext("Date Menu Shows"))
            .sensitive(current.date_menu)
            .model(&gtk::StringList::new(&[&gettext("Temperature"), &gettext("Precipitation"), &gettext("Wind")]))
            .selected(match current.calendar_metric.as_str() {
                "precipitation" => 1,
                "wind" => 2,
                _ => 0,
            })
            .build();
        what.connect_selected_notify(glib::clone!(#[strong] update, move |c| {
            let metric = ["temperature", "precipitation", "wind"][c.selected().min(2) as usize];
            update(&|s| s.calendar_metric = metric.into());
        }));
        show.connect_active_notify(glib::clone!(#[strong] update, #[weak] what, move |r| {
            let on = r.is_active();
            what.set_sensitive(on);
            update(&|s| s.date_menu = on);
        }));
        menu.add(&show);
        menu.add(&what);
        page.add(&menu);
    }

    let dialog = adw::PreferencesDialog::builder().title(gettext("Preferences")).search_enabled(false).build();
    dialog.add(&page);
    dialog
}

pub fn about() -> adw::AboutDialog {
    let about = adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon(APP_ID)
        .version(VERSION)
        .developer_name("Arnis Kemlers")
        .developers(vec!["Arnis Kemlers"])
        .website(WEBSITE)
        .issue_url(format!("{WEBSITE}/issues"))
        .license_type(gtk::License::Gpl30)
        .copyright("© 2026 Arnis Kemlers")
        .build();
    about.add_credit_section(Some(&gettext("Weather Data")), &["Open-Meteo https://open-meteo.com/"]);
    about.add_legal_section(
        &gettext("Weather data"),
        Some("Open-Meteo.com"),
        gtk::License::Custom,
        Some(&gettext("Weather data by Open-Meteo.com, licensed under CC BY 4.0.")),
    );
    about.add_legal_section(&gettext("Meteocons icons"), Some("© 2020-present Bas Milius"), gtk::License::MitX11, None);
    about
}

/// Ways to support the app: a Buy Me a Coffee QR code and GitHub links, as in AppManager.
pub fn support() -> adw::Dialog {
    let link = |button: gtk::Button, tooltip: &str, uri: String| {
        button.set_tooltip_text(Some(tooltip));
        button.connect_clicked(move |b| {
            let parent = b.root().and_downcast::<gtk::Window>();
            gtk::UriLauncher::new(&uri).launch(parent.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
        });
        button
    };
    let pill = |icon: &str, label: &str, tooltip: &str, uri: String| {
        let content = adw::ButtonContent::builder().icon_name(icon).label(label).build();
        let button = link(gtk::Button::builder().child(&content).build(), tooltip, uri);
        button.add_css_class("pill");
        button
    };

    let qr = link(
        gtk::Button::builder()
            .child(&gtk::Image::builder().icon_name("kiwi-weather-qrcode-symbolic").pixel_size(160).build())
            .halign(gtk::Align::Center)
            .build(),
        &gettext("Buy Me a Coffee"),
        "https://buymeacoffee.com/arnisk".into(),
    );
    qr.add_css_class("flat");
    let sponsor = pill(
        "kiwi-weather-github-symbolic",
        &gettext("Sponsor Me ♡"),
        &gettext("Become a Sponsor on GitHub"),
        "https://github.com/sponsors/kem-a".into(),
    );
    sponsor.add_css_class("suggested-action");
    let buttons = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .homogeneous(true)
        .halign(gtk::Align::Center)
        .build();
    buttons.append(&sponsor);
    // xgettext:c-format
    let star = i18n_f("Star %s", &[APP_NAME]);
    // xgettext:c-format
    let star_tip = i18n_f("Star %s on GitHub", &[APP_NAME]);
    buttons.append(&pill("starred-symbolic", &star, &star_tip, WEBSITE.into()));
    buttons.append(&pill(
        "system-users-symbolic",
        &gettext("Contributors"),
        &gettext("View Contributors on GitHub"),
        format!("{WEBSITE}/graphs/contributors"),
    ));

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(16)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    content.append(&qr);
    content.append(&buttons);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    adw::Dialog::builder()
        // xgettext:c-format
        .title(i18n_f("Support %s", &[APP_NAME]))
        .content_width(360)
        .content_height(480)
        .child(&toolbar)
        .build()
}
