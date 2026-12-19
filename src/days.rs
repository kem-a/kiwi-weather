//! Per-day figures from hourly data, for the detail popovers. Pure; no GTK.

use crate::api::Forecast;
use crate::details::{hours, pressure_trend, Trend};
use crate::i18n::{gettext, gettext_q, i18n_f};
use crate::sky::{self, compass, deg, uv_level};
use crate::units;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Metric {
    Conditions,
    Wind,
    Uv,
    Precipitation,
    Visibility,
    Humidity,
    Pressure,
    /// These three have their own popover layouts in `detail.rs`.
    Sun,
    Moon,
    Averages,
}

impl Metric {
    pub fn title(self) -> String {
        match self {
            Metric::Conditions => gettext("Conditions"),
            Metric::Wind => gettext("Wind"),
            Metric::Uv => gettext("UV Index"),
            Metric::Precipitation => gettext("Precipitation"),
            Metric::Visibility => gettext("Visibility"),
            Metric::Humidity => gettext("Humidity"),
            Metric::Pressure => gettext("Pressure"),
            Metric::Sun => gettext("Sun"),
            Metric::Moon => gettext("Moon"),
            Metric::Averages => gettext("Averages"),
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Metric::Conditions => "thermometer",
            Metric::Wind => "wind",
            Metric::Uv => "uv-index",
            Metric::Precipitation => "raindrop",
            Metric::Visibility => "mist",
            Metric::Humidity => "humidity",
            Metric::Pressure => "barometer",
            Metric::Sun => "sunrise",
            Metric::Moon => "moon-full",
            Metric::Averages => "thermometer-warmer",
        }
    }
}

/// One hourly column of the forecast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col {
    Temp,
    Feels,
    Chance,
    Wind,
    Gusts,
    Direction,
    Uv,
    Precip,
    /// Kilometres.
    Visibility,
    Humidity,
    DewPoint,
    Pressure,
}

pub fn column(f: &Forecast, col: Col) -> Vec<Option<f64>> {
    let h = &f.hourly;
    match col {
        Col::Temp => h.temperature_2m.iter().map(|&v| Some(v)).collect(),
        Col::Feels => h.apparent_temperature.clone(),
        Col::Chance => h.precipitation_probability.iter().map(|v| v.map(f64::from)).collect(),
        Col::Wind => h.wind_speed_10m.clone(),
        Col::Gusts => h.wind_gusts_10m.clone(),
        Col::Direction => h.wind_direction_10m.clone(),
        Col::Uv => h.uv_index.clone(),
        Col::Precip => h.precipitation.clone(),
        Col::Visibility => h.visibility.iter().map(|v| v.map(|m| m / 1000.0)).collect(),
        Col::Humidity => h.relative_humidity_2m.clone(),
        Col::DewPoint => h.dew_point_2m.clone(),
        Col::Pressure => h.pressure_msl.clone(),
    }
}

pub fn today(f: &Forecast) -> &str {
    &f.current.time[..10]
}

/// Dates with hourly data, in order ("YYYY-MM-DD"); yesterday comes first when loaded.
pub fn dates(f: &Forecast) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in &f.hourly.time {
        let d = &t[..10];
        if out.last().map(String::as_str) != Some(d) {
            out.push(d.to_string());
        }
    }
    out
}

/// (hour of day, value) for one column on one date, placed by the parsed hour.
pub fn day_points(f: &Forecast, date: &str, col: Col) -> Vec<(f64, Option<f64>)> {
    let values = column(f, col);
    f.hourly
        .time
        .iter()
        .zip(values)
        .filter(|(t, _)| t.starts_with(date))
        .filter_map(|(t, v)| Some((hours(date, t)?, v)))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub sum: f64,
}

pub fn stats(points: &[(f64, Option<f64>)]) -> Option<Stats> {
    let vals: Vec<f64> = points.iter().filter_map(|p| p.1).collect();
    if vals.is_empty() {
        return None;
    }
    let sum: f64 = vals.iter().sum();
    Some(Stats {
        min: vals.iter().copied().fold(f64::INFINITY, f64::min),
        max: vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        avg: sum / vals.len() as f64,
        sum,
    })
}

pub fn day_stats(f: &Forecast, date: &str, col: Col) -> Option<Stats> {
    stats(&day_points(f, date, col))
}

/// Value range of a column over every loaded day, so charts keep one scale while paging.
pub fn range(f: &Forecast, col: Col) -> Option<(f64, f64)> {
    let vals: Vec<f64> = column(f, col).into_iter().flatten().collect();
    if vals.is_empty() {
        return None;
    }
    Some((vals.iter().copied().fold(f64::INFINITY, f64::min), vals.iter().copied().fold(f64::NEG_INFINITY, f64::max)))
}

/// The date before `date` among the loaded dates, if any.
pub fn previous(f: &Forecast, date: &str) -> Option<String> {
    let all = dates(f);
    let i = all.iter().position(|d| d == date)?;
    i.checked_sub(1).map(|j| all[j].clone())
}

enum Tense {
    Past,
    Present,
    Future,
}

fn tense(f: &Forecast, date: &str) -> Tense {
    match date.cmp(today(f)) {
        std::cmp::Ordering::Less => Tense::Past,
        std::cmp::Ordering::Equal => Tense::Present,
        std::cmp::Ordering::Greater => Tense::Future,
    }
}

/// "Today", "Yesterday", "Tomorrow" or "On Monday".
pub fn day_word(f: &Forecast, date: &str) -> String {
    match offset(f, date) {
        Some(0) => gettext("Today"),
        Some(-1) => gettext("Yesterday"),
        Some(1) => gettext("Tomorrow"),
        _ => on_weekday(date),
    }
}

/// Days from today to `date`, when both are in the forecast.
pub fn offset(f: &Forecast, date: &str) -> Option<i64> {
    let all = dates(f);
    let (i, t) = (all.iter().position(|d| d == date)?, all.iter().position(|d| d == today(f))?);
    Some(i as i64 - t as i64)
}

/// "On Monday" for "YYYY-MM-DD".
fn on_weekday(date: &str) -> String {
    match weekday_index(date) {
        0 => gettext("On Monday"),
        1 => gettext("On Tuesday"),
        2 => gettext("On Wednesday"),
        3 => gettext("On Thursday"),
        4 => gettext("On Friday"),
        5 => gettext("On Saturday"),
        _ => gettext("On Sunday"),
    }
}

/// Weekday name for "YYYY-MM-DD".
pub fn weekday(date: &str) -> String {
    match weekday_index(date) {
        0 => gettext("Monday"),
        1 => gettext("Tuesday"),
        2 => gettext("Wednesday"),
        3 => gettext("Thursday"),
        4 => gettext("Friday"),
        5 => gettext("Saturday"),
        _ => gettext("Sunday"),
    }
}

/// One-letter weekday, 0 for Monday to 6 for Sunday.
pub fn weekday_letter(i: usize) -> String {
    match i {
        0 => gettext_q("Monday|M"),
        1 => gettext_q("Tuesday|T"),
        2 => gettext_q("Wednesday|W"),
        3 => gettext_q("Thursday|T"),
        4 => gettext_q("Friday|F"),
        5 => gettext_q("Saturday|S"),
        _ => gettext_q("Sunday|S"),
    }
}

/// Weekday of "YYYY-MM-DD", 0 for Monday to 6 for Sunday.
pub fn weekday_index(date: &str) -> usize {
    let p = |r: std::ops::Range<usize>| date.get(r).and_then(|s| s.parse::<i64>().ok()).unwrap_or(1);
    let (y, m, d) = (p(0..4), p(5..7), p(8..10));
    // Sakamoto's method; 0 = Sunday.
    const T: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let dow = (y + y / 4 - y / 100 + y / 400 + T[(m.clamp(1, 12) - 1) as usize] + d).rem_euclid(7);
    ((dow + 6) % 7) as usize
}

fn r(v: f64) -> i64 {
    v.round() as i64
}

/// Words for visibility in kilometres.
pub fn visibility_word(km: f64) -> String {
    match km {
        k if k >= 10.0 => gettext("perfectly clear"),
        k if k >= 5.0 => gettext("slightly hazy"),
        k if k >= 1.0 => gettext("hazy"),
        _ => gettext("foggy"),
    }
}

/// Large value and the line under it, for the popover header.
pub fn headline(f: &Forecast, metric: Metric, date: &str, feels: bool) -> (String, String) {
    let c = &f.current;
    let now = date == today(f);
    let no_data = || ("--".to_string(), gettext("No data"));
    match metric {
        Metric::Sun | Metric::Moon | Metric::Averages => (String::new(), String::new()),
        // xgettext:c-format
        Metric::Conditions if now && feels => (deg(c.apparent_temperature), i18n_f("Actual: %s", &[&deg(c.temperature_2m)])),
        Metric::Conditions if now => {
            (deg(c.temperature_2m), sky::high_low(f.daily.temperature_2m_max[0], f.daily.temperature_2m_min[0]))
        }
        Metric::Conditions => match day_stats(f, date, if feels { Col::Feels } else { Col::Temp }) {
            Some(s) => (
                format!("{} {}", deg(s.max), deg(s.min)),
                // xgettext:c-format
                if feels { i18n_f("Feels like, %s", &[units::temp_unit()]) } else { units::temp_name() },
            ),
            None => no_data(),
        },
        Metric::Wind if now => (
            format!("{} {}", units::speed_text(c.wind_speed_10m), compass(c.wind_direction_10m)),
            // xgettext:c-format
            i18n_f("Gusts: %s", &[&units::speed_text(c.wind_gusts_10m)]),
        ),
        Metric::Wind => match (day_stats(f, date, Col::Wind), day_stats(f, date, Col::Gusts)) {
            (Some(w), g) => (
                format!("{}–{}", r(units::speed(w.min)), units::speed_text(w.max)),
                // xgettext:c-format
                g.map_or(String::new(), |g| i18n_f("Gusts up to %s", &[&units::speed_text(g.max)])),
            ),
            _ => no_data(),
        },
        Metric::Uv => {
            let v = if now { c.uv_index } else { day_stats(f, date, Col::Uv).map(|s| s.max) };
            match v {
                Some(v) => (format!("{} {}", r(v), uv_level(v)), gettext("World Health Organization UVI")),
                None => no_data(),
            }
        }
        Metric::Precipitation => match day_stats(f, date, Col::Precip) {
            Some(s) => (mm(s.sum), gettext("Total for the day")),
            None => no_data(),
        },
        Metric::Visibility => {
            let v = if now { c.visibility.map(|m| m / 1000.0) } else { day_stats(f, date, Col::Visibility).map(|s| s.min) };
            match v {
                Some(km) => (km_text(km), capitalise(&visibility_word(km))),
                None => no_data(),
            }
        }
        // xgettext:c-format
        Metric::Humidity if now => (format!("{}%", r(c.relative_humidity_2m)), i18n_f("Dew point: %s", &[&deg(c.dew_point_2m)])),
        Metric::Humidity => match (day_stats(f, date, Col::Humidity), day_stats(f, date, Col::DewPoint)) {
            (Some(h), d) => (
                format!("{}%", r(h.avg)),
                d.map_or(gettext("Average"), |d| {
                    // xgettext:c-format
                    i18n_f("Average; dew point %s to %s", &[&deg(d.min), &deg(d.max)])
                }),
            ),
            _ => no_data(),
        },
        Metric::Pressure if now => {
            let trend = match pressure_trend(f, sky::hourly_start(f)) {
                Trend::Rising => gettext("Rising"),
                Trend::Falling => gettext("Falling"),
                Trend::Steady => gettext("Steady"),
            };
            (units::pressure_text(c.pressure_msl), trend)
        }
        Metric::Pressure => match day_stats(f, date, Col::Pressure) {
            Some(s) => (units::pressure_text(s.avg), gettext("Average")),
            None => no_data(),
        },
    }
}

/// Precipitation given in mm, shown in the chosen unit.
pub fn mm(v: f64) -> String {
    units::precip_text(v)
}

/// Distance given in km, shown in the chosen unit.
pub fn km_text(km: f64) -> String {
    units::distance_text(km)
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + c.as_str())
}

/// The "Daily Summary" paragraph. Empty when the popover has none.
pub fn summary(f: &Forecast, metric: Metric, date: &str) -> String {
    let t = tense(f, date);
    let day = day_word(f, date);
    let day = day.as_str();
    let c = &f.current;
    let no_data = || gettext("No data.");
    match metric {
        Metric::Conditions | Metric::Sun | Metric::Moon | Metric::Averages => String::new(),
        Metric::Wind => match (day_stats(f, date, Col::Wind), day_stats(f, date, Col::Gusts)) {
            (Some(w), g) => {
                let (min, max) = (r(units::speed(w.min)).to_string(), units::speed_text(w.max));
                let range = match (g.map(|g| units::speed_text(g.max)), &t) {
                    // xgettext:c-format
                    (None, Tense::Past) => i18n_f("%s, wind speeds were %s to %s.", &[day, &min, &max]),
                    // xgettext:c-format
                    (None, Tense::Present) => i18n_f("%s, wind speeds are %s to %s.", &[day, &min, &max]),
                    // xgettext:c-format
                    (None, Tense::Future) => i18n_f("%s, wind speeds will be %s to %s.", &[day, &min, &max]),
                    (Some(g), Tense::Past) => {
                        // xgettext:c-format
                        i18n_f("%s, wind speeds were %s to %s, with gusts up to %s.", &[day, &min, &max, &g])
                    }
                    (Some(g), Tense::Present) => {
                        // xgettext:c-format
                        i18n_f("%s, wind speeds are %s to %s, with gusts up to %s.", &[day, &min, &max, &g])
                    }
                    (Some(g), Tense::Future) => {
                        // xgettext:c-format
                        i18n_f("%s, wind speeds will be %s to %s, with gusts up to %s.", &[day, &min, &max, &g])
                    }
                };
                match t {
                    Tense::Present => {
                        let (speed, from) = (units::speed_text(c.wind_speed_10m), compass(c.wind_direction_10m));
                        // xgettext:c-format
                        format!("{} {range}", i18n_f("Wind is currently %s from the %s.", &[&speed, &from]))
                    }
                    _ => range,
                }
            }
            _ => no_data(),
        },
        Metric::Uv => {
            let points = day_points(f, date, Col::Uv);
            let high: Vec<f64> = points.iter().filter(|p| p.1.is_some_and(|v| v.round() >= 3.0)).map(|p| p.0).collect();
            match (stats(&points), high.first(), high.last()) {
                (None, ..) => no_data(),
                (Some(_), Some(a), Some(b)) => {
                    let (from, to) = (format!("{:02}:00", *a as i64), format!("{:02}:00", (*b as i64 + 1) % 24));
                    // xgettext:c-format
                    i18n_f("Use sun protection %s–%s.", &[&from, &to])
                }
                // xgettext:c-format
                (Some(s), ..) => i18n_f("%s levels all day.", &[&uv_level(s.max)]),
            }
        }
        Metric::Precipitation => match day_stats(f, date, Col::Precip) {
            None => no_data(),
            Some(s) => {
                let amount = match (s.sum < 0.05, &t) {
                    // xgettext:c-format
                    (true, Tense::Past) => i18n_f("%s, there was no precipitation.", &[day]),
                    // xgettext:c-format
                    (true, _) => i18n_f("%s, no precipitation is expected.", &[day]),
                    // xgettext:c-format
                    (false, Tense::Past) => i18n_f("%s, %s fell.", &[day, &mm(s.sum)]),
                    // xgettext:c-format
                    (false, _) => i18n_f("%s, %s is expected.", &[day, &mm(s.sum)]),
                };
                let chance = day_points(f, date, Col::Chance)
                    .into_iter()
                    .filter_map(|(h, v)| v.map(|v| (h, v)))
                    .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.total_cmp(&a.0)));
                match chance {
                    Some((h, p)) if p >= 10.0 => {
                        let (at, p) = (format!("{:02}:00", h as i64), r(p).to_string());
                        // xgettext:c-format
                        format!("{amount} {}", i18n_f("The chance is highest around %s, at %s%%.", &[&at, &p]))
                    }
                    _ => amount,
                }
            }
        },
        Metric::Visibility => match day_stats(f, date, Col::Visibility) {
            Some(s) => {
                let (word, min, max) = (visibility_word(s.min), r(units::distance(s.min)).to_string(), units::distance_text(s.max));
                let args: [&str; 4] = [day, &word, &min, &max];
                match t {
                    // xgettext:c-format
                    Tense::Past => i18n_f("%s, the visibility was %s, at %s to %s.", &args),
                    // xgettext:c-format
                    Tense::Present => i18n_f("%s, the visibility is %s, at %s to %s.", &args),
                    // xgettext:c-format
                    Tense::Future => i18n_f("%s, the visibility will be %s, at %s to %s.", &args),
                }
            }
            None => no_data(),
        },
        Metric::Humidity => match (day_stats(f, date, Col::Humidity), day_stats(f, date, Col::DewPoint)) {
            (Some(h), Some(d)) => {
                let (avg, min, max) = (r(h.avg).to_string(), deg(d.min), deg(d.max));
                let args: [&str; 4] = [day, &avg, &min, &max];
                match t {
                    // xgettext:c-format
                    Tense::Past => i18n_f("%s, the average humidity was %s%%. The dew point was %s to %s.", &args),
                    // xgettext:c-format
                    Tense::Present => i18n_f("%s, the average humidity is %s%%. The dew point is %s to %s.", &args),
                    // xgettext:c-format
                    Tense::Future => i18n_f("%s, the average humidity will be %s%%. The dew point will be %s to %s.", &args),
                }
            }
            (Some(h), None) => {
                let avg = r(h.avg).to_string();
                let args: [&str; 2] = [day, &avg];
                match t {
                    // xgettext:c-format
                    Tense::Past => i18n_f("%s, the average humidity was %s%%.", &args),
                    // xgettext:c-format
                    Tense::Present => i18n_f("%s, the average humidity is %s%%.", &args),
                    // xgettext:c-format
                    Tense::Future => i18n_f("%s, the average humidity will be %s%%.", &args),
                }
            }
            _ => no_data(),
        },
        Metric::Pressure => match day_stats(f, date, Col::Pressure) {
            None => no_data(),
            Some(s) => {
                let (avg, min) = (units::pressure_text(s.avg), units::pressure_text(s.min));
                let args: [&str; 3] = [day, &avg, &min];
                let day_part = match t {
                    // xgettext:c-format
                    Tense::Past => i18n_f("%s, the average pressure was %s, and the lowest was %s.", &args),
                    // xgettext:c-format
                    Tense::Present => i18n_f("%s, the average pressure is %s, and the lowest is %s.", &args),
                    // xgettext:c-format
                    Tense::Future => i18n_f("%s, the average pressure will be %s, and the lowest will be %s.", &args),
                };
                match t {
                    Tense::Present => {
                        let now = units::pressure_text(c.pressure_msl);
                        let now = [now.as_str()];
                        let trend = match pressure_trend(f, sky::hourly_start(f)) {
                            // xgettext:c-format
                            Trend::Rising => i18n_f("Pressure is currently %s and rising.", &now),
                            // xgettext:c-format
                            Trend::Falling => i18n_f("Pressure is currently %s and falling.", &now),
                            // xgettext:c-format
                            Trend::Steady => i18n_f("Pressure is currently %s and steady.", &now),
                        };
                        format!("{trend} {day_part}")
                    }
                    _ => day_part,
                }
            }
        },
    }
}

#[derive(Clone, Copy)]
enum Compare {
    Higher,
    Lower,
    Similar,
}

fn compare(a: f64, b: f64, tolerance: f64) -> Compare {
    if a > b + tolerance {
        Compare::Higher
    } else if a < b - tolerance {
        Compare::Lower
    } else {
        Compare::Similar
    }
}

/// The "Daily Comparison" line against the day before, when both days have data.
pub fn comparison(f: &Forecast, metric: Metric, date: &str) -> Option<String> {
    use Compare::*;
    let prev = previous(f, date)?;
    let pair = |col: Col| Some((day_stats(f, date, col)?, day_stats(f, &prev, col)?));
    let text = match metric {
        Metric::Conditions | Metric::Pressure | Metric::Sun | Metric::Moon | Metric::Averages => return None,
        Metric::Wind => match pair(Col::Wind).map(|(a, b)| compare(a.max, b.max, 2.0))? {
            Higher => gettext("The peak wind speed is higher than the day before."),
            Lower => gettext("The peak wind speed is lower than the day before."),
            Similar => gettext("The peak wind speed is similar to the day before."),
        },
        Metric::Uv => match pair(Col::Uv).map(|(a, b)| compare(a.max, b.max, 0.5))? {
            Higher => gettext("The peak UV index is higher than the day before."),
            Lower => gettext("The peak UV index is lower than the day before."),
            Similar => gettext("The peak UV index is similar to the day before."),
        },
        Metric::Precipitation => match pair(Col::Precip).map(|(a, b)| compare(a.sum, b.sum, 0.5))? {
            Higher => gettext("Total precipitation is higher than the day before."),
            Lower => gettext("Total precipitation is lower than the day before."),
            Similar => gettext("Total precipitation is similar to the day before."),
        },
        Metric::Visibility => match pair(Col::Visibility).map(|(a, b)| compare(a.avg, b.avg, 2.0))? {
            Higher => gettext("The average visibility is higher than the day before."),
            Lower => gettext("The average visibility is lower than the day before."),
            Similar => gettext("The average visibility is similar to the day before."),
        },
        Metric::Humidity => match pair(Col::Humidity).map(|(a, b)| compare(a.avg, b.avg, 3.0))? {
            Higher => gettext("The average humidity is higher than the day before."),
            Lower => gettext("The average humidity is lower than the day before."),
            Similar => gettext("The average humidity is similar to the day before."),
        },
    };
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Forecast {
        Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap()
    }

    #[test]
    fn dates_start_with_yesterday() {
        let f = fixture();
        let d = dates(&f);
        assert_eq!(d.len(), 11);
        assert_eq!(d[1], today(&f));
        assert_eq!(day_word(&f, &d[0]), "Yesterday");
        assert_eq!(day_word(&f, &d[1]), "Today");
        assert_eq!(day_word(&f, &d[2]), "Tomorrow");
        assert!(day_word(&f, &d[3]).starts_with("On "));
        assert!(previous(&f, &d[0]).is_none());
        assert_eq!(previous(&f, &d[1]).as_deref(), Some(d[0].as_str()));
    }

    #[test]
    fn hourly_high_low_match_daily() {
        let f = fixture();
        let s = day_stats(&f, today(&f), Col::Temp).unwrap();
        assert!((s.max - f.daily.temperature_2m_max[0]).abs() < 0.6, "{} vs {}", s.max, f.daily.temperature_2m_max[0]);
        assert!((s.min - f.daily.temperature_2m_min[0]).abs() < 0.6, "{} vs {}", s.min, f.daily.temperature_2m_min[0]);
    }

    #[test]
    fn points_follow_the_clock() {
        let f = fixture();
        let p = day_points(&f, today(&f), Col::Humidity);
        assert_eq!(p.len(), 24);
        assert_eq!(p[0].0, 0.0);
        assert_eq!(p[23].0, 23.0);
    }

    #[test]
    fn empty_day_reads_no_data() {
        let mut f = fixture();
        f.hourly.relative_humidity_2m.iter_mut().for_each(|v| *v = None);
        let d = dates(&f)[3].clone();
        assert_eq!(summary(&f, Metric::Humidity, &d), "No data.");
        assert_eq!(headline(&f, Metric::Humidity, &d, false).1, "No data");
        assert!(comparison(&f, Metric::Humidity, &d).is_none());
    }

    #[test]
    fn summaries_and_comparisons_read_well() {
        let mut f = fixture();
        let d = dates(&f);
        for (i, w) in f.hourly.wind_speed_10m.iter_mut().enumerate() {
            *w = Some(if i < 24 { 5.0 } else { 20.0 });
        }
        assert_eq!(comparison(&f, Metric::Wind, &d[1]).unwrap(), "The peak wind speed is higher than the day before.");
        assert!(summary(&f, Metric::Wind, &d[0]).starts_with("Yesterday, wind speeds were 5 to 5 km/h"));
        assert!(summary(&f, Metric::Wind, &d[1]).starts_with("Wind is currently"));
        assert!(summary(&f, Metric::Wind, &d[2]).starts_with("Tomorrow, wind speeds will be 20 to 20 km/h"));
        assert!(comparison(&f, Metric::Pressure, &d[1]).is_none());
        for m in [Metric::Uv, Metric::Precipitation, Metric::Visibility, Metric::Humidity, Metric::Pressure] {
            let s = summary(&f, m, &d[1]);
            assert!(s.ends_with('.') && !s.contains("No data"), "{m:?}: {s}");
        }
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday("2026-12-11"), "Friday");
        assert_eq!(weekday("2026-12-14"), "Monday");
        assert_eq!(weekday("2024-02-29"), "Thursday");
    }
}
