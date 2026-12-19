//! The weather pane: a compact card grid in the style of macOS Weather.
//! One set of cards, two layouts: wide (6 grid units) and narrow (2 columns).

use crate::api::{Forecast, Place};
use crate::climate::Climate;
use crate::days::{self, Col, Metric};
use crate::detail::Details;
use crate::details::{self, SunArc, Trend};
use crate::glide::Glide;
use crate::hero::Hero;
use crate::i18n::{gettext, gettext_q, i18n_f};
use crate::sky::{self, deg, Sky};
use crate::{gauges, icons, units};
use adw::prelude::*;
use gtk::{gdk, glib, pango};
use std::{cell::RefCell, rc::Rc};

/// Pane width at which the six-unit grid fits.
pub const WIDE: &str = "min-width: 900sp";
/// Height of one grid unit (the small square tiles).
const UNIT: i32 = 120;
const GAP: i32 = 14;

/// Slot, column, row, width, height.
type Cell = (&'static str, i32, i32, i32, i32);

const NARROW_CELLS: [Cell; 14] = [
    ("hero", 0, 0, 2, 1),
    ("conditions", 0, 1, 2, 1),
    ("daily", 0, 2, 2, 1),
    ("wind", 0, 3, 2, 1),
    ("moon", 0, 4, 2, 1),
    ("sun", 0, 5, 1, 1),
    ("uv", 1, 5, 1, 1),
    ("feels", 0, 6, 1, 1),
    ("averages", 1, 6, 1, 1),
    ("precip", 0, 7, 1, 1),
    ("visibility", 1, 7, 1, 1),
    ("humidity", 0, 8, 1, 1),
    ("pressure", 1, 8, 1, 1),
    ("footer", 0, 9, 2, 1),
];

const WIDE_CELLS: [Cell; 14] = [
    ("hero", 0, 0, 6, 1),
    ("conditions", 0, 1, 6, 1),
    ("wind", 0, 2, 2, 1),
    ("daily", 2, 2, 2, 3),
    ("feels", 4, 2, 1, 1),
    ("averages", 5, 2, 1, 1),
    ("moon", 0, 3, 2, 1),
    ("precip", 4, 3, 1, 1),
    ("visibility", 5, 3, 1, 1),
    ("sun", 0, 4, 1, 1),
    ("uv", 1, 4, 1, 1),
    ("humidity", 4, 4, 1, 1),
    ("pressure", 5, 4, 1, 1),
    ("footer", 0, 5, 6, 1),
];

/// Conditions card tabs: id, icon.
const METRICS: [(&str, &str); 3] = [
    ("temperature", "weather-few-clouds-symbolic"),
    ("precipitation", "weather-showers-symbolic"),
    ("wind", "weather-windy-symbolic"),
];

/// Conditions card tab tooltip.
fn metric_name(id: &str) -> String {
    match id {
        "precipitation" => gettext("Precipitation"),
        "wind" => gettext("Wind"),
        _ => gettext("Temperature"),
    }
}

/// Conditions card subtitle for a tab, in the chosen units.
fn metric_subtitle(id: &str) -> String {
    match id {
        "precipitation" => gettext("Chance of Precipitation (%)"),
        // xgettext:c-format
        "wind" => i18n_f("Wind Speed (%s)", &[units::speed_unit()]),
        // xgettext:c-format
        _ => i18n_f("Temperature (%s)", &[units::temp_unit()]),
    }
}

pub struct WeatherView {
    pub root: gtk::Overlay,
    scroll: gtk::ScrolledWindow,
    hero: Hero,
    layout: adw::MultiLayoutView,
    clamp: adw::Clamp,
    /// The Conditions tab, kept when the forecast refreshes.
    metric: Rc<RefCell<String>>,
    details: Rc<Details>,
    /// The place last shown; a different one closes any open popover.
    shown: RefCell<String>,
}

impl WeatherView {
    pub fn new() -> Self {
        let layout = adw::MultiLayoutView::new();
        layout.add_layout(grid_layout("narrow", &NARROW_CELLS));
        layout.add_layout(grid_layout("wide", &WIDE_CELLS));
        layout.set_layout_name("narrow");
        // The hero, the first cell, is pinned over the pane; its slot only keeps the room for it.
        let room = vbox(0);
        layout.set_child("hero", &room);
        for (slot, ..) in &NARROW_CELLS[1..] {
            layout.set_child(slot, &Glide::new());
        }

        let links = ["<a href=\"https://open-meteo.com/\">Open-Meteo.com</a>", "<a href=\"https://meteocons.com/\">Meteocons</a>"];
        // xgettext:c-format
        let footer = label(&i18n_f("Weather data by %s · Icons by %s", &links), &["footer"]);
        footer.set_use_markup(true);
        footer.set_wrap(true);
        footer.set_justify(gtk::Justification::Center);
        put(&layout, "footer", &footer);

        let clamp = adw::Clamp::builder().maximum_size(520).child(&layout).build();
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&clamp)
            .build();
        let hero = Hero::new();
        hero.set_valign(gtk::Align::Start);
        hero.set_can_target(false);
        // The page starts under the compact title and scrolls the rest of the text's room.
        hero.connect_metrics(glib::clone!(#[weak] room, #[weak] scroll, move |range, compact| {
            room.set_height_request(range);
            scroll.set_margin_top(compact);
        }));
        scroll.vadjustment().connect_value_changed(glib::clone!(#[weak] hero, move |page| hero.set_scroll(page.value())));
        scroll.add_css_class("cards");
        let root = gtk::Overlay::builder().child(&scroll).build();
        root.add_overlay(&hero);
        // The compact title is above the scroller: the wheel scrolls the page there too.
        forward_vertical_scroll(&root, scroll.vadjustment(), gtk::PropagationPhase::Bubble);
        // Popovers hang off the scroller, which outlives the cards they point at.
        let details = Details::new(&scroll);
        let d = Rc::downgrade(&details);
        layout.connect_layout_name_notify(move |layout| {
            if let Some(d) = d.upgrade() {
                d.close();
            }
            for (slot, ..) in &NARROW_CELLS[1..] {
                if let Some(cell) = layout.child(slot).and_downcast::<Glide>() {
                    cell.glide();
                }
            }
        });
        WeatherView {
            root,
            scroll,
            hero,
            layout,
            clamp,
            metric: Rc::new(RefCell::new(METRICS[0].0.into())),
            details,
            shown: RefCell::default(),
        }
    }

    /// Breakpoint for the pane's own width (the sidebar takes part of the window).
    pub fn wide_breakpoint(&self) -> adw::Breakpoint {
        let bp = adw::Breakpoint::new(adw::BreakpointCondition::parse(WIDE).unwrap());
        bp.add_setter(&self.layout, "layout-name", Some(&"wide".to_value()));
        bp.add_setter(&self.clamp, "maximum-size", Some(&960.to_value()));
        bp
    }

    pub fn close_details(&self) {
        self.details.close();
    }

    /// `climate` is the last ten years around today, once the archive has loaded.
    pub fn show(&self, place: &Place, rc: &Rc<Forecast>, climate: Option<Rc<Climate>>) {
        let key = format!("{} {} {}", place.name, place.latitude, place.longitude);
        if self.shown.replace(key.clone()) != key {
            self.details.close();
        }
        let f: &Forecast = rc;
        let start = sky::hourly_start(f);
        let l = &self.layout;
        let d = &self.details;
        self.hero.set(place, f);
        // The 10-day list follows the Conditions tab, now and whenever the tab changes.
        let rebuild_daily: Rc<dyn Fn(&str)> = {
            let (layout, d, rc) = (l.downgrade(), d.clone(), rc.clone());
            Rc::new(move |mode: &str| {
                let Some(layout) = layout.upgrade() else { return };
                let (card, rows) = daily(&rc, mode);
                d.attach_rows(&card, &rc, rows);
                put(&layout, "daily", &card);
            })
        };
        let cond = conditions(f, start, &self.scroll.vadjustment(), &self.metric, rebuild_daily.clone());
        d.attach(&cond, rc, Metric::Conditions, false, None);
        put(l, "conditions", &cond);
        rebuild_daily(&self.metric.borrow());
        let avg = averages(f, climate.as_deref());
        d.attach(&avg, rc, Metric::Averages, false, climate);
        put(l, "averages", &avg);
        for (slot, card, metric, feels) in [
            ("moon", moon(f), Metric::Moon, false),
            ("sun", sun(f), Metric::Sun, false),
            ("wind", wind(f), Metric::Wind, false),
            ("uv", uv(f, start), Metric::Uv, false),
            ("feels", feels(f), Metric::Conditions, true),
            ("precip", precip_tile(f), Metric::Precipitation, false),
            ("visibility", visibility(f), Metric::Visibility, false),
            ("humidity", humidity(f), Metric::Humidity, false),
            ("pressure", pressure(f, start), Metric::Pressure, false),
        ] {
            d.attach(&card, rc, metric, feels, None);
            put(l, slot, &card);
        }
    }
}

/// Put a card in its slot's glide cell.
fn put(layout: &adw::MultiLayoutView, slot: &str, card: &impl IsA<gtk::Widget>) {
    if let Some(cell) = layout.child(slot).and_downcast::<Glide>() {
        cell.set_child(card);
    }
}

fn grid_layout(name: &str, cells: &[Cell]) -> adw::Layout {
    let g = gtk::Grid::builder()
        .column_spacing(GAP)
        .row_spacing(GAP)
        .column_homogeneous(true)
        .margin_start(16)
        .margin_end(16)
        .margin_bottom(24)
        .valign(gtk::Align::Start)
        .build();
    // Cards expand inside their cells; that must not spread to the page in tall windows.
    g.set_vexpand(false);
    for &(id, x, y, w, h) in cells {
        g.attach(&adw::LayoutSlot::new(id), x, y, w, h);
    }
    let l = adw::Layout::new(&g);
    l.set_name(Some(name));
    l
}

fn conditions(
    f: &Forecast,
    start: usize,
    page: &gtk::Adjustment,
    metric: &Rc<RefCell<String>>,
    on_change: Rc<dyn Fn(&str)>,
) -> gtk::Box {
    let title = label(&gettext("Conditions"), &["cond-title"]);
    title.set_xalign(0.0);
    let sub = label("", &["cond-sub"]);
    sub.set_xalign(0.0);
    let titles = vbox(0);
    titles.set_hexpand(true);
    titles.append(&title);
    titles.append(&sub);

    let group = adw::ToggleGroup::new();
    group.add_css_class("round");
    group.set_valign(gtk::Align::Center);
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    for (id, icon_name) in METRICS {
        group.add(adw::Toggle::builder().name(id).icon_name(icon_name).tooltip(metric_name(id)).build());
        stack.add_named(&strip(f, start, id, page), Some(id));
    }
    let select = {
        let (stack, sub) = (stack.clone(), sub.clone());
        move |id: &str| {
            stack.set_visible_child_name(id);
            sub.set_text(&metric_subtitle(id));
        }
    };
    select(&metric.borrow());
    group.set_active_name(Some(&metric.borrow()));
    group.connect_active_name_notify(glib::clone!(#[strong] metric, move |g| {
        if let Some(id) = g.active_name() {
            *metric.borrow_mut() = id.to_string();
            select(&id);
            on_change(&id);
        }
    }));

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&titles);
    head.append(&group);
    card(&head, &stack, true)
}

/// One row of hourly values for a Conditions tab.
fn strip(f: &Forecast, start: usize, metric: &str, page: &gtk::Adjustment) -> gtk::ScrolledWindow {
    let (c, h) = (&f.current, &f.hourly);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for i in start..(start + 25).min(h.time.len()) {
        let now = i == start;
        let col = vbox(4);
        col.set_width_request(52);
        col.append(&label(&if now { gettext("Now") } else { h.time[i][11..13].to_string() }, &["hour-time"]));
        let (middle, value): (gtk::Widget, gtk::Label) = match metric {
            "wind" => {
                let (speed, dir) = if now {
                    (Some(c.wind_speed_10m), Some(c.wind_direction_10m))
                } else {
                    (h.wind_speed_10m[i], h.wind_direction_10m[i])
                };
                let arrow = gauges::wind_arrow(dir.unwrap_or(0.0), 24);
                arrow.set_halign(gtk::Align::Center);
                arrow.set_margin_top(4);
                arrow.set_margin_bottom(4);
                arrow.set_visible(dir.is_some());
                (arrow.upcast(), label(&speed.map_or("--".into(), |s| format!("{}", units::speed(s).round() as i64)), &["hour-val"]))
            }
            _ => {
                let (code, day) = if now { (c.weather_code, c.is_day == 1) } else { (h.weather_code[i], h.is_day[i] == 1) };
                let value = if metric == "precipitation" {
                    label(&format!("{}%", h.precipitation_probability[i].unwrap_or(0)), &["hour-val", "precip-val"])
                } else {
                    label(&deg(if now { c.temperature_2m } else { h.temperature_2m[i] }), &["hour-val"])
                };
                (icon(Sky::from_wmo(code).icon(day), 34).upcast(), value)
            }
        };
        col.append(&middle);
        col.append(&value);
        row.append(&col);
    }
    let sw = gtk::ScrolledWindow::builder()
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&row)
        .build();
    forward_vertical_scroll(&sw, page.clone(), gtk::PropagationPhase::Capture);
    sw
}

/// Let the mouse wheel scroll the page while over a horizontal strip; Shift+wheel scrolls the strip.
/// In the bubble phase it only gets what the widgets under the pointer left unused.
fn forward_vertical_scroll(from: &impl IsA<gtk::Widget>, page: gtk::Adjustment, phase: gtk::PropagationPhase) {
    let ctrl = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    ctrl.set_propagation_phase(phase);
    ctrl.connect_scroll(move |ctrl, dx, dy| {
        let shift = ctrl.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
        if shift || dy.abs() <= dx.abs() {
            return glib::Propagation::Proceed;
        }
        let step = match ctrl.unit() {
            gdk::ScrollUnit::Wheel => page.page_size().powf(2.0 / 3.0),
            _ => 1.0,
        };
        page.set_value(page.value() + dy * step);
        glib::Propagation::Stop
    });
    from.add_controller(ctrl);
}

/// The 10-day card in the Conditions tab's mode, and each row's day label with its date for
/// click targets. Rows keep one height in every mode.
fn daily(f: &Forecast, mode: &str) -> (gtk::Box, Vec<(gtk::Widget, String)>) {
    let d = &f.daily;
    let fold = |v: &[f64], init: f64, pick: fn(f64, f64) -> f64| v.iter().copied().fold(init, pick);
    let lo = fold(&d.temperature_2m_min, f.current.temperature_2m, f64::min);
    let hi = fold(&d.temperature_2m_max, f.current.temperature_2m, f64::max);

    let precip_max = days::range(f, Col::Precip).map_or(1.0, |r| r.1.max(1.0));
    let wind_max = days::range(f, Col::Wind).map_or(10.0, |r| r.1.max(10.0));
    let grid = gtk::Grid::builder().column_spacing(8).build();
    let mut rows = vec![];
    for i in 0..d.time.len() {
        let row = i as i32 * 2;
        if i > 0 {
            grid.attach(&separator(), 0, row - 1, 5, 1);
        }
        let name = label(&day_name(&d.time[i], i), &["day-name"]);
        name.set_xalign(0.0);
        name.set_width_chars(5);
        name.set_height_request(44);
        rows.push((name.clone().upcast(), d.time[i].clone()));
        grid.attach(&name, 0, row, 1, 1);
        let date = &d.time[i];
        let right = |text: &str, chars: i32, classes: &[&str]| {
            let l = label(text, classes);
            l.set_xalign(1.0);
            l.set_width_chars(chars);
            l
        };
        match mode {
            "precipitation" => {
                let hourly: Vec<f64> = days::day_points(f, date, Col::Precip).iter().map(|p| p.1.unwrap_or(0.0)).collect();
                grid.attach(&gauges::mini_bars(hourly, precip_max), 1, row, 2, 1);
                let total = days::day_stats(f, date, Col::Precip).map_or("--".into(), |s| days::mm(s.sum));
                grid.attach(&right(&total, 6, &["day-high"]), 3, row, 1, 1);
                let chance = d.precipitation_probability_max[i].map_or("--".into(), |p| format!("{p}%"));
                grid.attach(&right(&chance, 4, &["day-high", "precip-val"]), 4, row, 1, 1);
                continue;
            }
            "wind" => {
                let hourly: Vec<Option<f64>> = days::day_points(f, date, Col::Wind).iter().map(|p| p.1).collect();
                grid.attach(&gauges::mini_line(hourly, wind_max), 1, row, 2, 1);
                let range = days::day_stats(f, date, Col::Wind).map_or("--".into(), |s| format!("{}–{}", units::speed(s.min).round() as i64, units::speed_text(s.max)));
                grid.attach(&right(&range, 10, &["day-high"]), 3, row, 2, 1);
                continue;
            }
            _ => {}
        }
        let ic = vbox(0);
        ic.set_valign(gtk::Align::Center);
        ic.append(&icon(Sky::from_wmo(d.weather_code[i]).icon(true), 28));
        if let Some(p) = d.precipitation_probability_max[i].filter(|&p| p >= 20) {
            ic.append(&label(&format!("{p}%"), &["precip"]));
        }
        let low = label(&deg(d.temperature_2m_min[i]), &["day-low"]);
        let high = label(&deg(d.temperature_2m_max[i]), &["day-high"]);
        for l in [&low, &high] {
            l.set_xalign(1.0);
            l.set_width_chars(3);
        }
        let now = (i == 0).then_some(f.current.temperature_2m);
        grid.attach(&ic, 1, row, 1, 1);
        grid.attach(&low, 2, row, 1, 1);
        grid.attach(&gauges::range_bar(lo, hi, d.temperature_2m_min[i], d.temperature_2m_max[i], now), 3, row, 1, 1);
        grid.attach(&high, 4, row, 1, 1);
    }
    grid.set_valign(gtk::Align::Center);
    grid.set_vexpand(true);
    let b = vbox(0);
    b.add_css_class("glass");
    b.append(&grid);
    (b, rows)
}

fn wind(f: &Forecast) -> gtk::Box {
    let c = &f.current;
    let rows = rows(&[
        (&gettext("Wind"), units::speed_text(c.wind_speed_10m)),
        (&gettext("Gusts"), units::speed_text(c.wind_gusts_10m)),
        (&gettext("Direction"), format!("{}° {}", c.wind_direction_10m.round() as i64, sky::compass(c.wind_direction_10m))),
    ]);
    let dial = gtk::Overlay::builder().child(&gauges::compass(c.wind_direction_10m, 104)).valign(gtk::Align::Center).build();
    for (text, h, v) in [(gettext("N"), gtk::Align::Center, gtk::Align::Start), (gettext("S"), gtk::Align::Center, gtk::Align::End), (gettext("E"), gtk::Align::End, gtk::Align::Center), (gettext("W"), gtk::Align::Start, gtk::Align::Center)] {
        let l = label(&text, &["dial-small"]);
        l.set_halign(h);
        l.set_valign(v);
        l.set_margin_top(0);
        l.set_margin_bottom(0);
        l.set_margin_start(2);
        l.set_margin_end(2);
        dial.add_overlay(&l);
    }
    let centre = vbox(0);
    centre.set_halign(gtk::Align::Center);
    centre.set_valign(gtk::Align::Center);
    centre.append(&label(&format!("{}", units::speed(c.wind_speed_10m).round() as i64), &["dial-value"]));
    centre.append(&label(units::speed_unit(), &["dial-small"]));
    dial.add_overlay(&centre);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    body.append(&rows);
    body.append(&dial);
    tile("wind", &gettext("Wind"), &body)
}

fn moon(f: &Forecast) -> gtk::Box {
    let Some(m) = details::moon(f) else {
        return tile("moon-new", &gettext("Moon"), &desc(&gettext("No moon data for this place.")));
    };
    let (illumination, next_full) = (gettext("Illumination"), gettext("Next Full Moon"));
    let mut list = vec![(illumination.as_str(), format!("{}%", (m.illumination * 100.0).round() as i64))];
    if let Some((event, time)) = &m.next_event {
        list.push((event, time.clone()));
    }
    list.push((&next_full, details::days_away(m.days_to_full)));
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    body.append(&rows(&list));
    let disc = gauges::moon_disc(m.phase, 74, f.latitude < 0.0);
    disc.set_valign(gtk::Align::Center);
    body.append(&disc);
    tile(details::moon_glyph(m.phase), &m.name, &body)
}

fn sun(f: &Forecast) -> gtk::Box {
    let d = &f.daily;
    let hm = |s: &str| s.get(11..16).unwrap_or("--:--").to_string();
    match details::sun_arc(f) {
        Some(SunArc::Normal { rise, set, now }) => {
            let next_day = |v: &Vec<String>| v.get(1).map_or("--:--".into(), |s| hm(s));
            // xgettext:c-format
            let sunset = |t: String| i18n_f("Sunset: %s", &[&t]);
            // xgettext:c-format
            let sunrise = |t: String| i18n_f("Sunrise: %s", &[&t]);
            let (glyph, name, value, other) = if now < rise {
                ("sunrise", gettext("Sunrise"), hm(&d.sunrise[0]), sunset(hm(&d.sunset[0])))
            } else if now < set {
                ("sunset", gettext("Sunset"), hm(&d.sunset[0]), sunrise(next_day(&d.sunrise)))
            } else {
                ("sunrise", gettext("Sunrise"), next_day(&d.sunrise), sunset(next_day(&d.sunset)))
            };
            let body = vbox(2);
            body.append(&value_label(&value));
            body.append(&gauges::sun_arc(rise, set, now));
            body.append(&desc(&other));
            tile(glyph, &name, &body)
        }
        Some(SunArc::Polar(up)) => {
            let body = vbox(2);
            body.append(&sub_label(&if up { gettext("Midnight Sun") } else { gettext("Polar Night") }));
            body.append(&desc(&if up { gettext("The sun stays up all day.") } else { gettext("The sun stays below the horizon today.") }));
            tile(if up { "sunrise" } else { "sunset" }, &gettext("Sun"), &body)
        }
        None => tile("sunrise", &gettext("Sun"), &desc(&gettext("No sun times for this place."))),
    }
}

fn uv(f: &Forecast, start: usize) -> gtk::Box {
    let uv = f.current.uv_index.unwrap_or(0.0);
    let body = vbox(2);
    body.append(&value_label(&format!("{}", uv.round() as i64)));
    body.append(&sub_label(&sky::uv_level(uv)));
    let bar = gauges::uv_bar(uv);
    bar.set_margin_top(4);
    body.append(&bar);
    body.append(&desc(&details::uv_advice(f, start)));
    tile("uv-index", &gettext("UV Index"), &body)
}

fn feels(f: &Forecast) -> gtk::Box {
    let c = &f.current;
    simple_tile("thermometer", &gettext("Feels Like"), &deg(c.apparent_temperature), None, &sky::feels_like_text(c.temperature_2m, c.apparent_temperature))
}

fn averages(f: &Forecast, climate: Option<&Climate>) -> gtk::Box {
    let today = f.daily.temperature_2m_max[0];
    let Some(avg) = climate.map(|c| c.avg_high) else {
        return simple_tile("thermometer-warmer", &gettext("Averages"), "--", None, &gettext("No average available yet."));
    };
    let diff = units::temp_delta(today - avg).round() as i64;
    let value = if diff > 0 { format!("+{diff}°") } else { format!("{diff}°") };
    let body = vbox(2);
    body.append(&value_label(&value));
    body.append(&desc(&gettext("from average daily high")));
    // xgettext:c-format
    let high = |t: f64| i18n_f("H:%s", &[&deg(t)]);
    let table = rows_small(&[(&gettext("Today"), high(today)), (&gettext("Average"), high(avg))]);
    table.set_vexpand(true);
    table.set_valign(gtk::Align::End);
    body.append(&table);
    tile("thermometer-warmer", &gettext("Averages"), &body)
}

fn precip_tile(f: &Forecast) -> gtk::Box {
    let mm = f.daily.precipitation_sum[0].unwrap_or(0.0);
    let value = units::precip_text(mm);
    simple_tile("raindrop", &gettext("Precipitation"), &value, Some(&gettext("Today")), &details::precip_outlook(&f.daily))
}

fn visibility(f: &Forecast) -> gtk::Box {
    let vis = f.current.visibility.unwrap_or(0.0);
    let km = units::distance_text(vis / 1000.0);
    simple_tile("mist", &gettext("Visibility"), &km, None, &sky::visibility_text(vis))
}

fn humidity(f: &Forecast) -> gtk::Box {
    let c = &f.current;
    // xgettext:c-format
    let text = i18n_f("The dew point is %s right now.", &[&deg(c.dew_point_2m)]);
    simple_tile("humidity", &gettext("Humidity"), &format!("{}%", c.relative_humidity_2m.round() as i64), None, &text)
}

fn pressure(f: &Forecast, start: usize) -> gtk::Box {
    let hpa = f.current.pressure_msl;
    let dial = gtk::Overlay::builder()
        .child(&gauges::pressure_dial(hpa, 88))
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .vexpand(true)
        .build();
    let centre = vbox(0);
    centre.set_halign(gtk::Align::Center);
    centre.set_valign(gtk::Align::Center);
    let arrow = match details::pressure_trend(f, start) {
        Trend::Rising => "↑",
        Trend::Falling => "↓",
        Trend::Steady => "=",
    };
    centre.append(&label(arrow, &["dial-small"]));
    centre.append(&label(&units::pressure_number(hpa), &["dial-value"]));
    centre.append(&label(units::pressure_unit(), &["dial-small"]));
    dial.add_overlay(&centre);
    for (text, h) in [(gettext("Low"), gtk::Align::Start), (gettext("High"), gtk::Align::End)] {
        let l = label(&text, &["dial-small"]);
        l.set_halign(h);
        l.set_valign(gtk::Align::End);
        dial.add_overlay(&l);
    }
    tile("barometer", &gettext("Pressure"), &dial)
}

/// A tile with a value, optional second line, and a description at the bottom.
fn simple_tile(glyph: &str, name: &str, value: &str, sub: Option<&str>, text: &str) -> gtk::Box {
    let body = vbox(2);
    body.append(&value_label(value));
    if let Some(s) = sub {
        body.append(&sub_label(s));
    }
    let d = desc(text);
    d.set_vexpand(true);
    d.set_valign(gtk::Align::End);
    body.append(&d);
    tile(glyph, name, &body)
}

/// Card with a small white glyph and uppercase title, at least one grid unit tall.
fn tile(glyph: &str, name: &str, body: &impl IsA<gtk::Widget>) -> gtk::Box {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let img = gtk::Image::from_paintable(Some(&icons::mono(glyph)));
    img.set_pixel_size(20);
    img.add_css_class("card-glyph");
    head.append(&img);
    let t = label(&name.to_uppercase(), &["card-title"]);
    t.set_xalign(0.0);
    t.set_ellipsize(pango::EllipsizeMode::End);
    head.append(&t);
    let c = card(&head, body, false);
    c.set_height_request(UNIT);
    body.as_ref().set_vexpand(true);
    c
}

fn card(head: &impl IsA<gtk::Widget>, body: &impl IsA<gtk::Widget>, rule: bool) -> gtk::Box {
    let b = vbox(4);
    b.add_css_class("glass");
    b.append(head);
    if rule {
        b.append(&separator());
    }
    b.append(body);
    b
}

/// Label-and-value rows with rules between them, as in the wind and moon cards.
fn rows(items: &[(&str, String)]) -> gtk::Box {
    let b = vbox(0);
    b.set_hexpand(true);
    b.set_valign(gtk::Align::Center);
    for (i, (name, value)) in items.iter().enumerate() {
        if i > 0 {
            b.append(&separator());
        }
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let n = label(name, &["row-name"]);
        n.set_xalign(0.0);
        n.set_hexpand(true);
        r.append(&n);
        r.append(&label(value, &["row-val"]));
        b.append(&r);
    }
    b
}

fn rows_small(items: &[(&str, String)]) -> gtk::Box {
    let b = vbox(0);
    for (name, value) in items {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let n = label(name, &["tile-desc", "dim"]);
        n.set_xalign(0.0);
        n.set_hexpand(true);
        r.append(&n);
        r.append(&label(value, &["tile-desc"]));
        b.append(&r);
    }
    b
}

fn value_label(text: &str) -> gtk::Label {
    let l = label(text, &["tile-value"]);
    l.set_xalign(0.0);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l
}

fn sub_label(text: &str) -> gtk::Label {
    let l = label(text, &["tile-sub"]);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l
}

fn desc(text: &str) -> gtk::Label {
    let l = label(text, &["tile-desc"]);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(pango::WrapMode::WordChar);
    l
}

fn separator() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.add_css_class("glass-sep");
    s
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    for c in classes {
        l.add_css_class(c);
    }
    l
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn pill(text: &str, suggested: bool) -> gtk::Button {
    let b = gtk::Button::builder().label(text).halign(gtk::Align::Center).build();
    b.add_css_class("pill");
    if suggested {
        b.add_css_class("suggested-action");
    }
    b
}

fn icon(name: &str, size: i32) -> gtk::Image {
    let img = gtk::Image::from_paintable(Some(&icons::texture(name)));
    img.set_pixel_size(size);
    img
}

fn day_name(date: &str, index: usize) -> String {
    if index == 0 {
        return gettext("Today");
    }
    let part = |r: std::ops::Range<usize>| date.get(r).and_then(|s| s.parse().ok()).unwrap_or(1);
    glib::DateTime::from_utc(part(0..4), part(5..7), part(8..10), 0, 0, 0.0)
        .map(|dt| match dt.day_of_week() {
            // TRANSLATORS: short weekday names
            1 => gettext("Mon"),
            2 => gettext("Tue"),
            3 => gettext("Wed"),
            4 => gettext("Thu"),
            5 => gettext("Fri"),
            6 => gettext("Sat"),
            _ => gettext_q("weekday|Sun"),
        })
        .unwrap_or_default()
}
