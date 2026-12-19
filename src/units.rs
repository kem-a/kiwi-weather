//! Display units. Forecast data stays metric; only what is shown is converted, so the
//! thresholds behind descriptions ("Wind is making it feel colder") don't change.

use crate::i18n::gettext;
use std::cell::Cell;

thread_local! {
    static IMPERIAL: Cell<bool> = const { Cell::new(false) };
}

pub fn set_imperial(on: bool) {
    IMPERIAL.with(|c| c.set(on));
}

pub fn imperial() -> bool {
    IMPERIAL.with(|c| c.get())
}

pub fn temp(c: f64) -> f64 {
    if imperial() { c * 1.8 + 32.0 } else { c }
}

/// A temperature difference, such as "2° from average": scaled, not offset.
pub fn temp_delta(d: f64) -> f64 {
    if imperial() { d * 1.8 } else { d }
}

pub fn temp_unit() -> &'static str {
    if imperial() { "°F" } else { "°C" }
}

pub fn temp_name() -> String {
    if imperial() { gettext("Fahrenheit (°F)") } else { gettext("Celsius (°C)") }
}

pub fn speed(kmh: f64) -> f64 {
    if imperial() { kmh / 1.609344 } else { kmh }
}

pub fn speed_unit() -> &'static str {
    if imperial() { "mph" } else { "km/h" }
}

pub fn speed_text(kmh: f64) -> String {
    format!("{} {}", speed(kmh).round() as i64, speed_unit())
}

pub fn precip(mm: f64) -> f64 {
    if imperial() { mm / 25.4 } else { mm }
}

pub fn precip_text(mm: f64) -> String {
    if imperial() {
        match mm / 25.4 {
            i if i < 0.005 => "0 in".into(),
            i => format!("{i:.2} in"),
        }
    } else {
        match mm {
            v if v < 0.05 => "0 mm".into(),
            v if v < 10.0 => format!("{v:.1} mm"),
            v => format!("{} mm", v.round() as i64),
        }
    }
}

/// Snowfall, given in centimetres.
pub fn snow_text(cm: f64) -> String {
    if imperial() {
        format!("{} in", (cm / 2.54).round().max(1.0) as i64)
    } else {
        format!("{} cm", cm.round().max(1.0) as i64)
    }
}

pub fn distance(km: f64) -> f64 {
    if imperial() { km / 1.609344 } else { km }
}

pub fn distance_unit() -> &'static str {
    if imperial() { "mi" } else { "km" }
}

pub fn distance_text(km: f64) -> String {
    let (d, u) = (distance(km), distance_unit());
    if d >= 10.0 { format!("{} {u}", d.round() as i64) } else { format!("{d:.1} {u}") }
}

pub fn pressure(hpa: f64) -> f64 {
    if imperial() { hpa * 0.029_529_983 } else { hpa }
}

pub fn pressure_unit() -> &'static str {
    if imperial() { "inHg" } else { "hPa" }
}

pub fn pressure_number(hpa: f64) -> String {
    if imperial() { format!("{:.2}", pressure(hpa)) } else { format!("{}", hpa.round() as i64) }
}

pub fn pressure_text(hpa: f64) -> String {
    format!("{} {}", pressure_number(hpa), pressure_unit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_is_unchanged() {
        set_imperial(false);
        assert_eq!(temp(1.0), 1.0);
        assert_eq!(speed_text(12.4), "12 km/h");
        assert_eq!(precip_text(2.06), "2.1 mm");
        assert_eq!(distance_text(24.2), "24 km");
        assert_eq!(pressure_text(993.4), "993 hPa");
    }

    #[test]
    fn imperial_conversions() {
        set_imperial(true);
        assert_eq!(temp(0.0), 32.0);
        assert_eq!(temp(-40.0), -40.0);
        assert_eq!(temp_delta(5.0), 9.0);
        assert_eq!(speed_text(100.0), "62 mph");
        assert_eq!(precip_text(25.4), "1.00 in");
        assert_eq!(precip_text(0.0), "0 in");
        assert_eq!(snow_text(5.08), "2 in");
        assert_eq!(distance_text(16.09344), "10 mi");
        assert_eq!(pressure_text(993.0), "29.32 inHg");
        set_imperial(false);
    }
}
