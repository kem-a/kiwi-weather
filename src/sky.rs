//! Pure mapping from forecast data to what the UI shows.

use crate::api::Forecast;
use crate::i18n::{gettext, i18n_f};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sky {
    Clear,
    MostlyClear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Sleet,
    Snow,
    Storm,
    Hail,
}

/// Every WMO code Open-Meteo documents.
#[cfg(test)]
pub const WMO_CODES: [u8; 28] = [
    0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85, 86,
    95, 96, 99,
];

impl Sky {
    pub fn from_wmo(code: u8) -> Sky {
        match code {
            0 => Sky::Clear,
            1 => Sky::MostlyClear,
            2 => Sky::PartlyCloudy,
            45 | 48 => Sky::Fog,
            51 | 53 | 55 => Sky::Drizzle,
            56 | 57 | 66 | 67 => Sky::Sleet,
            61 | 63 | 65 | 80 | 81 | 82 => Sky::Rain,
            71 | 73 | 75 | 77 | 85 | 86 => Sky::Snow,
            95 => Sky::Storm,
            96 | 99 => Sky::Hail,
            _ => Sky::Cloudy,
        }
    }

    pub fn icon(self, day: bool) -> &'static str {
        match (self, day) {
            (Sky::Clear, true) => "clear-day",
            (Sky::Clear, false) => "clear-night",
            (Sky::MostlyClear, true) => "mostly-clear-day",
            (Sky::MostlyClear, false) => "mostly-clear-night",
            (Sky::PartlyCloudy, true) => "partly-cloudy-day",
            (Sky::PartlyCloudy, false) => "partly-cloudy-night",
            (Sky::Cloudy, _) => "cloudy",
            (Sky::Fog, true) => "fog-day",
            (Sky::Fog, false) => "fog-night",
            (Sky::Drizzle, _) => "drizzle",
            (Sky::Rain, _) => "rain",
            (Sky::Sleet, _) => "sleet",
            (Sky::Snow, _) => "snow",
            (Sky::Storm, _) => "thunderstorms-rain",
            (Sky::Hail, _) => "thunderstorms-hail",
        }
    }

    /// CSS class for the window background gradient.
    pub fn css_class(self, day: bool) -> &'static str {
        match (self, day) {
            (Sky::Storm | Sky::Hail, _) => "sky-storm",
            (Sky::Clear | Sky::MostlyClear, true) => "sky-clear-day",
            (Sky::Clear | Sky::MostlyClear, false) => "sky-clear-night",
            (Sky::PartlyCloudy, true) => "sky-partly-day",
            (Sky::Cloudy, true) => "sky-cloudy-day",
            (Sky::Fog, true) => "sky-fog-day",
            (Sky::PartlyCloudy | Sky::Cloudy | Sky::Fog, false) => "sky-cloudy-night",
            (Sky::Drizzle | Sky::Rain | Sky::Sleet, true) => "sky-rain-day",
            (Sky::Drizzle | Sky::Rain | Sky::Sleet, false) => "sky-rain-night",
            (Sky::Snow, true) => "sky-snow-day",
            (Sky::Snow, false) => "sky-snow-night",
        }
    }

    #[cfg(test)]
    pub fn is_wet(self) -> bool {
        !matches!(self, Sky::Clear | Sky::MostlyClear | Sky::PartlyCloudy | Sky::Cloudy | Sky::Fog)
    }
}

pub const ALL_CSS_CLASSES: [&str; 11] = [
    "sky-clear-day",
    "sky-clear-night",
    "sky-partly-day",
    "sky-cloudy-day",
    "sky-fog-day",
    "sky-cloudy-night",
    "sky-rain-day",
    "sky-rain-night",
    "sky-snow-day",
    "sky-snow-night",
    "sky-storm",
];

pub fn description(code: u8) -> String {
    match code {
        0 => gettext("Clear"),
        1 => gettext("Mostly Clear"),
        2 => gettext("Partly Cloudy"),
        3 => gettext("Cloudy"),
        45 => gettext("Fog"),
        48 => gettext("Freezing Fog"),
        51 => gettext("Light Drizzle"),
        53 => gettext("Drizzle"),
        55 => gettext("Heavy Drizzle"),
        56 | 57 => gettext("Freezing Drizzle"),
        61 => gettext("Light Rain"),
        63 => gettext("Rain"),
        65 => gettext("Heavy Rain"),
        66 | 67 => gettext("Freezing Rain"),
        71 => gettext("Light Snow"),
        73 => gettext("Snow"),
        75 => gettext("Heavy Snow"),
        77 => gettext("Snow Grains"),
        80 => gettext("Light Showers"),
        81 => gettext("Showers"),
        82 => gettext("Heavy Showers"),
        85 => gettext("Snow Showers"),
        86 => gettext("Heavy Snow Showers"),
        95 => gettext("Thunderstorm"),
        96 | 99 => gettext("Thunderstorm with Hail"),
        _ => gettext("Unknown"),
    }
}

/// Rounded temperature (given in °C) with a degree sign in the chosen unit, never "-0°".
pub fn deg(t: f64) -> String {
    format!("{}°", crate::units::temp(t).round() as i64)
}

/// "H:12°  L:3°" for a day's high and low, given in °C.
pub fn high_low(high: f64, low: f64) -> String {
    // xgettext:c-format
    i18n_f("H:%s  L:%s", &[&deg(high), &deg(low)])
}

/// Index of the current hour in the hourly arrays.
pub fn hourly_start(f: &Forecast) -> usize {
    let hour = &f.current.time[..13];
    f.hourly.time.iter().position(|t| t.starts_with(hour)).unwrap_or(0)
}

/// Position of `t` on a range bar spanning `min..max`, 0.0 to 1.0.
pub fn frac(t: f64, min: f64, max: f64) -> f64 {
    if max > min { ((t - min) / (max - min)).clamp(0.0, 1.0) } else { 0.5 }
}

pub fn uv_level(uv: f64) -> String {
    match uv.round() as i64 {
        ..=2 => gettext("Low"),
        3..=5 => gettext("Moderate"),
        6..=7 => gettext("High"),
        8..=10 => gettext("Very High"),
        _ => gettext("Extreme"),
    }
}

/// 16-point compass name for a bearing, as macOS shows it.
pub fn compass(deg: f64) -> String {
    match ((deg.rem_euclid(360.0) + 11.25) / 22.5) as usize % 16 {
        // TRANSLATORS: compass directions, abbreviated
        0 => gettext("N"),
        1 => gettext("NNE"),
        2 => gettext("NE"),
        3 => gettext("ENE"),
        4 => gettext("E"),
        5 => gettext("ESE"),
        6 => gettext("SE"),
        7 => gettext("SSE"),
        8 => gettext("S"),
        9 => gettext("SSW"),
        10 => gettext("SW"),
        11 => gettext("WSW"),
        12 => gettext("W"),
        13 => gettext("WNW"),
        14 => gettext("NW"),
        _ => gettext("NNW"),
    }
}

pub fn feels_like_text(actual: f64, feels: f64) -> String {
    match feels - actual {
        d if d <= -2.0 => gettext("Wind is making it feel colder."),
        d if d >= 2.0 => gettext("Humidity is making it feel warmer."),
        _ => gettext("Similar to the actual temperature."),
    }
}

pub fn visibility_text(meters: f64) -> String {
    match meters {
        m if m >= 10_000.0 => gettext("Perfectly clear view."),
        m if m >= 5_000.0 => gettext("Light haze is reducing visibility."),
        m if m >= 1_000.0 => gettext("Haze is affecting visibility."),
        _ => gettext("Fog is limiting visibility."),
    }
}

/// Map a temperature to a range-bar colour, as RGB 0.0 to 1.0.
pub fn temp_color(t: f64) -> (f64, f64, f64) {
    const STOPS: [(f64, (f64, f64, f64)); 6] = [
        (-15.0, (0.36, 0.55, 1.00)),
        (0.0, (0.40, 0.80, 0.96)),
        (10.0, (0.55, 0.86, 0.47)),
        (20.0, (0.97, 0.82, 0.27)),
        (30.0, (0.97, 0.58, 0.24)),
        (40.0, (0.93, 0.32, 0.31)),
    ];
    let t = t.clamp(STOPS[0].0, STOPS[5].0);
    let i = STOPS.iter().rposition(|s| s.0 <= t).unwrap().min(4);
    let ((t0, a), (t1, b)) = (STOPS[i], STOPS[i + 1]);
    let k = (t - t0) / (t1 - t0);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Forecast {
        Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap()
    }

    #[test]
    fn every_code_has_assets_and_text() {
        for code in WMO_CODES {
            assert_ne!(description(code), "Unknown", "code {code}");
            for day in [true, false] {
                let sky = Sky::from_wmo(code);
                assert!(crate::icons::bytes(sky.icon(day)).is_some(), "icon for {code}");
                assert!(ALL_CSS_CLASSES.contains(&sky.css_class(day)), "css for {code}");
            }
        }
    }

    #[test]
    fn hourly_starts_at_current_hour() {
        let f = fixture();
        let i = hourly_start(&f);
        assert_eq!(&f.hourly.time[i][..13], &f.current.time[..13]);
    }

    #[test]
    fn helpers() {
        assert_eq!(deg(-0.4), "0°");
        assert_eq!(deg(-2.6), "-3°");
        assert_eq!(frac(5.0, 0.0, 10.0), 0.5);
        assert_eq!(frac(-5.0, 0.0, 10.0), 0.0);
        assert_eq!(frac(3.0, 3.0, 3.0), 0.5);
        assert_eq!(compass(124.0), "SE");
        assert_eq!(compass(111.0), "ESE");
        assert_eq!(compass(123.0), "ESE");
        assert_eq!(compass(350.0), "N");
        assert_eq!(compass(-10.0), "N");
        assert_eq!(uv_level(0.4), "Low");
        assert_eq!(uv_level(6.0), "High");
        let c = temp_color(-50.0);
        assert_eq!(c, (0.36, 0.55, 1.00));
        let c = temp_color(99.0);
        assert_eq!(c, (0.93, 0.32, 0.31));
    }
}
