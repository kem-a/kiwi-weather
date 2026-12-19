//! The GNOME Shell feed, published on D-Bus the way GNOME Weather feeds GNOME Shell. The user's
//! Kiwi extension (kiwi@kemma) draws from it: the top bar button and the date menu section, each
//! only when the app's settings ask for it.

use crate::api::Forecast;
use crate::i18n::{gettext, i18n_f};
use crate::settings::Settings;
use crate::sky::{self, Sky};
use crate::units;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const IFACE: &str = "com.github.KiwiWeather.ShellIntegration";
// Sandboxes hide GNOME Shell from the app, so the extension tells the app it is on
// (SetExtensionActive), and Ready asks it to, for when the app starts after it.
const XML: &str = r#"<node><interface name="com.github.KiwiWeather.ShellIntegration"><property name="Forecast" type="s" access="read"/><method name="SetExtensionActive"><arg name="active" type="b" direction="in"/></method><signal name="Ready"/></interface></node>"#;
const HOURS: usize = 5;

thread_local! {
    static KIWI: Cell<bool> = const { Cell::new(false) };
    static KIWI_CHANGED: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
}

/// Whether the Kiwi extension said it is on.
pub fn kiwi_active() -> bool {
    KIWI.get()
}

/// Call `changed` when the Kiwi extension turns on or off.
pub fn watch_kiwi(changed: impl Fn() + 'static) {
    KIWI_CHANGED.set(Some(Box::new(changed)));
}

pub struct Integration {
    conn: gio::DBusConnection,
    path: String,
    json: Rc<RefCell<String>>,
}

/// Export on the app's own object, whose bus name is the app ID.
pub fn export(app: &adw::Application) -> Option<Integration> {
    let conn = app.dbus_connection()?;
    let path = app.dbus_object_path()?.to_string();
    let info = gio::DBusNodeInfo::for_xml(XML).ok()?.lookup_interface(IFACE)?;
    let json = Rc::new(RefCell::new(String::new()));
    let reply = json.clone();
    conn.register_object(&path, &info)
        .property(move |_, _, _, _, _| reply.borrow().to_variant())
        .method_call(|_, _, _, _, _, params, inv| {
            if let Some((active,)) = params.get::<(bool,)>() {
                if KIWI.replace(active) != active {
                    KIWI_CHANGED.with_borrow(|f| f.as_ref().map(|f| f()));
                }
            }
            inv.return_value(None);
        })
        .build()
        .map_err(|e| eprintln!("date menu feed: {e}"))
        .ok()?;
    if let Err(e) = conn.emit_signal(None, &path, IFACE, "Ready", None) {
        eprintln!("date menu feed: {e}");
    }
    Some(Integration { conn, path, json })
}

impl Integration {
    /// Publish `json`, or nothing when empty, and tell listeners if it changed.
    pub fn set(&self, json: String) {
        if *self.json.borrow() == json {
            return;
        }
        *self.json.borrow_mut() = json.clone();
        let changed = HashMap::from([("Forecast".to_string(), json.to_variant())]);
        let args = glib::Variant::tuple_from_iter([IFACE.to_variant(), changed.to_variant(), Vec::<String>::new().to_variant()]);
        if let Err(e) = self.conn.emit_signal(None, &self.path, "org.freedesktop.DBus.Properties", "PropertiesChanged", Some(&args)) {
            eprintln!("date menu feed: {e}");
        }
    }
}

/// What the Kiwi extension shows: the flags from the settings, the current weather for the top
/// bar, and the next five hours in the chosen metric for the date menu.
pub fn forecast_json(place: &str, f: &Forecast, s: &Settings) -> String {
    let metric = s.calendar_metric.as_str();
    let c = &f.current;
    let h = &f.hourly;
    let first = sky::hourly_start(f) + 1;
    let hours: Vec<serde_json::Value> = (first..(first + HOURS).min(h.time.len()))
        .map(|i| {
            let value = match metric {
                "precipitation" => format!("{}%", h.precipitation_probability[i].unwrap_or(0)),
                "wind" => (units::speed(h.wind_speed_10m[i].unwrap_or(0.0)).round() as i64).to_string(),
                _ => sky::deg(h.temperature_2m[i]),
            };
            serde_json::json!({
                "hour": h.time[i][11..13].parse::<u32>().unwrap_or(0),
                "icon": crate::tray::symbolic(Sky::from_wmo(h.weather_code[i]).icon(h.is_day[i] == 1)),
                "value": value,
            })
        })
        .collect();
    // The unit goes in the title, so five values fit across the menu.
    let title = match metric {
        "precipitation" => gettext("Precipitation"),
        // xgettext:c-format
        "wind" => i18n_f("Wind (%s)", &[units::speed_unit()]),
        _ => gettext("Temperature"),
    };
    serde_json::json!({
        "top_bar": s.top_bar,
        "date_menu": s.date_menu,
        "current": {
            "icon": crate::tray::symbolic(Sky::from_wmo(c.weather_code).icon(c.is_day == 1)),
            "temperature": sky::deg(c.temperature_2m),
        },
        "place": place,
        "title": title,
        "hours": hours,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(metric: &str) -> serde_json::Value {
        let f = Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap();
        let s = Settings { top_bar: true, calendar_metric: metric.into(), ..Settings::default() };
        serde_json::from_str(&forecast_json("Riga", &f, &s)).unwrap()
    }

    #[test]
    fn next_five_hours_after_the_current_one() {
        let f = Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap();
        let now: u32 = f.current.time[11..13].parse().unwrap();
        let v = feed("temperature");
        let hours = v["hours"].as_array().unwrap();
        assert_eq!(hours.len(), 5);
        assert_eq!(hours[0]["hour"], (now + 1) % 24);
        assert!(hours[0]["value"].as_str().unwrap().ends_with('°'));
        assert!(hours[0]["icon"].as_str().unwrap().starts_with("weather-"));
        assert_eq!(v["place"], "Riga");
        assert_eq!(v["title"], "Temperature");
        assert_eq!((v["top_bar"].as_bool(), v["date_menu"].as_bool()), (Some(true), Some(false)));
        assert!(v["current"]["temperature"].as_str().unwrap().ends_with('°'));
    }

    #[test]
    fn precipitation_and_wind_values() {
        assert!(feed("precipitation")["hours"][0]["value"].as_str().unwrap().ends_with('%'));
        let wind = feed("wind");
        assert_eq!(wind["title"], "Wind (km/h)");
        assert!(wind["hours"][0]["value"].as_str().unwrap().parse::<i64>().is_ok());
    }
}
