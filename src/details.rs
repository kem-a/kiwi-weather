//! Pure helpers for the detail cards: moon, UV, averages, pressure, precipitation, sun arc.

use crate::api::{Daily, Forecast};
use crate::astro;
use crate::i18n::{gettext, i18n_f, ngettext};
use crate::sky::uv_level;

const SYNODIC_DAYS: f64 = 29.53;

pub struct Moon {
    pub name: String,
    /// Position in the cycle: 0 new, 0.5 full.
    pub phase: f64,
    /// Lit fraction of the disc, 0 to 1.
    pub illumination: f64,
    pub days_to_full: i64,
    /// Next rise or set after now: ("Moonrise" or "Moonset", "HH:MM").
    pub next_event: Option<(String, String)>,
}

pub fn moon(f: &Forecast) -> Option<Moon> {
    let d = &f.daily;
    let phase = d.moon_phase.first().copied().flatten()?.rem_euclid(1.0);
    let now = f.current.time.as_str();
    let next_event = (0..d.time.len().min(2))
        .flat_map(|i| [(true, &d.moonrise[i]), (false, &d.moonset[i])])
        .filter_map(|(rise, t)| t.as_deref().filter(|t| *t > now).map(|t| (rise, t)))
        .min_by(|a, b| a.1.cmp(b.1))
        .map(|(rise, t)| (if rise { gettext("Moonrise") } else { gettext("Moonset") }, t.get(11..16).unwrap_or(t).to_string()));
    Some(Moon {
        name: phase_name(phase),
        phase,
        illumination: (1.0 - (std::f64::consts::TAU * phase).cos()) / 2.0,
        days_to_full: next_full_moon(f, &f.daily.time[0]).map_or(0, |n| n.1),
        next_event,
    })
}

/// Moon phase on `date`: Open-Meteo's value where the forecast has one, otherwise extrapolated
/// from today's at the mean synodic month (off by up to about half a day).
pub fn phase_on(f: &Forecast, date: &str) -> Option<f64> {
    let d = &f.daily;
    if let Some(p) = d.time.iter().position(|t| t == date).and_then(|i| d.moon_phase[i]) {
        return Some(p.rem_euclid(1.0));
    }
    let p0 = d.moon_phase.first().copied().flatten()?;
    Some((p0 + astro::days_between(&d.time[0], date) as f64 / astro::SYNODIC).rem_euclid(1.0))
}

/// The first full moon on or after `from`: its date and how many days away it is. The day is the
/// one whose phase is nearest 0.5 where the phase crosses it, so the card, the popover row and
/// the calendar all agree.
pub fn next_full_moon(f: &Forecast, from: &str) -> Option<(String, i64)> {
    let near = |d: i64| phase_on(f, &astro::add_days(from, d)).map(|p| (p - 0.5).abs()).unwrap_or(1.0);
    // Start a day early: `from` may itself be the full moon, with the crossing just before it.
    for d in -1..40 {
        let (a, b) = (phase_on(f, &astro::add_days(from, d)), phase_on(f, &astro::add_days(from, d + 1)));
        if let (Some(a), Some(b)) = (a, b) {
            if a <= 0.5 && b > 0.5 && b > a {
                let day = if near(d) <= near(d + 1) { d } else { d + 1 };
                if day >= 0 {
                    return Some((astro::add_days(from, day), day));
                }
            }
        }
    }
    None
}

/// Full-moon days in the month starting on `first` ("YYYY-MM-01"), by the same rule as
/// `next_full_moon`, so the calendar agrees with the "Next Full Moon" row.
pub fn full_moons_in(f: &Forecast, first: &str) -> Vec<String> {
    let (y, m, _) = astro::ymd(first).unwrap_or((2000, 1, 1));
    let next = if m == 12 { format!("{:04}-01-01", y + 1) } else { format!("{y:04}-{:02}-01", m + 1) };
    (0..astro::days_between(first, &next))
        .map(|i| astro::add_days(first, i))
        .filter(|d| next_full_moon(f, d).is_some_and(|(_, n)| n == 0))
        .collect()
}

/// Which of the eight phases `p` is in, 0 new moon to 7 waning crescent.
fn phase_index(p: f64) -> usize {
    let day = 1.0 / SYNODIC_DAYS;
    match p.rem_euclid(1.0) {
        p if p < day || p > 1.0 - day => 0,
        p if (p - 0.25).abs() < day => 2,
        p if (p - 0.5).abs() < day => 4,
        p if (p - 0.75).abs() < day => 6,
        p if p < 0.25 => 1,
        p if p < 0.5 => 3,
        p if p < 0.75 => 5,
        _ => 7,
    }
}

pub fn phase_name(p: f64) -> String {
    match phase_index(p) {
        0 => gettext("New Moon"),
        1 => gettext("Waxing Crescent"),
        2 => gettext("First Quarter"),
        3 => gettext("Waxing Gibbous"),
        4 => gettext("Full Moon"),
        5 => gettext("Waning Gibbous"),
        6 => gettext("Last Quarter"),
        _ => gettext("Waning Crescent"),
    }
}

/// The line under the UV value: when to use sun protection today, if at all.
pub fn uv_advice(f: &Forecast, start: usize) -> String {
    let h = &f.hourly;
    let today = &f.current.time[..10];
    let rest: Vec<(usize, f64)> = (start..h.time.len())
        .take_while(|&i| h.time[i].starts_with(today))
        .map(|i| (i, h.uv_index[i].unwrap_or(0.0)))
        .collect();
    let high: Vec<usize> = rest.iter().filter(|(_, uv)| uv.round() >= 3.0).map(|(i, _)| *i).collect();
    match (high.first(), high.last()) {
        (Some(&a), Some(&b)) => {
            let end = (h.time[b][11..13].parse::<u32>().unwrap_or(0) + 1) % 24;
            // xgettext:c-format
            i18n_f("Use sun protection %s–%s.", &[&h.time[a][11..16], &format!("{end:02}:00")])
        }
        _ => {
            let max = rest.iter().map(|(_, uv)| *uv).fold(f.current.uv_index.unwrap_or(0.0), f64::max);
            // xgettext:c-format
            i18n_f("%s for the rest of the day.", &[&uv_level(max)])
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Trend {
    Rising,
    Falling,
    Steady,
}

/// How far off the next full moon is: "Today", "1 day", "13 days".
pub fn days_away(n: i64) -> String {
    match n {
        0 => gettext("Today"),
        // xgettext:c-format
        n => ngettext("%s day", "%s days", n as u32),
    }
}

/// Pressure change over three hours: the last three if available, else the next three.
pub fn pressure_trend(f: &Forecast, start: usize) -> Trend {
    let p = &f.hourly.pressure_msl;
    let at = |i: usize| p.get(i).copied().flatten();
    let change = match start.checked_sub(3) {
        Some(past) => at(start).zip(at(past)).map(|(now, then)| now - then),
        None => at(start + 3).zip(at(start)).map(|(later, now)| later - now),
    };
    match change {
        Some(c) if c >= 1.0 => Trend::Rising,
        Some(c) if c <= -1.0 => Trend::Falling,
        _ => Trend::Steady,
    }
}

/// The line under today's precipitation: what tomorrow brings.
pub fn precip_outlook(d: &Daily) -> String {
    let snow = d.snowfall_sum.get(1).copied().flatten().unwrap_or(0.0);
    let total = d.precipitation_sum.get(1).copied().flatten().unwrap_or(0.0);
    if snow >= 0.5 {
        // xgettext:c-format
        i18n_f("About %s of snow expected tomorrow.", &[&crate::units::snow_text(snow)])
    } else if total >= 0.2 {
        // xgettext:c-format
        i18n_f("%s expected tomorrow.", &[&crate::units::precip_text(total)])
    } else {
        gettext("None expected tomorrow.")
    }
}

/// Hours from the start of `day` ("YYYY-MM-DD") to `t` ("YYYY-MM-DDTHH:MM"), which may fall on
/// the next day, as a sunset after midnight does.
pub fn hours(day: &str, t: &str) -> Option<f64> {
    let h: f64 = t.get(11..13)?.parse().ok()?;
    let m: f64 = t.get(14..16)?.parse().ok()?;
    let offset = match t.get(..10)?.cmp(day) {
        std::cmp::Ordering::Less => -24.0,
        std::cmp::Ordering::Equal => 0.0,
        std::cmp::Ordering::Greater => 24.0,
    };
    Some(offset + h + m / 60.0)
}

/// Glyph for the moon phase `p`.
pub fn moon_glyph(p: f64) -> &'static str {
    const GLYPHS: [&str; 8] = [
        "moon-new", "moon-waxing-crescent", "moon-first-quarter", "moon-waxing-gibbous",
        "moon-full", "moon-waning-gibbous", "moon-last-quarter", "moon-waning-crescent",
    ];
    GLYPHS[phase_index(p)]
}

pub enum SunArc {
    /// Sunrise, sunset and now, in hours since local midnight.
    Normal { rise: f64, set: f64, now: f64 },
    /// The sun stays up (true) or down (false) all day.
    Polar(bool),
}

/// Open-Meteo marks polar night with sunrise equal to sunset, and midnight sun with sunset at
/// midnight a day after sunrise.
pub fn sun_arc(f: &Forecast) -> Option<SunArc> {
    let d = &f.daily;
    let day = d.time.first()?;
    let (rise, set) = (hours(day, d.sunrise.first()?)?, hours(day, d.sunset.first()?)?);
    match set - rise {
        len if len <= 0.0 => Some(SunArc::Polar(false)),
        len if len >= 23.99 => Some(SunArc::Polar(true)),
        _ => Some(SunArc::Normal { rise, set, now: hours(day, &f.current.time)? }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Forecast {
        Forecast::from_json(include_str!("../tests/fixtures/forecast.json")).unwrap()
    }

    #[test]
    fn moon_matches_reference_day() {
        // Riga, 2026-12-11: macOS showed waxing crescent, 6% lit, full moon in 13 days, moonset 17:14.
        let mut f = fixture();
        f.daily.moon_phase[0] = Some(0.072);
        f.daily.moonset[0] = Some("2026-12-11T17:15".into());
        f.daily.moonrise[1] = Some("2026-12-12T11:40".into());
        f.current.time = "2026-12-11T16:00".into();
        let m = moon(&f).unwrap();
        assert_eq!(m.name, "Waxing Crescent");
        assert!((m.illumination - 0.06).abs() < 0.015, "{}", m.illumination);
        assert_eq!(m.days_to_full, 13);
        assert_eq!(m.next_event, Some(("Moonset".to_string(), "17:15".to_string())));
    }

    #[test]
    fn next_full_moon_matches_reference() {
        let f = fixture();
        // Riga, 2026-12-11 (phase 0.072): macOS said the full moon is 13 days away.
        assert_eq!(next_full_moon(&f, &f.daily.time[0]), Some(("2026-12-24".to_string(), 13)));
        assert_eq!(next_full_moon(&f, "2026-12-24"), Some(("2026-12-24".to_string(), 0)));
        assert_eq!(full_moons_in(&f, "2026-12-01"), vec!["2026-12-24".to_string()]);
        assert!(phase_on(&f, "2027-02-01").is_some());
    }

    #[test]
    fn calendar_marks_a_full_moon_after_one_on_the_last_day_of_the_month_before() {
        let mut f = fixture();
        // Phase only from extrapolation, set so a full moon falls on 31 December.
        f.daily.moon_phase.iter_mut().for_each(|p| *p = None);
        f.daily.moon_phase[0] = Some((0.5 - astro::days_between(&f.daily.time[0], "2026-12-31") as f64 / astro::SYNODIC).rem_euclid(1.0));
        // A month with two full moons: 1 and 31 December.
        assert_eq!(full_moons_in(&f, "2026-12-01"), vec!["2026-12-01".to_string(), "2026-12-31".to_string()]);
        let jan = full_moons_in(&f, "2027-01-01");
        assert_eq!(jan.len(), 1, "{jan:?}");
        assert!(jan[0].starts_with("2027-01-"), "{jan:?}");
        f.daily.moon_phase[0] = None;
        assert_eq!(next_full_moon(&f, &f.daily.time[0].clone()), None);
    }

    #[test]
    fn moon_handles_missing_times_and_phase() {
        let mut f = fixture();
        f.daily.moonrise.iter_mut().for_each(|t| *t = None);
        f.daily.moonset.iter_mut().for_each(|t| *t = None);
        assert!(moon(&f).unwrap().next_event.is_none());
        f.daily.moon_phase[0] = None;
        assert!(moon(&f).is_none());
    }

    #[test]
    fn phase_names() {
        assert_eq!(phase_name(0.0), "New Moon");
        assert_eq!(phase_name(0.99), "New Moon");
        assert_eq!(phase_name(0.5), "Full Moon");
        assert_eq!(phase_name(0.6), "Waning Gibbous");
        assert_eq!(phase_name(0.9), "Waning Crescent");
    }

    #[test]
    fn uv_advice_names_protection_window() {
        let mut f = fixture();
        let start = 0;
        f.current.time = format!("{}T00:00", &f.hourly.time[0][..10]);
        for (i, uv) in f.hourly.uv_index.iter_mut().enumerate() {
            *uv = Some(if (11..=14).contains(&i) { 5.0 } else { 1.0 });
        }
        assert_eq!(uv_advice(&f, start), "Use sun protection 11:00–15:00.");
        f.hourly.uv_index.iter_mut().for_each(|uv| *uv = Some(0.0));
        assert_eq!(uv_advice(&f, start), "Low for the rest of the day.");
    }

    #[test]
    fn pressure_trend_near_midnight_looks_ahead() {
        let mut f = fixture();
        f.hourly.pressure_msl.iter_mut().enumerate().for_each(|(i, p)| *p = Some(1000.0 + i as f64));
        assert_eq!(pressure_trend(&f, 0), Trend::Rising);
        assert_eq!(pressure_trend(&f, 10), Trend::Rising);
        f.hourly.pressure_msl.iter_mut().for_each(|p| *p = Some(1000.0));
        assert_eq!(pressure_trend(&f, 10), Trend::Steady);
        f.hourly.pressure_msl[10] = None;
        assert_eq!(pressure_trend(&f, 10), Trend::Steady);
    }

    #[test]
    fn precipitation_outlook() {
        let mut f = fixture();
        f.daily.snowfall_sum[1] = Some(3.4);
        assert_eq!(precip_outlook(&f.daily), "About 3 cm of snow expected tomorrow.");
        f.daily.snowfall_sum[1] = Some(0.0);
        f.daily.precipitation_sum[1] = Some(2.06);
        assert_eq!(precip_outlook(&f.daily), "2.1 mm expected tomorrow.");
        f.daily.precipitation_sum[1] = Some(0.0);
        assert_eq!(precip_outlook(&f.daily), "None expected tomorrow.");
    }

    #[test]
    fn sun_arc_polar_and_normal() {
        let mut f = fixture();
        assert!(matches!(sun_arc(&f), Some(SunArc::Normal { .. })));
        // Tromsø in December: polar night.
        f.daily.time[0] = "2026-12-11".into();
        f.daily.sunrise[0] = "2026-12-11T00:00".into();
        f.daily.sunset[0] = "2026-12-11T00:00".into();
        assert!(matches!(sun_arc(&f), Some(SunArc::Polar(false))));
        // Tromsø in June: midnight sun, sunset reported at the next midnight.
        f.daily.sunset[0] = "2026-12-12T00:00".into();
        assert!(matches!(sun_arc(&f), Some(SunArc::Polar(true))));
        // Reykjavik in June: sunset just after midnight.
        f.daily.sunrise[0] = "2026-12-11T02:57".into();
        f.daily.sunset[0] = "2026-12-12T00:01".into();
        f.current.time = "2026-12-11T23:30".into();
        match sun_arc(&f) {
            Some(SunArc::Normal { rise, set, now }) => {
                assert!((rise - 2.95).abs() < 0.01 && (set - 24.0167).abs() < 0.01 && now < set);
            }
            _ => panic!("expected a normal day"),
        }
        assert_eq!(hours("2026-12-11", "2026-12-11T08:30"), Some(8.5));
    }

    #[test]
    fn every_glyph_exists() {
        for p in [0.0, 0.1, 0.25, 0.4, 0.5, 0.6, 0.75, 0.9] {
            let g = moon_glyph(p);
            assert!(crate::icons::mono_bytes(g).is_some(), "{g}");
        }
        for g in ["wind", "sunrise", "sunset", "uv-index", "thermometer", "thermometer-warmer", "raindrop", "mist", "humidity", "barometer"] {
            assert!(crate::icons::mono_bytes(g).is_some(), "{g}");
        }
    }
}
