//! Tray icon with the current weather, for any panel with a StatusNotifierItem host: KDE Plasma,
//! or GNOME with a tray extension such as AppIndicator Support.

use crate::api::Forecast;
use crate::i18n::{gettext, i18n_f};
use crate::prefs::{desktop, Desktop};
use crate::sky::{self, Sky};
use crate::units;
use gtk::{cairo, gdk, gio, glib, prelude::*};
use ksni::blocking::TrayMethods;

pub type Handle = ksni::blocking::Handle<Tray>;
const SIZE: i32 = 64;

pub struct Tray {
    title: String,
    text: String,
    /// Used when there is no pixmap.
    icon_name: String,
    icon: Vec<ksni::Icon>,
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "kiwi-weather".into()
    }
    fn title(&self) -> String {
        crate::APP_NAME.into()
    }
    fn icon_name(&self) -> String {
        if self.icon.is_empty() { self.icon_name.clone() } else { String::new() }
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.title.clone(), description: self.text.clone(), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        on_main(|app| app.activate());
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem { label: gettext("Open Kiwi Weather"), activate: Box::new(|_| on_main(|app| app.activate())), ..Default::default() }.into(),
            ksni::MenuItem::Separator,
            StandardItem { label: gettext("Quit"), icon_name: "application-exit".into(), activate: Box::new(|_| on_main(|app| app.quit())), ..Default::default() }.into(),
        ]
    }
}

/// Tray callbacks run on ksni's thread; GTK is only touched from the main loop.
fn on_main(f: fn(&gio::Application)) {
    glib::MainContext::default().invoke(move || {
        if let Some(app) = gio::Application::default() {
            f(&app);
        }
    });
}

/// Whether a tray host is running on the session bus.
pub fn host_available() -> bool {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .and_then(|c| {
            c.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Some(&("org.kde.StatusNotifierWatcher",).to_variant()),
                Some(glib::VariantTy::new("(b)").unwrap()),
                gio::DBusCallFlags::NONE,
                1000,
                gio::Cancellable::NONE,
            )
        })
        .ok()
        .and_then(|v| v.child_value(0).get::<bool>())
        .unwrap_or(false)
}

/// With `wait`, a missing tray host isn't an error: the icon appears once one starts, as at
/// login or while GNOME Shell restarts its extensions.
pub fn start(wait: bool) -> Result<Handle, String> {
    Tray { title: crate::APP_NAME.into(), text: String::new(), icon_name: crate::APP_ID.into(), icon: vec![] }
        .assume_sni_available(wait)
        .spawn()
        .map_err(|e| e.to_string())
}

/// Show the current weather of `place`.
pub fn set(handle: &Handle, place: &str, f: &Forecast) {
    let c = &f.current;
    let sky = Sky::from_wmo(c.weather_code).icon(c.is_day == 1);
    // Plasma draws a named symbolic icon in its panel's text colour; it can't recolour pixels.
    let icon = if desktop() == Desktop::Kde { vec![] } else { pixmap(sky) };
    let (title, text) = tooltip(place, f);
    handle.update(move |t| {
        t.title = title;
        t.text = text;
        t.icon_name = symbolic(sky).into();
        t.icon = icon;
    });
}

/// The place and temperature, then one detail per line.
fn tooltip(place: &str, f: &Forecast) -> (String, String) {
    let c = &f.current;
    let title = format!("{place}  {}", sky::deg(c.temperature_2m));
    let (high, low) = (sky::deg(f.daily.temperature_2m_max[0]), sky::deg(f.daily.temperature_2m_min[0]));
    let (speed, from) = (units::speed_text(c.wind_speed_10m), sky::compass(c.wind_direction_10m));
    // xgettext:c-format
    let feels = i18n_f("Feels like %s", &[&sky::deg(c.apparent_temperature)]);
    // xgettext:c-format
    let high_low = i18n_f("H:%s L:%s", &[&high, &low]);
    // xgettext:c-format
    let wind = i18n_f("Wind %s %s", &[&speed, &from]);
    // xgettext:c-format
    let humidity = i18n_f("Humidity %s%%", &[&(c.relative_humidity_2m.round() as i64).to_string()]);
    let mut lines = vec![sky::description(c.weather_code), feels, high_low, wind, humidity];
    if let Some(p) = f.daily.precipitation_probability_max[0] {
        // xgettext:c-format
        lines.push(i18n_f("Precipitation chance %s%%", &[&p.to_string()]));
    }
    (title, lines.join("\n"))
}

/// The theme's symbolic weather icon, the family GNOME's own weather uses.
pub fn symbolic(icon: &str) -> &'static str {
    match icon {
        "clear-day" => "weather-clear-symbolic",
        "clear-night" => "weather-clear-night-symbolic",
        "mostly-clear-day" | "partly-cloudy-day" => "weather-few-clouds-symbolic",
        "mostly-clear-night" | "partly-cloudy-night" => "weather-few-clouds-night-symbolic",
        "fog-day" | "fog-night" => "weather-fog-symbolic",
        "drizzle" => "weather-showers-scattered-symbolic",
        "rain" | "sleet" => "weather-showers-symbolic",
        "snow" => "weather-snow-symbolic",
        "thunderstorms-rain" | "thunderstorms-hail" => "weather-storm-symbolic",
        _ => "weather-overcast-symbolic",
    }
}

/// A plain white weather symbol filling the square; the temperature is in the tooltip. On GNOME
/// with the Kiwi extension the panel shows a proper icon-and-label button instead.
fn pixmap(icon: &str) -> Vec<ksni::Icon> {
    let display = gdk::Display::default().expect("display");
    let glyph = gtk::IconTheme::for_display(&display).lookup_icon(
        symbolic(icon),
        &[],
        SIZE,
        1,
        gtk::TextDirection::None,
        gtk::IconLookupFlags::FORCE_SYMBOLIC,
    );
    let snapshot = gtk::Snapshot::new();
    glyph.snapshot_symbolic(&snapshot, SIZE as f64, SIZE as f64, &[gdk::RGBA::WHITE]);
    canvas(|cr| {
        if let Some(node) = snapshot.to_node() {
            node.draw(cr);
        }
    })
}

fn canvas(draw: impl FnOnce(&cairo::Context)) -> Vec<ksni::Icon> {
    let mut out = cairo::ImageSurface::create(cairo::Format::ARgb32, SIZE, SIZE).expect("tray surface");
    draw(&cairo::Context::new(&out).expect("cairo"));
    out.flush();
    let data = to_argb(&out.data().expect("tray pixels"));
    vec![ksni::Icon { width: SIZE, height: SIZE, data }]
}

/// Cairo's premultiplied native-endian ARGB32 to the straight big-endian ARGB the tray protocol uses.
fn to_argb(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(4)
        .flat_map(|p| {
            let v = u32::from_ne_bytes([p[0], p[1], p[2], p[3]]);
            let a = v >> 24;
            let c = |shift: u32| if a == 0 { 0 } else { (((v >> shift) & 255) * 255 + a / 2) / a } as u8;
            [a as u8, c(16), c(8), c(0)]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_become_straight_big_endian_argb() {
        // Half-transparent red, premultiplied.
        assert_eq!(to_argb(&0x8080_0000u32.to_ne_bytes()), [0x80, 0xff, 0, 0]);
        assert_eq!(to_argb(&0xff12_3456u32.to_ne_bytes()), [0xff, 0x12, 0x34, 0x56]);
        assert_eq!(to_argb(&[0, 0, 0, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn tooltip_has_temperature_and_details() {
        let f = Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap();
        let (title, text) = tooltip("Riga", &f);
        assert!(title.starts_with("Riga  ") && title.ends_with('°'));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], sky::description(f.current.weather_code));
        assert!(lines[1].starts_with("Feels like ") && lines[1].ends_with('°'));
        assert!(lines[2].starts_with("H:"));
        assert!(lines[3].starts_with("Wind ") && lines[3].contains("km/h"));
        assert!(lines[4].starts_with("Humidity ") && lines[4].ends_with('%'));
    }
}
