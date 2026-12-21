//! App shell: saved cities and search in a sidebar, weather pane on the right.

use crate::api::{self, Forecast, Place};
use crate::sky::{self, deg, Sky};
use crate::sky_view::SkyView;
use crate::view::{label, pill, vbox, WeatherView};
use crate::climate::Climate;
use crate::glide::Glide;
use crate::i18n::{gettext, i18n_f};
use crate::settings::{self, Settings};
use crate::places::Row;
use crate::{anim, autostart, climate, integration, kwin_frames, location, places, plasma_look, prefs, tray, APP_NAME};
use adw::prelude::*;
use gtk::{gdk, gio, glib, glib::clone, gsk};
use std::cell::{Cell, RefCell};
use std::{collections::HashMap, path::PathBuf, rc::Rc, time::Duration};

struct CityCard {
    card: gtk::Grid,
    cond: gtk::Label,
    temp: gtk::Label,
    hl: gtk::Label,
}

pub struct Ui {
    pub window: adw::ApplicationWindow,
    split: adw::OverlaySplitView,
    side: adw::ToolbarView,
    search: gtk::SearchEntry,
    pane: gtk::Overlay,
    sky: SkyView,
    stack: gtk::Stack,
    view: WeatherView,
    error: adw::StatusPage,
    list: gtk::ListBox,
    places: RefCell<Vec<Place>>,
    cards: RefCell<HashMap<String, CityCard>>,
    forecasts: RefCell<HashMap<String, Rc<Forecast>>>,
    errors: RefCell<HashMap<String, String>>,
    /// Per city: the date the ten-year figures are for, and the figures once loaded.
    averages: RefCell<HashMap<String, (String, Option<Rc<Climate>>)>>,
    pending: Cell<usize>,
    settings: RefCell<Settings>,
    toasts: adw::ToastOverlay,
    prefs_dialog: RefCell<glib::WeakRef<adw::PreferencesDialog>>,
    /// "My Location": the place, its pinned sidebar row and the portal session.
    my_location: RefCell<Option<Place>>,
    location_row: RefCell<Option<gtk::ListBoxRow>>,
    location: RefCell<Option<Rc<location::Session>>>,
    /// The tray icon (any StatusNotifierItem host); while it runs, closing the window only hides it.
    tray: RefCell<Option<tray::Handle>>,
    /// The feed the Kiwi extension draws GNOME's top bar button and date menu section from.
    integration: Option<integration::Integration>,
}

impl Ui {
    pub fn new(app: &adw::Application) -> Rc<Ui> {
        migrate_old_folders();
        let settings = settings::load(&config_dir());
        if settings.adwaita && prefs::desktop() == prefs::Desktop::Kde {
            kwin_frames::enable();
        }
        // Sidebar: search on top, then saved cities or search results.
        let side_header = adw::HeaderBar::builder().show_title(false).build();
        side_header.add_css_class("buttons-only");
        let search = gtk::SearchEntry::builder()
            .placeholder_text(gettext("Search for a city"))
            .margin_start(8)
            .margin_end(8)
            .margin_bottom(6)
            .build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).build();
        list.add_css_class("city-list");
        let results = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        results.add_css_class("navigation-sidebar");
        let side_stack = gtk::Stack::builder().vexpand(true).build();
        for (name, child) in [("cities", &list), ("results", &results)] {
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(child)
                .build();
            side_stack.add_named(&scroll, Some(name));
        }
        let side_body = vbox(0);
        side_body.append(&search);
        side_body.append(&side_stack);
        let side = adw::ToolbarView::new();
        side.add_css_class("sidebar-sky");
        side.add_css_class("sky-partly-day");
        side.add_top_bar(&side_header);
        side.set_content(Some(&side_body));

        // Weather pane
        let view = WeatherView::new();
        let retry = pill(&gettext("Try Again"), false);
        let error = adw::StatusPage::builder()
            .icon_name("network-offline-symbolic")
            .title(gettext("Couldn't Load the Weather"))
            .child(&retry)
            .build();
        let welcome_add = pill(&gettext("Add a City"), true);
        let welcome = adw::StatusPage::builder()
            .icon_name("weather-few-clouds-symbolic")
            .title(gettext("No Cities"))
            .description(gettext("Search for a city to see its weather."))
            .child(&welcome_add)
            .build();
        let spinner = adw::Spinner::builder().width_request(48).height_request(48).build();

        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .build();
        stack.add_named(&welcome, Some("welcome"));
        stack.add_named(&spinner, Some("loading"));
        stack.add_named(&view.root, Some("weather"));
        stack.add_named(&error, Some("error"));

        let bin = adw::BreakpointBin::builder()
            .width_request(360)
            .height_request(300)
            .child(&stack)
            .build();
        bin.add_breakpoint(view.wide_breakpoint());

        let toggle = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(gettext("Toggle Sidebar"))
            .build();
        let pane_header = adw::HeaderBar::builder().show_title(false).build();
        pane_header.pack_start(&toggle);
        let menu = gio::Menu::new();
        let support_section = gio::Menu::new();
        // xgettext:c-format
        support_section.append(Some(&i18n_f("_Support %s", &[APP_NAME])), Some("app.support"));
        menu.append_section(None, &support_section);
        let main_section = gio::Menu::new();
        main_section.append(Some(&gettext("_Preferences")), Some("app.preferences"));
        // xgettext:c-format
        main_section.append(Some(&i18n_f("_About %s", &[APP_NAME])), Some("app.about"));
        menu.append_section(None, &main_section);
        let quit_section = gio::Menu::new();
        quit_section.append(Some(&gettext("_Quit")), Some("app.quit"));
        menu.append_section(None, &quit_section);
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text(gettext("Main Menu"))
            .menu_model(&menu)
            .primary(true)
            .build();
        pane_header.pack_end(&menu_button);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&pane_header);
        toolbar.set_content(Some(&bin));
        // The sky layer sits under the whole pane, header included.
        let sky = SkyView::new();
        let pane = gtk::Overlay::builder().child(&sky).build();
        pane.add_overlay(&toolbar);
        pane.set_measure_overlay(&toolbar, true);
        pane.add_css_class("weather-pane");
        pane.add_css_class("sky-partly-day");

        let split = adw::OverlaySplitView::builder()
            .sidebar(&side)
            .content(&pane)
            .min_sidebar_width(270.0)
            .max_sidebar_width(320.0)
            .build();
        split.bind_property("show-sidebar", &toggle, "active").bidirectional().sync_create().build();

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&split));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(APP_NAME)
            .default_width(1280)
            // Tall enough for the whole wide dashboard (about 930 px) below the header bar.
            .default_height(980)
            .width_request(360)
            .height_request(400)
            .content(&toasts)
            .build();
        window.add_css_class("weather");
        // Hide the sidebar before the pane drops below the wide grid: 900sp pane + 1/4 sidebar = 1200sp.
        let collapse = adw::Breakpoint::new(adw::BreakpointCondition::parse("max-width: 1200sp").unwrap());
        collapse.connect_apply(clone!(#[weak] split, move |_| collapse_sidebar(&split, true)));
        collapse.connect_unapply(clone!(#[weak] split, move |_| collapse_sidebar(&split, false)));
        window.add_breakpoint(collapse);
        // Dev hook: WF_SIZE=WxH sets the starting window size.
        if let Ok(size) = std::env::var("WF_SIZE") {
            if let Some((w, h)) = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))) {
                window.set_default_size(w, h);
            }
        }

        let ui = Rc::new(Ui {
            window,
            split,
            side,
            search,
            pane,
            sky,
            stack,
            view,
            error,
            list,
            places: RefCell::new(places::load(&config_dir())),
            settings: RefCell::new(settings),
            toasts,
            prefs_dialog: RefCell::default(),
            my_location: RefCell::default(),
            location_row: RefCell::default(),
            location: RefCell::default(),
            tray: RefCell::default(),
            integration: integration::export(app),
            cards: RefCell::default(),
            forecasts: RefCell::default(),
            errors: RefCell::default(),
            averages: RefCell::default(),
            pending: Cell::new(0),
        });
        crate::units::set_imperial(ui.settings.borrow().imperial);
        ui.apply_style();
        adw::StyleManager::default().connect_dark_notify(clone!(#[weak] ui, move |_| ui.restyle()));
        // The window owns the app state; every other handler holds it weakly.
        ui.window.connect_close_request(clone!(#[strong] ui, move |w| {
            // The top bar keeps showing the weather only while the app runs.
            if ui.settings.borrow().top_bar || ui.settings.borrow().background {
                w.set_visible(false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }));

        welcome_add.connect_clicked(clone!(#[weak] ui, move |_| {
            ui.split.set_show_sidebar(true);
            ui.search.grab_focus();
        }));
        retry.connect_clicked(clone!(#[weak] ui, move |_| {
            if let Some(p) = ui.selected() {
                ui.errors.borrow_mut().remove(&places::key(&p));
                ui.stack.set_visible_child_name("loading");
                ui.fetch(p);
            }
        }));
        ui.connect_search(&results, &side_stack);
        ui.connect_reorder();
        ui.add_actions(app);
        ui.list.connect_row_selected(clone!(#[weak] ui, move |_, _| ui.on_selected()));
        ui.list.connect_row_activated(clone!(#[weak] ui, move |_, _| ui.close_sidebar_if_collapsed()));
        glib::timeout_add_seconds_local(
            15 * 60,
            clone!(#[weak] ui, #[upgrade_or] glib::ControlFlow::Break, move || {
                ui.load_all();
                glib::ControlFlow::Continue
            }),
        );

        let saved = ui.places.borrow().clone();
        for p in &saved {
            let row = ui.make_card(p, true);
            ui.list.append(&row);
        }
        if saved.is_empty() {
            ui.on_selected();
        } else {
            ui.list.select_row(ui.list.row_at_index(0).as_ref());
        }
        ui.load_all();
        if ui.settings.borrow().location {
            ui.start_location();
        }
        if prefs::desktop() == prefs::Desktop::Gnome {
            let me = Rc::downgrade(&ui);
            integration::watch_kiwi(move || {
                let me = me.clone();
                let sync = move || {
                    if let Some(ui) = me.upgrade() {
                        ui.sync_tray(false);
                    }
                };
                // Locking the session turns off Kiwi and the tray host together, so let that
                // settle before falling back to the tray.
                if integration::kiwi_active() {
                    sync();
                } else {
                    glib::timeout_add_seconds_local_once(3, sync);
                }
            });
            // Give the Kiwi extension a moment to answer Ready, so the tray doesn't flash.
            let me = Rc::downgrade(&ui);
            glib::timeout_add_local_once(Duration::from_millis(500), move || {
                if let Some(ui) = me.upgrade() {
                    ui.sync_tray(false);
                }
            });
        } else {
            ui.sync_tray(false);
        }
        // Rewritten each start, so the entry follows an AppImage that moved.
        if ui.settings.borrow().autostart {
            if let Err(e) = autostart::set(&glib::user_config_dir(), true) {
                eprintln!("could not update the login entry: {e}");
            }
        }
        ui
    }

    fn has_location(&self) -> bool {
        self.location_row.borrow().is_some()
    }

    fn selected(&self) -> Option<Place> {
        let i = self.list.selected_row()?.index() as usize;
        match places::row_kind(i, self.has_location()) {
            Row::MyLocation => self.my_location.borrow().clone(),
            Row::City(c) => self.places.borrow().get(c).cloned(),
        }
    }

    /// Follow the system location, or with WF_FAKE_LOCATION=lat,lon (dev hook) a fixed one.
    fn start_location(self: &Rc<Self>) {
        if self.location.borrow().is_some() {
            return;
        }
        let me = Rc::downgrade(self);
        let on = move |res: Result<(f64, f64), String>| {
            if let Some(ui) = me.upgrade() {
                ui.on_location(res);
            }
        };
        if let Ok(fake) = std::env::var("WF_FAKE_LOCATION") {
            let coords = fake.split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
            glib::timeout_add_local_once(Duration::from_millis(300), move || match coords {
                Some((lat, lon)) => on(Ok(location::round(lat, lon))),
                None => on(Err("WF_FAKE_LOCATION should be lat,lon.".into())),
            });
            return;
        }
        let session = location::start(on);
        if !session.is_done() {
            *self.location.borrow_mut() = Some(session);
        }
    }

    fn on_location(self: &Rc<Self>, res: Result<(f64, f64), String>) {
        match res {
            Ok((lat, lon)) => {
                let place = Place { name: gettext("My Location"), latitude: lat, longitude: lon, country: None, admin1: None, here: true };
                if self.my_location.borrow().as_ref() == Some(&place) {
                    return;
                }
                let first = self.my_location.borrow().is_none();
                let was_selected = self.location_row.borrow().as_ref().is_some_and(|r| r.is_selected());
                self.remove_location_row();
                *self.my_location.borrow_mut() = Some(place.clone());
                let row = self.make_card(&place, false);
                self.list.prepend(&row);
                *self.location_row.borrow_mut() = Some(row.clone());
                self.fetch(place);
                if first || was_selected {
                    self.list.select_row(Some(&row));
                }
            }
            Err(msg) => {
                self.refuse("location", &msg, |s| s.location = false);
                let me = Rc::downgrade(self);
                glib::idle_add_local_once(move || {
                    if let Some(ui) = me.upgrade() {
                        ui.stop_location();
                    }
                });
            }
        }
    }

    /// A feature couldn't start: turn its setting back off and say why, in Preferences if open.
    fn refuse(&self, switch: &str, msg: &str, off: fn(&mut Settings)) {
        off(&mut self.settings.borrow_mut());
        self.save_settings();
        let toast = adw::Toast::new(msg);
        match self.prefs_dialog.borrow().upgrade() {
            Some(d) => {
                if let Some(row) = find_named(d.upcast_ref(), switch).and_downcast::<adw::SwitchRow>() {
                    row.set_active(false);
                }
                d.add_toast(toast);
            }
            None => self.toasts.add_toast(toast),
        }
    }

    /// Start or stop the tray to match the settings. On GNOME the Kiwi extension draws a proper
    /// top bar button from the feed, so the tray is only the fallback without it.
    /// `asked` is the user turning it on, who should hear at once if nothing can show it.
    fn sync_tray(&self, asked: bool) {
        let kiwi = prefs::desktop() == prefs::Desktop::Gnome && integration::kiwi_active();
        let wanted = self.settings.borrow().top_bar && !kiwi;
        let running = self.tray.borrow().is_some();
        if wanted && !running {
            match tray::start(!asked) {
                Ok(h) => {
                    *self.tray.borrow_mut() = Some(h);
                    if let Some(p) = self.selected() {
                        if let Some(f) = self.forecasts.borrow().get(&places::key(&p)) {
                            self.update_tray(&p, f);
                        }
                    }
                }
                // Nobody asked, so keep the setting.
                Err(e) if !asked => eprintln!("tray: {e}"),
                Err(e) => {
                    eprintln!("tray: {e}");
                    let msg = if prefs::desktop() == prefs::Desktop::Gnome {
                        gettext("Nothing can show it. GNOME needs the Kiwi extension or a tray extension, such as AppIndicator Support.")
                    } else {
                        gettext("No system tray is available.")
                    };
                    self.refuse("top_bar", &msg, |s| s.top_bar = false);
                }
            }
        } else if !wanted && running {
            if let Some(h) = self.tray.borrow_mut().take() {
                h.shutdown();
            }
        }
    }

    fn update_tray(&self, p: &Place, f: &Forecast) {
        if let Some(h) = self.tray.borrow().as_ref() {
            tray::set(h, &p.name, f);
        }
    }

    fn stop_location(self: &Rc<Self>) {
        self.location.borrow_mut().take();
        let was_selected = self.location_row.borrow().as_ref().is_some_and(|r| r.is_selected());
        self.remove_location_row();
        self.my_location.borrow_mut().take();
        if was_selected {
            match self.list.row_at_index(0) {
                Some(r) => self.list.select_row(Some(&r)),
                None => self.on_selected(),
            }
        }
    }

    fn remove_location_row(&self) {
        if let Some(row) = self.location_row.borrow_mut().take() {
            if let Some(p) = self.my_location.borrow().as_ref() {
                let key = places::key(p);
                self.cards.borrow_mut().remove(&key);
                self.forecasts.borrow_mut().remove(&key);
                self.errors.borrow_mut().remove(&key);
            }
            self.list.remove(&row);
        }
    }

    fn add_actions(self: &Rc<Self>, app: &adw::Application) {
        let action = |name: &str, accels: &[&str], f: Box<dyn Fn(&Rc<Ui>)>| {
            let a = gio::SimpleAction::new(name, None);
            let me = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(ui) = me.upgrade() {
                    f(&ui);
                }
            });
            app.add_action(&a);
            app.set_accels_for_action(&format!("app.{name}"), accels);
        };
        action("preferences", &["<Ctrl>comma"], Box::new(|ui| ui.show_preferences()));
        action("support", &[], Box::new(|ui| kwin_frames::present(&ui.window, |parent| prefs::support().present(parent))));
        action("about", &[], Box::new(|ui| kwin_frames::present(&ui.window, |parent| prefs::about().present(parent))));
        action("quit", &["<Ctrl>q"], Box::new(|ui| ui.window.application().unwrap().quit()));
    }

    fn show_preferences(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        let dialog = prefs::dialog(&self.settings.borrow(), move |new| {
            if let Some(ui) = me.upgrade() {
                ui.apply_settings(new);
            }
        });
        *self.prefs_dialog.borrow_mut() = dialog.downgrade();
        kwin_frames::present(&self.window, |parent| dialog.present(parent));
    }

    /// Save new preferences and apply what changed.
    fn apply_settings(self: &Rc<Self>, new: Settings) {
        let old = self.settings.replace(new.clone());
        self.save_settings();
        if old.top_bar != new.top_bar {
            self.sync_tray(new.top_bar);
        }
        if old.top_bar != new.top_bar || old.date_menu != new.date_menu {
            self.on_selected();
        }
        if old.autostart != new.autostart {
            if let Err(e) = autostart::set(&glib::user_config_dir(), new.autostart) {
                eprintln!("could not change the login entry: {e}");
                self.refuse("autostart", &gettext("Couldn't change starting on login."), |s| s.autostart = false);
            }
        }
        if old.calendar_metric != new.calendar_metric {
            self.on_selected();
        }
        if old.location != new.location {
            if new.location {
                self.start_location();
            } else {
                self.stop_location();
            }
        }
        if old.animations != new.animations || old.adwaita != new.adwaita {
            self.apply_style();
        }
        if old.adwaita != new.adwaita {
            self.restyle();
        }
        if old.imperial != new.imperial {
            crate::units::set_imperial(new.imperial);
            self.view.close_details();
            self.refresh_display();
        }
    }

    /// Sky is always dark; Adwaita and Plasma follow the system and have no weather behind the cards.
    fn apply_style(&self) {
        let s = self.settings.borrow();
        let scheme = if s.adwaita { adw::ColorScheme::Default } else { adw::ColorScheme::ForceDark };
        if s.adwaita {
            self.window.add_css_class("adwaita");
        } else {
            self.window.remove_css_class("adwaita");
        }
        self.sky.set_animated(s.animations && !s.adwaita);
        plasma_look::set_enabled(s.adwaita && prefs::desktop() == prefs::Desktop::Kde);
        drop(s);
        // Notifies `restyle` when this turns light to dark or back.
        adw::StyleManager::default().set_color_scheme(scheme);
    }

    /// Rebuild what is drawn in colours picked for the old style.
    fn restyle(self: &Rc<Self>) {
        self.view.close_details();
        self.refresh_display();
    }

    fn save_settings(&self) {
        if let Err(e) = settings::save(&config_dir(), &self.settings.borrow()) {
            eprintln!("could not save settings: {e}");
        }
    }

    /// Redraw the pane and the sidebar cards from cached forecasts, e.g. after a unit change.
    fn refresh_display(self: &Rc<Self>) {
        for (key, card) in self.cards.borrow().iter() {
            if let Some(f) = self.forecasts.borrow().get(key) {
                card.update(f);
            }
        }
        self.on_selected();
    }

    fn on_selected(self: &Rc<Self>) {
        let Some(p) = self.selected() else {
            if self.places.borrow().is_empty() && !self.has_location() {
                self.publish(None);
                self.set_sky("sky-partly-day");
                self.view.close_details();
                self.sky.set_scene(None);
                self.stack.set_visible_child_name("welcome");
                self.maybe_screenshot();
            }
            return;
        };
        let key = places::key(&p);
        let cached = self.forecasts.borrow().get(&key).cloned();
        let error = self.errors.borrow().get(&key).cloned();
        match (cached, error) {
            (Some(f), _) => {
                self.show(&p, &f);
                self.fetch_average(&p, &f.current.time[..10]);
            }
            (None, Some(e)) => self.show_error(&e),
            (None, None) => {
                self.publish(None);
                self.sky.set_scene(None);
                self.stack.set_visible_child_name("loading");
            }
        }
    }

    fn show(&self, p: &Place, f: &Rc<Forecast>) {
        let day = f.current.is_day == 1;
        let now = Sky::from_wmo(f.current.weather_code);
        self.set_sky(now.css_class(day));
        let sky = !self.settings.borrow().adwaita;
        self.sky.set_scene(sky.then(|| anim::scene(f.current.weather_code, day)));
        let today = &f.current.time[..10];
        let average = self
            .averages
            .borrow()
            .get(&places::key(p))
            .filter(|(date, _)| date == today)
            .and_then(|(_, c)| c.clone());
        self.view.show(p, f, average);
        self.stack.set_visible_child_name("weather");
        self.update_tray(p, f);
        self.publish(Some((p, f)));
    }

    /// Feed the Kiwi extension the place on screen, or nothing.
    fn publish(&self, shown: Option<(&Place, &Forecast)>) {
        if let Some(i) = &self.integration {
            let s = self.settings.borrow();
            let json = match shown {
                Some((p, f)) if s.top_bar || s.date_menu => integration::forecast_json(&p.name, f, &s),
                _ => String::new(),
            };
            i.set(json);
        }
    }

    fn show_error(&self, msg: &str) {
        self.error.set_description(Some(&glib::markup_escape_text(msg)));
        self.view.close_details();
        self.sky.set_scene(None);
        self.stack.set_visible_child_name("error");
    }

    fn set_sky(&self, class: &str) {
        set_sky(self.pane.upcast_ref(), class);
        set_sky(self.side.upcast_ref(), class);
    }

    fn load_all(self: &Rc<Self>) {
        let mut all = self.places.borrow().clone();
        all.extend(self.my_location.borrow().clone());
        for p in all {
            self.fetch(p);
        }
    }

    /// Still in the sidebar: a saved city or the current "My Location".
    fn is_saved(&self, key: &str) -> bool {
        self.places.borrow().iter().any(|q| places::key(q) == key)
            || self.my_location.borrow().as_ref().is_some_and(|p| places::key(p) == key)
    }

    fn is_selected(&self, key: &str) -> bool {
        self.selected().is_some_and(|s| places::key(&s) == key)
    }

    fn fetch(self: &Rc<Self>, place: Place) {
        self.pending.set(self.pending.get() + 1);
        glib::spawn_future_local(clone!(#[strong(rename_to = ui)] self, async move {
            let p = place.clone();
            let res = gio::spawn_blocking(move || fetch(&p))
                .await
                .unwrap_or_else(|_| Err(gettext("The request crashed.")));
            ui.pending.set(ui.pending.get() - 1);
            let key = places::key(&place);
            let is_selected = ui.is_selected(&key);
            match res {
                _ if !ui.is_saved(&key) => {}
                Ok(f) => {
                    let f = Rc::new(f);
                    ui.errors.borrow_mut().remove(&key);
                    ui.forecasts.borrow_mut().insert(key.clone(), f.clone());
                    if let Some(card) = ui.cards.borrow().get(&key) {
                        card.update(&f);
                    }
                    if is_selected {
                        ui.show(&place, &f);
                    }
                    // Ten years of history is expensive under Open-Meteo's call weighting,
                    // so only the city on screen asks for it.
                    if is_selected {
                        ui.fetch_average(&place, &f.current.time[..10]);
                    }
                }
                Err(e) if ui.forecasts.borrow().contains_key(&key) => {
                    eprintln!("{}: refresh failed, keeping old data: {e}", place.name);
                }
                Err(e) => {
                    ui.errors.borrow_mut().insert(key, e.clone());
                    if is_selected {
                        ui.show_error(&e);
                    }
                }
            }
            if ui.pending.get() == 0 {
                ui.maybe_screenshot();
            }
        }));
    }

    /// Today's average daily high from the archive, once per city per day.
    fn fetch_average(self: &Rc<Self>, place: &Place, today: &str) {
        let key = places::key(place);
        if self.averages.borrow().get(&key).is_some_and(|(date, _)| date == today) {
            return;
        }
        // Placeholder so refreshes don't start a second download.
        self.averages.borrow_mut().insert(key.clone(), (today.to_string(), None));
        let (Some(year), Some(month), Some(day)) = (
            today.get(0..4).and_then(|s| s.parse::<i32>().ok()),
            today.get(5..7).and_then(|s| s.parse::<u32>().ok()),
            today.get(8..10).and_then(|s| s.parse::<u32>().ok()),
        ) else {
            return;
        };
        self.pending.set(self.pending.get() + 1);
        let (p, today) = (place.clone(), today.to_string());
        glib::spawn_future_local(clone!(#[strong(rename_to = ui)] self, async move {
            let res = gio::spawn_blocking(move || history(&p, year - 10, year - 1))
                .await
                .unwrap_or_else(|_| Err("The request crashed.".into()));
            ui.pending.set(ui.pending.get() - 1);
            match res {
                Ok(a) => {
                    let figures = climate::climate(&a.daily, month, day).map(Rc::new);
                    ui.averages.borrow_mut().insert(key.clone(), (today, figures));
                    let cached = ui.forecasts.borrow().get(&key).cloned();
                    if let (true, Some(f), Some(sel)) = (ui.is_selected(&key), cached, ui.selected()) {
                        ui.show(&sel, &f);
                    }
                }
                Err(e) => {
                    // Forget the placeholder so the next refresh tries again.
                    ui.averages.borrow_mut().remove(&key);
                    eprintln!("averages unavailable: {e}");
                }
            }
            if ui.pending.get() == 0 {
                ui.maybe_screenshot();
            }
        }));
    }

    fn add_place(self: &Rc<Self>, p: Place) {
        let (index, is_new) = places::add(&mut self.places.borrow_mut(), p.clone());
        if is_new {
            self.save();
            let row = self.make_card(&p, true);
            self.list.append(&row);
            self.fetch(p);
        }
        let row = places::city_row(index, self.has_location());
        self.list.select_row(self.list.row_at_index(row as i32).as_ref());
        self.close_sidebar_if_collapsed();
    }

    fn close_sidebar_if_collapsed(&self) {
        if self.split.is_collapsed() {
            self.split.set_show_sidebar(false);
        }
    }

    fn remove_place(self: &Rc<Self>, row: &gtk::ListBoxRow) {
        let Row::City(index) = places::row_kind(row.index() as usize, self.has_location()) else { return };
        let was_selected = row.is_selected();
        let p = self.places.borrow_mut().remove(index);
        let key = places::key(&p);
        self.cards.borrow_mut().remove(&key);
        self.forecasts.borrow_mut().remove(&key);
        self.errors.borrow_mut().remove(&key);
        self.averages.borrow_mut().remove(&key);
        self.save();
        self.list.remove(row);
        let len = self.places.borrow().len();
        if was_selected {
            let has_location = self.has_location();
            match (places::neighbor(index, len), has_location) {
                (Some(i), _) => self.list.select_row(self.list.row_at_index(places::city_row(i, has_location) as i32).as_ref()),
                (None, true) => self.list.select_row(self.list.row_at_index(0).as_ref()),
                (None, false) => self.on_selected(),
            }
        }
    }

    fn save(&self) {
        if let Err(e) = places::save(&config_dir(), &self.places.borrow()) {
            eprintln!("could not save cities: {e}");
        }
    }

    /// A sidebar row for `p`; cities get a remove button, "My Location" doesn't.
    fn make_card(self: &Rc<Self>, p: &Place, removable: bool) -> gtk::ListBoxRow {
        let text = |t: &str, class: &str, xalign: f32| {
            let l = label(t, &[class]);
            l.set_xalign(xalign);
            l
        };
        let name = text(&p.name, "city-name", 0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_hexpand(true);
        let sub = text(if removable { p.subtitle() } else { gettext("Current location") }.as_str(), "city-sub", 0.0);
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let cond = text("", "city-cond", 0.0);
        cond.set_valign(gtk::Align::End);
        cond.set_vexpand(true);
        cond.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let temp = text("", "city-temp", 1.0);
        temp.set_valign(gtk::Align::Start);
        let hl = text("", "city-hl", 1.0);
        hl.set_valign(gtk::Align::End);
        let card = gtk::Grid::builder().column_spacing(8).build();
        card.add_css_class("city-card");
        card.add_css_class("sky-partly-day");
        card.attach(&name, 0, 0, 1, 1);
        card.attach(&sub, 0, 1, 1, 1);
        card.attach(&temp, 1, 0, 1, 2);
        card.attach(&cond, 0, 2, 1, 1);
        card.attach(&hl, 1, 2, 1, 1);

        let remove = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(gettext("Remove City"))
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .build();
        remove.add_css_class("circular");
        remove.add_css_class("remove");
        let overlay = gtk::Overlay::builder().child(&card).build();
        // The cell lets the card step aside for one being dragged.
        let cell = Glide::new();
        cell.set_child(&overlay);
        let row = gtk::ListBoxRow::builder().child(&cell).build();
        if removable {
            overlay.add_overlay(&remove);
            remove.connect_clicked(clone!(#[weak(rename_to = ui)] self, #[weak] row, move |_| ui.remove_place(&row)));
            // Dragging the card carries its row to the list's drop target.
            let drag = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
            drag.connect_prepare(clone!(#[weak] card, #[weak] row, #[upgrade_or] None, move |source, x, y| {
                // The image includes the card's padding, which the pointer's coordinates leave out.
                let edge = card.compute_bounds(&card)?;
                let image = gtk::WidgetPaintable::new(Some(&card));
                source.set_icon(Some(&image), (x as f32 - edge.x()) as i32, (y as f32 - edge.y()) as i32);
                Some(gdk::ContentProvider::for_value(&row.to_value()))
            }));
            // `dragged` leaves a gap in the list and fills the drag image, the card itself, in the
            // looks where it has no background.
            drag.connect_drag_begin(clone!(#[weak] row, move |_, _| row.add_css_class("dragged")));
            drag.connect_drag_end(clone!(#[weak(rename_to = ui)] self, #[weak] row, move |_, _, _| {
                row.remove_css_class("dragged");
                ui.open_gap(None);
            }));
            card.add_controller(drag);
        }

        let c = CityCard { card, cond, temp, hl };
        if let Some(f) = self.forecasts.borrow().get(&places::key(p)) {
            c.update(f);
        }
        self.cards.borrow_mut().insert(places::key(p), c);
        row
    }

    /// A dragged city card opens a gap in the slot it is over, and dropping it moves it there.
    fn connect_reorder(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(gtk::ListBoxRow::static_type(), gdk::DragAction::MOVE);
        target.connect_motion(clone!(#[weak(rename_to = ui)] self, #[upgrade_or] gdk::DragAction::empty(), move |_, _, y| {
            ui.open_gap(ui.drop_row(y).as_ref());
            gdk::DragAction::MOVE
        }));
        target.connect_leave(clone!(#[weak(rename_to = ui)] self, move |_| ui.open_gap(None)));
        target.connect_drop(clone!(#[weak(rename_to = ui)] self, #[upgrade_or] false, move |_, value, _, y| {
            let (Ok(row), Some(onto)) = (value.get::<gtk::ListBoxRow>(), ui.drop_row(y)) else { return false };
            // The cards already stand where the new order puts them.
            ui.open_gap(None);
            ui.move_place(&row, &onto);
            true
        }));
        self.list.add_controller(target);
    }

    /// The city row a card dragged to `y` would land on: over the pinned "My Location" counts
    /// as the first city, and below the last one as the last.
    fn drop_row(&self, y: f64) -> Option<gtk::ListBoxRow> {
        let row = self.list.row_at_y(y as i32).or_else(|| self.list.last_child().and_downcast())?;
        if self.location_row.borrow().as_ref() == Some(&row) { self.list.row_at_index(1) } else { Some(row) }
    }

    /// Show where the dragged card would land: the cards between its own slot and `onto` step
    /// over by one, which leaves `onto`'s slot free. `None` lets them back.
    fn open_gap(&self, onto: Option<&gtk::ListBoxRow>) {
        let rows: Vec<gtk::ListBoxRow> = (0..).map_while(|i| self.list.row_at_index(i)).collect();
        let dragged = rows.iter().find(|r| r.has_css_class("dragged"));
        let (from, to) = dragged.zip(onto).map_or((0, 0), |(row, onto)| (row.index(), onto.index()));
        let step = dragged.and_then(|row| row.compute_bounds(&self.list)).map_or(0.0, |b| b.height());
        for (i, row) in (0..).zip(&rows) {
            let dy = if from < i && i <= to {
                -step
            } else if to <= i && i < from {
                step
            } else {
                0.0
            };
            if let Some(cell) = row.child().and_downcast::<Glide>() {
                cell.set_shift(dy);
            }
        }
    }

    /// Move a city's row into the slot of another.
    fn move_place(&self, row: &gtk::ListBoxRow, onto: &gtk::ListBoxRow) {
        let has_location = self.has_location();
        let (Row::City(from), Row::City(to)) = (
            places::row_kind(row.index() as usize, has_location),
            places::row_kind(onto.index() as usize, has_location),
        ) else {
            return;
        };
        if from == to {
            return;
        }
        let was_selected = row.is_selected();
        places::move_to(&mut self.places.borrow_mut(), from, to);
        self.save();
        let slot = onto.index();
        // A row removed while selected keeps its flag, and selecting it again would do nothing.
        self.list.unselect_row(row);
        self.list.remove(row);
        self.list.insert(row, slot);
        if was_selected {
            self.list.select_row(Some(row));
        }
    }

    /// Typing in the sidebar search swaps the city list for results; picking one adds it.
    fn connect_search(self: &Rc<Self>, results: &gtk::ListBox, side_stack: &gtk::Stack) {
        let found: Rc<RefCell<Vec<Place>>> = Rc::default();
        self.search.connect_search_changed(clone!(#[weak] results, #[weak] side_stack, #[strong] found, move |entry| {
            let query = entry.text().trim().to_string();
            results.remove_all();
            found.borrow_mut().clear();
            side_stack.set_visible_child_name(if query.is_empty() { "cities" } else { "results" });
            if query.chars().count() < 2 {
                return;
            }
            glib::spawn_future_local(clone!(#[weak] entry, #[strong] found, async move {
                let q = query.clone();
                let res = gio::spawn_blocking(move || api::search(&q)).await;
                if entry.text().trim() != query {
                    return; // a newer search is running
                }
                let places = match res {
                    Ok(Ok(places)) => places,
                    _ => {
                        results.append(&label(&gettext("Search failed"), &["dim-label"]));
                        return;
                    }
                };
                if places.is_empty() {
                    results.append(&label(&gettext("No results"), &["dim-label"]));
                }
                for p in &places {
                    let row = adw::ActionRow::builder()
                        .title(glib::markup_escape_text(&p.name))
                        .subtitle(glib::markup_escape_text(&p.subtitle()))
                        .activatable(true)
                        .build();
                    results.append(&row);
                }
                *found.borrow_mut() = places;
            }));
        }));
        self.search.connect_stop_search(|entry| entry.set_text(""));
        self.search.connect_activate(clone!(#[weak] results, move |_| {
            if let Some(row) = results.row_at_index(0) {
                row.activate();
            }
        }));
        results.connect_row_activated(clone!(#[weak(rename_to = ui)] self, move |_, row| {
            let Some(p) = found.borrow().get(row.index() as usize).cloned() else { return };
            ui.search.set_text("");
            ui.add_place(p);
        }));
    }

    /// Dev hook: WF_SCREENSHOT=out.png (and WF_SIZE=WxH) renders the window to a PNG and quits.
    fn maybe_screenshot(&self) {
        let Ok(path) = std::env::var("WF_SCREENSHOT") else { return };
        let win = self.window.clone();
        glib::timeout_add_local_once(Duration::from_millis(800), move || {
            dump_png(&win, &path);
            win.application().unwrap().quit();
        });
    }
}

impl CityCard {
    fn update(&self, f: &Forecast) {
        let c = &f.current;
        let sky = Sky::from_wmo(c.weather_code);
        set_sky(self.card.upcast_ref(), sky.css_class(c.is_day == 1));
        self.cond.set_text(&sky::description(c.weather_code));
        self.temp.set_text(&deg(c.temperature_2m));
        self.hl.set_text(&sky::high_low(f.daily.temperature_2m_max[0], f.daily.temperature_2m_min[0]));
    }
}

/// Collapse or expand the split view. On its own that hides or shows the sidebar at once, which
/// is right for the first layout; later the sidebar is pinned and slides instead. A breakpoint
/// switch unmaps the window content for a frame, which would skip the slide, so it waits for that.
fn collapse_sidebar(split: &adw::OverlaySplitView, collapsed: bool) {
    split.set_pin_sidebar(split.width() > 0);
    split.set_collapsed(collapsed);
    if !split.is_pin_sidebar() {
        return;
    }
    // Several may wait at once while the window is resized quickly: follow the latest state.
    split.add_tick_callback(|s, _| {
        if !s.is_mapped() {
            return glib::ControlFlow::Continue;
        }
        s.set_show_sidebar(!s.is_collapsed());
        glib::ControlFlow::Break
    });
}

/// The first descendant of `root` with this widget name.
fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = find_named(&c, name) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

fn set_sky(w: &gtk::Widget, class: &str) {
    for c in sky::ALL_CSS_CLASSES {
        w.remove_css_class(c);
    }
    w.add_css_class(class);
}

fn dump_png(w: &impl IsA<gtk::Widget>, path: &str) {
    let snap = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(w)).snapshot(&snap, w.width().into(), w.height().into());
    if let Some(node) = snap.to_node() {
        let renderer = gsk::CairoRenderer::new();
        renderer.realize_for_display(&WidgetExt::display(w)).expect("renderer");
        renderer.render_texture(&node, None).save_to_png(path).expect("save png");
        renderer.unrealize();
    }
}

fn fetch(p: &Place) -> Result<Forecast, String> {
    // Dev hook: WF_FIXTURE=file.json renders a saved response instead of calling the API.
    if let Some(path) = std::env::var_os("WF_FIXTURE") {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        return Forecast::from_json(&text).map_err(|e| e.to_string());
    }
    api::forecast(p).map_err(|e| e.to_string())
}

/// Ten years of daily history for a place. Open-Meteo counts such a request as hundreds of
/// calls (anything over two weeks is weighted), so it is kept on disk and fetched once per
/// place per year range.
fn history(p: &Place, from: i32, to: i32) -> Result<api::Archive, String> {
    // Dev hook: WF_ARCHIVE_FIXTURE=file.json reads saved history instead.
    if let Some(path) = std::env::var_os("WF_ARCHIVE_FIXTURE") {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        return serde_json::from_str(&text).map_err(|e| e.to_string());
    }
    let dir = cache_dir();
    let file = dir.join(format!("history-{}-{from}-{to}.json", places::key(p)));
    if let Some(a) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        return Ok(a);
    }
    let a = api::history(p, from, to).map_err(|e| e.to_string())?;
    let saved = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, serde_json::to_string(&a).unwrap_or_default()));
    if let Err(e) = saved {
        eprintln!("could not cache history at {}: {e}", file.display());
    }
    Ok(a)
}

fn config_dir() -> PathBuf {
    glib::user_config_dir().join("kiwi-weather")
}

fn cache_dir() -> PathBuf {
    glib::user_cache_dir().join("kiwi-weather")
}

/// Bring over cities and cached history from the app's old name, once.
pub fn migrate_old_folders() {
    for (old, new) in [
        (glib::user_config_dir().join("weather-frog"), config_dir()),
        (glib::user_cache_dir().join("weather-frog"), cache_dir()),
    ] {
        if let Err(e) = settings::migrate(&old, &new) {
            eprintln!("could not copy {} to {}: {e}", old.display(), new.display());
        }
    }
}
