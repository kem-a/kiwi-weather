//! Detail popovers for the cards, in the style of macOS Weather.
//! One popover, owned by the weather view and parented to a widget that outlives the cards,
//! is pointed at whichever card was clicked.

use crate::api::Forecast;
use crate::astro::{self, CIVIL};
use crate::chart::{self, Chart, Kind, Rgb, Series};
use crate::climate::Climate;
use crate::days::{self, Col, Metric};
use crate::details::{self, hours, SunArc};
use crate::i18n::{gettext, gettext_q, i18n_f};
use crate::sky::{deg, Sky};
use crate::{gauges, icons, units};
use crate::view::{label, vbox};
use adw::prelude::*;
use gtk::{gdk, glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub struct Details {
    popover: gtk::Popover,
    parent: gtk::Widget,
    state: RefCell<Option<State>>,
    /// Bumped on every open and close, so a stale pending close does nothing.
    generation: Cell<u32>,
    /// Window-wide dismissal is set up on the first open, once the window exists.
    hooked: Cell<bool>,
}

#[derive(Clone)]
struct State {
    f: Rc<Forecast>,
    metric: Metric,
    date: String,
    feels: bool,
    /// Ten-year figures for the Averages popover, once loaded.
    climate: Option<Rc<Climate>>,
    /// Averages: showing the Precipitation tab.
    precip: bool,
    /// Moon calendar: months away from the selected day's month.
    month: i64,
}

impl State {
    fn new(f: &Rc<Forecast>, metric: Metric, date: String, feels: bool, climate: Option<Rc<Climate>>) -> State {
        State { f: f.clone(), metric, date, feels, climate, precip: false, month: 0 }
    }
}

impl Details {
    pub fn new(parent: &impl IsA<gtk::Widget>) -> Rc<Details> {
        // Autohide would hide the popover before any close animation could run, so `hook`
        // dismisses it instead.
        let popover = gtk::Popover::builder().position(gtk::PositionType::Right).autohide(false).build();
        popover.add_css_class("detail");
        // The "opening" class runs the scale-in animation; removing it on close lets it run again.
        popover.connect_closed(|p| {
            p.remove_css_class("opening");
            p.remove_css_class("closing");
        });
        // Without autohide's grab, scrolls over the popover would reach the view behind it.
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll.connect_scroll(|_, _, _| glib::Propagation::Stop);
        popover.add_controller(scroll);
        popover.set_parent(parent);
        Rc::new(Details {
            popover,
            parent: parent.clone().upcast(),
            state: RefCell::default(),
            generation: Cell::new(0),
            hooked: Cell::new(false),
        })
    }

    /// Play the closing animation, then hide the popover.
    pub fn close(self: &Rc<Self>) {
        if !self.showing() {
            return;
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        if !gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()) {
            self.popover.popdown();
            return;
        }
        self.popover.add_css_class("closing");
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if let Some(me) = me.upgrade() && me.generation.get() == generation {
                me.popover.popdown();
            }
        });
    }

    /// Open and not already closing.
    fn showing(&self) -> bool {
        self.popover.is_visible() && !self.popover.has_css_class("closing")
    }

    /// As autohide did: close on Escape, on a click outside and when the window loses focus,
    /// and block scrolling outside.
    fn hook(self: &Rc<Self>) {
        let Some(win) = self.parent.root().and_downcast::<gtk::Window>() else { return };
        if self.hooked.replace(true) {
            return;
        }
        // Events inside the popover also pass through the window on their way up.
        let outside = |me: &Details, ctrl: &gtk::EventController| {
            me.showing() && ctrl.current_event().and_then(|e| e.surface()) != me.popover.surface()
        };
        let click = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = Rc::downgrade(self);
        click.connect_pressed(move |g, _, _, _| {
            if let Some(me) = me.upgrade() && outside(&me, g.upcast_ref()) {
                me.close();
                g.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        win.add_controller(click);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(self);
        scroll.connect_scroll(move |c, _, _| match me.upgrade() {
            Some(me) if outside(&me, c.upcast_ref()) => glib::Propagation::Stop,
            _ => glib::Propagation::Proceed,
        });
        win.add_controller(scroll);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| match me.upgrade() {
            Some(me) if key == gdk::Key::Escape && me.showing() => {
                me.close();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        win.add_controller(keys);

        let me = Rc::downgrade(self);
        win.connect_is_active_notify(move |w| {
            if let Some(me) = me.upgrade() && !w.is_active() {
                me.close();
            }
        });
    }

    /// Open the popover for `metric` when the card is clicked or activated with Enter.
    pub fn attach(
        self: &Rc<Self>,
        card: &impl IsA<gtk::Widget>,
        f: &Rc<Forecast>,
        metric: Metric,
        feels: bool,
        climate: Option<Rc<Climate>>,
    ) {
        let card = card.as_ref();
        let open = {
            let (me, f) = (Rc::downgrade(self), f.clone());
            move |card: &gtk::Widget| {
                if let Some(me) = me.upgrade() {
                    let date = days::today(&f).to_string();
                    me.open(card, None, State::new(&f, metric, date, feels, climate.clone()));
                }
            }
        };
        clickable(card, {
            let open = open.clone();
            move |card, _y| open(card)
        });
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |ctrl, key, _, _| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space) {
                if let Some(card) = ctrl.widget() {
                    open(&card);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        card.add_controller(keys);
        card.set_focusable(true);
    }

    /// The 10-day card: a click on a row opens Conditions for that row's day.
    pub fn attach_rows(self: &Rc<Self>, card: &impl IsA<gtk::Widget>, f: &Rc<Forecast>, rows: Vec<(gtk::Widget, String)>) {
        let rows: Vec<(glib::WeakRef<gtk::Widget>, String)> = rows.iter().map(|(w, d)| (w.downgrade(), d.clone())).collect();
        let (me, f) = (Rc::downgrade(self), f.clone());
        clickable(card.as_ref(), move |card, y| {
            let Some(me) = me.upgrade() else { return };
            let hit = rows.iter().find_map(|(w, date)| {
                let row = w.upgrade()?;
                let b = row.compute_bounds(card)?;
                (y >= (b.y() - 8.0) as f64 && y <= (b.y() + b.height() + 8.0) as f64).then(|| (row, date.clone()))
            });
            if let Some((row, date)) = hit {
                me.open(card, Some(&row), State::new(&f, Metric::Conditions, date, false, None));
            }
        });
    }

    /// Point at `card` (or at one `row` of it) and show `state`.
    fn open(self: &Rc<Self>, card: &gtk::Widget, row: Option<&gtk::Widget>, state: State) {
        let (Some(cb), rb) = (card.compute_bounds(&self.parent), row.and_then(|r| r.compute_bounds(&self.parent))) else { return };
        let (y, h) = rb.map_or((cb.y(), cb.height()), |r| (r.y() - 6.0, r.height() + 12.0));
        let rect = gdk::Rectangle::new(cb.x() as i32, y as i32, cb.width() as i32, h as i32);
        // Wide cards get the popover below them; the rest beside them.
        let wide = cb.width() > self.parent.width() as f32 * 0.5;
        self.popover.set_position(if wide { gtk::PositionType::Bottom } else { gtk::PositionType::Right });
        self.popover.set_pointing_to(Some(&rect));
        *self.state.borrow_mut() = Some(state);
        self.render();
        // Cancel a close still animating.
        self.generation.set(self.generation.get() + 1);
        self.popover.remove_css_class("closing");
        self.popover.add_css_class("opening");
        self.popover.popup();
        // Autohide moved focus into the popover; keep that for keyboard users.
        self.popover.child_focus(gtk::DirectionType::TabForward);
        self.hook();
    }

    fn update(self: &Rc<Self>, change: impl FnOnce(&mut State)) {
        if let Some(s) = self.state.borrow_mut().as_mut() {
            change(s);
        }
        self.render();
    }

    fn render(self: &Rc<Self>) {
        let Some(s) = self.state.borrow().clone() else { return };
        let body = vbox(8);
        body.set_width_request(340);
        body.add_css_class("detail-body");
        match s.metric {
            Metric::Sun => self.sun_body(&s, &body),
            Metric::Moon => self.moon_body(&s, &body),
            Metric::Averages => self.averages_body(&s, &body),
            _ => self.daily_body(&s, &body),
        }
        // Fit the content; scroll only if it is taller than the screen allows.
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(self.max_height())
            .child(&body)
            .build();
        self.popover.set_child(Some(&scroll));
    }

    /// Tallest the popover content may be: the screen height less room for the top bar,
    /// the arrow and the popover's own padding.
    fn max_height(&self) -> i32 {
        let screen = self
            .parent
            .native()
            .and_then(|n| n.surface())
            .and_then(|s| self.parent.display().monitor_at_surface(&s))
            .map_or(1080, |m| m.geometry().height());
        (screen - 140).max(400)
    }

    /// The shared day-by-day frame: strip, headline, charts, summary and comparison.
    fn daily_body(self: &Rc<Self>, s: &State, body: &gtk::Box) {
        let dates = days::dates(&s.f);
        body.append(&title(s.metric));
        body.append(&self.strip(s, &dates));
        body.append(&self.nav(s, &dates));
        body.append(&separator());
        let (value, sub) = days::headline(&s.f, s.metric, &s.date, s.feels);
        headline(body, &value, &sub);
        for w in self.metric_body(s) {
            body.append(&w);
        }
        let summary = days::summary(&s.f, s.metric, &s.date);
        if !summary.is_empty() {
            body.append(&separator());
            body.append(&section(&gettext("Daily Summary"), &summary));
        }
        if let Some(text) = days::comparison(&s.f, s.metric, &s.date) {
            body.append(&separator());
            body.append(&section(&gettext("Daily Comparison"), &text));
        }
        if s.metric == Metric::Pressure {
            body.append(&separator());
            body.append(&section(
                &gettext("About Pressure"),
                &gettext(
                    "Significant, rapid changes in pressure are used to predict changes in the weather. \
                     A drop may mean rain or snow is coming; rising pressure usually brings settled weather.",
                ),
            ));
        }
    }

    fn sun_body(self: &Rc<Self>, s: &State, body: &gtk::Box) {
        let f = &s.f;
        let d = &f.daily;
        let (lat, lon, off) = (f.latitude, f.longitude, f.utc_offset_seconds as f64 / 60.0);
        let today = d.time[0].clone();
        let hm = |t: &str| t.get(11..16).unwrap_or("--:--").to_string();
        let arc = details::sun_arc(f);
        let (glyph, head, value, sub) = match &arc {
            Some(SunArc::Normal { rise, set, now }) if now < rise => {
                ("sunrise", gettext("Sunrise"), hm(&d.sunrise[0]), gettext("Sunrise today"))
            }
            Some(SunArc::Normal { set, now, .. }) if now < set => ("sunset", gettext("Sunset"), hm(&d.sunset[0]), gettext("Sunset today")),
            Some(SunArc::Normal { .. }) => {
                ("sunrise", gettext("Sunrise"), d.sunrise.get(1).map_or("--:--".into(), |t| hm(t)), gettext("Sunrise tomorrow"))
            }
            Some(SunArc::Polar(true)) => ("sunrise", gettext("Sun"), gettext("Midnight Sun"), gettext("The sun stays up all day.")),
            Some(SunArc::Polar(false)) => {
                ("sunset", gettext("Sun"), gettext("Polar Night"), gettext("The sun stays below the horizon today."))
            }
            None => ("sunrise", gettext("Sun"), "--".into(), gettext("No sun times for this place.")),
        };
        body.append(&title_with(glyph, &head));
        body.append(&separator());
        headline(body, &value, &sub);

        // The sun's height through today, with the night below the horizon shaded.
        let path: Vec<(f64, Option<f64>)> =
            (0..=96).map(|i| (i as f64 / 4.0, Some(astro::sun_elevation(lat, lon, &today, off, i as f64 * 15.0)))).collect();
        let (lo, hi) = path.iter().filter_map(|p| p.1).fold((0.0f64, 0.0f64), |(a, b), v| (a.min(v), b.max(v)));
        let step = if hi - lo > 60.0 { 20.0 } else { 10.0 };
        let y = ((lo / step).floor() * step, ((hi / step).ceil() * step).max(step));
        body.append(&chart::chart(Chart {
            series: vec![Series { points: path, kind: Kind::Line, dashed: false, color: SUN }],
            y,
            ticks: ticks_every(y, step, "°"),
            band: Some((y.0, 0.0)),
            now: now_hour(f, &today),
            hover: Some(degrees),
            height: 150,
            ..Default::default()
        }));

        let polar = matches!(arc, Some(SunArc::Polar(_)) | None);
        let none = || gettext("None");
        let twilight = |rising| astro::sun_event(lat, lon, &today, off, CIVIL, rising).map_or_else(none, clock);
        let daylight = match arc {
            Some(SunArc::Normal { rise, set, .. }) => duration((set - rise) * 60.0),
            Some(SunArc::Polar(true)) => duration(24.0 * 60.0),
            _ => duration(0.0),
        };
        body.append(&rows(&[
            (&gettext("First Light"), twilight(true)),
            (&gettext("Sunrise Today"), if polar { none() } else { hm(&d.sunrise[0]) }),
            (&gettext("Sunset Today"), if polar { none() } else { hm(&d.sunset[0]) }),
            (&gettext("Last Light"), twilight(false)),
            (&gettext("Total Daylight"), daylight),
        ]));

        // Daylight through the year at this latitude.
        let year: i64 = today[..4].parse().unwrap_or(2026);
        let months: Vec<(f64, Option<f64>)> = (1..=12)
            .map(|m| (m as f64 - 0.5, Some(astro::daylight(lat, lon, &format!("{year:04}-{m:02}-15"), off) / 60.0)))
            .collect();
        let ((long_d, long_m), (short_d, short_m)) = astro::extremes(lat, lon, year, off);
        body.append(&separator());
        let head = label(&gettext("Daylight Through the Year"), &["detail-h"]);
        head.set_xalign(0.0);
        body.append(&head);
        body.append(&chart::chart(Chart {
            series: vec![Series { points: months, kind: Kind::Area, dashed: false, color: SUN }],
            x: Some(month_axis()),
            y: (0.0, 24.0),
            ticks: ticks_every((0.0, 24.0), 6.0, "h"),
            hover: Some(|v| duration(v * 60.0)),
            height: 120,
            ..Default::default()
        }));
        // Near the poles the extremes are whole seasons, so name the spans instead.
        let span = |runs: Vec<(String, String)>, up: bool| {
            let sentence = |a: &str, b: &str| match up {
                // xgettext:c-format
                true => i18n_f("The sun doesn't set from about %s to about %s.", &[a, b]),
                // xgettext:c-format
                false => i18n_f("The sun doesn't rise from about %s to about %s.", &[a, b]),
            };
            runs.iter().map(|(a, b)| sentence(&day_month(a), &day_month(b))).collect::<Vec<_>>()
        };
        let up = span(astro::runs(lat, lon, year, off, 1440.0), true);
        let down = span(astro::runs(lat, lon, year, off, 0.0), false);
        let mut text = vec![];
        if up.is_empty() {
            // xgettext:c-format
            text.push(i18n_f("Longest day: %s on %s.", &[&duration(long_m), &day_month(&long_d)]));
        }
        text.extend(up);
        if down.is_empty() {
            // xgettext:c-format
            text.push(i18n_f("Shortest day: %s on %s.", &[&duration(short_m), &day_month(&short_d)]));
        }
        text.extend(down);
        body.append(&small(&text.join(" ")));
    }

    fn moon_body(self: &Rc<Self>, s: &State, body: &gtk::Box) {
        let f = &s.f;
        let dates = f.daily.time.clone();
        let south = f.latitude < 0.0;
        let Some(phase) = details::phase_on(f, &s.date) else {
            body.append(&title_with("moon-new", &gettext("Moon")));
            body.append(&small(&gettext("No moon data for this place.")));
            return;
        };
        let name = details::phase_name(phase);
        body.append(&title_with(details::moon_glyph(phase), &gettext("Moon")));
        body.append(&self.strip(s, &dates));
        body.append(&self.nav(s, &dates));
        body.append(&separator());
        let disc = gauges::moon_disc(phase, 150, south);
        disc.set_halign(gtk::Align::Center);
        body.append(&disc);
        let n = label(&name, &["detail-value"]);
        body.append(&n);
        let when = if s.date == days::today(f) {
            // xgettext:c-format
            i18n_f("%s at %s", &[&long_date(&s.date), &f.current.time[11..16]])
        } else {
            long_date(&s.date)
        };
        let w = label(&when, &["detail-sub"]);
        w.set_margin_top(0);
        body.append(&w);

        let i = dates.iter().position(|d| *d == s.date);
        let time = |col: &Vec<Option<String>>| i.and_then(|i| col[i].clone()).map_or_else(|| gettext("None"), |t| t[11..16].to_string());
        let full_in = details::next_full_moon(f, &s.date).map(|n| n.1);
        let off = f.utc_offset_seconds as f64 / 60.0;
        let minutes = if s.date == days::today(f) { hours(&s.date, &f.current.time).unwrap_or(12.0) * 60.0 } else { 720.0 };
        let km = astro::moon_distance(astro::julian(&s.date, minutes, off));
        body.append(&rows(&[
            (&gettext("Illumination"), format!("{}%", ((1.0 - (std::f64::consts::TAU * phase).cos()) / 2.0 * 100.0).round() as i64)),
            (&gettext("Moonrise"), time(&f.daily.moonrise)),
            (&gettext("Moonset"), time(&f.daily.moonset)),
            (&gettext("Next Full Moon"), full_in.map_or_else(|| gettext("Unknown"), details::days_away)),
            (&gettext("Distance"), format!("{} {}", thousands(units::distance(km).round() as i64), units::distance_unit())),
        ]));
        body.append(&separator());
        body.append(&self.calendar(s));
    }

    /// A month of moon phases, with the full moon marked.
    fn calendar(self: &Rc<Self>, s: &State) -> gtk::Box {
        let f = &s.f;
        let (y, m, _) = astro::ymd(&s.date).unwrap_or((2026, 1, 1));
        let index = y * 12 + (m - 1) + s.month;
        let (y, m) = (index.div_euclid(12), index.rem_euclid(12) + 1);
        let first = format!("{y:04}-{m:02}-01");
        let next_first = if m == 12 { format!("{:04}-01-01", y + 1) } else { format!("{y:04}-{:02}-01", m + 1) };
        let days_in = astro::days_between(&first, &next_first);
        // Full moons in this month, by the same rule as the "Next Full Moon" row.
        let full = details::full_moons_in(f, &first);

        let b = vbox(6);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let t = label(&gettext("Calendar"), &["detail-h"]);
        t.set_xalign(0.0);
        t.set_hexpand(true);
        head.append(&t);
        let step = |icon: &str, delta: i64| {
            let btn = gtk::Button::builder().icon_name(icon).build();
            btn.add_css_class("flat");
            btn.add_css_class("circular");
            let me = Rc::downgrade(self);
            btn.connect_clicked(move |_| {
                if let Some(me) = me.upgrade() {
                    me.update(|s| s.month += delta);
                }
            });
            btn
        };
        head.append(&step("go-previous-symbolic", -1));
        // xgettext:c-format
        let month_year = i18n_f("%s %s", &[&month_name(m as usize), &y.to_string()]);
        head.append(&label(&month_year, &["detail-date"]));
        head.append(&step("go-next-symbolic", 1));
        b.append(&head);

        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(6).build();
        for col in 0..7 {
            grid.attach(&label(&days::weekday_letter(col), &["day-letter"]), col as i32, 0, 1, 1);
        }
        let lead = days::weekday_index(&first) as i64;
        let south = f.latitude < 0.0;
        for i in 0..days_in {
            let date = astro::add_days(&first, i);
            let cell = vbox(2);
            let disc = gauges::moon_disc(details::phase_on(f, &date).unwrap_or(0.0), 24, south);
            disc.set_halign(gtk::Align::Center);
            cell.append(&disc);
            let num = label(&(i + 1).to_string(), &["cal-day"]);
            if date == days::today(f) {
                num.add_css_class("today");
            }
            if full.contains(&date) {
                cell.add_css_class("full-moon");
                cell.set_tooltip_text(Some(&gettext("Full moon")));
            }
            cell.append(&num);
            let pos = lead + i;
            grid.attach(&cell, (pos % 7) as i32, (pos / 7) as i32 + 1, 1, 1);
        }
        b.append(&grid);
        b
    }

    fn averages_body(self: &Rc<Self>, s: &State, body: &gtk::Box) {
        let f = &s.f;
        body.append(&title(Metric::Averages));
        let toggle = adw::ToggleGroup::new();
        toggle.add_css_class("round");
        toggle.add(adw::Toggle::builder().name("temperature").label(gettext("Temperature")).build());
        toggle.add(adw::Toggle::builder().name("precipitation").label(gettext("Precipitation")).build());
        toggle.set_active_name(Some(if s.precip { "precipitation" } else { "temperature" }));
        let me = Rc::downgrade(self);
        toggle.connect_active_name_notify(move |t| {
            let precip = t.active_name().as_deref() == Some("precipitation");
            if let Some(me) = me.upgrade() {
                me.update(|s| s.precip = precip);
            }
        });
        body.append(&toggle);
        let Some(c) = s.climate.as_deref() else {
            body.append(&small(&gettext(
                "Averages aren't available yet. They load from the weather archive after the forecast; try again in a moment.",
            )));
            return;
        };
        let month = month_name(c.month.clamp(1, 12) as usize);
        if !s.precip {
            let high = f.daily.temperature_2m_max[0];
            let diff = units::temp_delta(high - c.avg_high).round() as i64;
            let diff = if diff > 0 { format!("+{diff}") } else { diff.to_string() };
            // xgettext:c-format
            let value = i18n_f("%s° from average", &[&diff]);
            // xgettext:c-format
            headline(body, &value, &i18n_f("10-year average high: %s", &[&deg(c.avg_high)]));
            let today = conv(days::day_points(f, days::today(f), Col::Temp), units::temp);
            let (low, high_range) = (units::temp(c.range_low), units::temp(c.range_high));
            let (lo, hi) = days::stats(&today).map_or((low, high_range), |st| (st.min, st.max));
            let (y, ticks) = scale(lo.min(low) - 1.0, hi.max(high_range) + 1.0, "°");
            body.append(&chart::chart(Chart {
                series: vec![Series { points: today, kind: Kind::Line, dashed: false, color: BLUE }],
                y,
                ticks,
                band: Some((low, high_range)),
                now: now_hour(f, days::today(f)),
                hover: Some(degrees),
                height: 150,
                ..Default::default()
            }));
            // xgettext:c-format
            let range = i18n_f("10-year range (%s to %s)", &[&deg(c.range_low), &deg(c.range_high)]);
            body.append(&small(&format!("━ {}    ▒ {range}", gettext("Today"))));
            body.append(&separator());
            let args = [day_month(days::today(f)), deg(c.range_low), deg(c.range_high), deg(c.avg_high), deg(high)];
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            body.append(&section(
                &gettext("Summary"),
                &i18n_f(
                    // xgettext:c-format
                    "For %s, daily temperatures over the last 10 years ranged from %s to %s, and the average high was %s. Today's high is %s.",
                    &args,
                ),
            ));
            body.append(&separator());
            body.append(&section(
                &gettext("Monthly Averages"),
                &i18n_f(
                    // xgettext:c-format
                    "In %s over the last 10 years, the average daily low was %s and the average daily high was %s.",
                    &[&month, &deg(c.month_low), &deg(c.month_high)],
                ),
            ));
        } else {
            let this = c.monthly_precip[(c.month - 1) as usize];
            // xgettext:c-format
            headline(body, &this.map_or("--".into(), days::mm), &i18n_f("Average for %s, last 10 years", &[&month]));
            let points: Vec<(f64, Option<f64>)> =
                c.monthly_precip.iter().enumerate().map(|(i, v)| (i as f64, v.map(units::precip))).collect();
            let max = points.iter().filter_map(|p| p.1).fold(0.0, f64::max);
            let step = nice_step(max);
            let y = (0.0, ((max / step).ceil() * step).max(step));
            body.append(&chart::chart(Chart {
                series: vec![Series { points, kind: Kind::Bars, dashed: false, color: BLUE }],
                x: Some(month_axis()),
                y,
                ticks: unit_on_zero(ticks_every(y, step, ""), if units::imperial() { " in" } else { " mm" }),
                hover: Some(precip_amount),
                height: 140,
                ..Default::default()
            }));
            body.append(&separator());
            let (total, wet) = (this.map_or("--".into(), days::mm), (c.month_wet_days.round() as i64).to_string());
            body.append(&section(
                &gettext("Summary"),
                &i18n_f(
                    // xgettext:c-format
                    "%s has averaged %s of precipitation over the last 10 years, with about %s days of at least 1 mm.",
                    &[&month, &total, &wet],
                ),
            ));
        }
    }

    /// Eight of `all` around the selection, starting with the first when possible.
    fn strip(self: &Rc<Self>, s: &State, all: &[String]) -> gtk::Grid {
        let i = all.iter().position(|d| *d == s.date).unwrap_or(0);
        let start = i.saturating_sub(7).min(all.len().saturating_sub(8));
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(2).build();
        for (col, date) in all.iter().skip(start).take(8).enumerate() {
            let letter = label(&days::weekday_letter(days::weekday_index(date)), &["day-letter"]);
            grid.attach(&letter, col as i32, 0, 1, 1);
            let b = gtk::Button::builder().label(date[8..10].trim_start_matches('0')).halign(gtk::Align::Center).build();
            b.add_css_class("day");
            if date == days::today(&s.f) {
                b.add_css_class("today");
            }
            if *date == s.date {
                b.add_css_class("selected");
            }
            let (me, date) = (Rc::downgrade(self), date.clone());
            b.connect_clicked(move |_| {
                if let Some(me) = me.upgrade() {
                    me.update(|s| s.date = date.clone());
                }
            });
            grid.attach(&b, col as i32, 1, 1, 1);
        }
        grid
    }

    fn nav(self: &Rc<Self>, s: &State, all: &[String]) -> gtk::Box {
        let i = all.iter().position(|d| *d == s.date).unwrap_or(0);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let step = |icon: &str, to: Option<&String>| {
            let b = gtk::Button::builder().icon_name(icon).sensitive(to.is_some()).build();
            b.add_css_class("flat");
            b.add_css_class("circular");
            if let Some(date) = to.cloned() {
                let me = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(me) = me.upgrade() {
                        me.update(|s| s.date = date.clone());
                    }
                });
            }
            b
        };
        row.append(&step("go-previous-symbolic", i.checked_sub(1).and_then(|j| all.get(j))));
        let d = label(&long_date(&s.date), &["detail-date"]);
        d.set_hexpand(true);
        row.append(&d);
        row.append(&step("go-next-symbolic", all.get(i + 1)));
        row
    }

    fn metric_body(self: &Rc<Self>, s: &State) -> Vec<gtk::Widget> {
        let f = &s.f;
        let now = now_hour(f, &s.date);
        let points = |col| days::day_points(f, &s.date, col);
        match s.metric {
            Metric::Sun | Metric::Moon | Metric::Averages => vec![],
            Metric::Conditions => {
                let col = if s.feels { Col::Feels } else { Col::Temp };
                let p = conv(points(col), units::temp);
                let (lo, hi) = combined_range(f, &[Col::Temp, Col::Feels]).unwrap_or((-5.0, 5.0));
                let (y, ticks) = scale(units::temp(lo) - 1.0, units::temp(hi) + 1.0, "°");
                let mut marks = vec![];
                if let Some(st) = days::stats(&p) {
                    let at = |v: f64| p.iter().find(|q| q.1 == Some(v)).map(|q| q.0);
                    marks.extend(at(st.min).map(|h| (h, st.min, gettext_q("lowest temperature|L"))));
                    marks.extend(at(st.max).map(|h| (h, st.max, gettext_q("highest temperature|H"))));
                }
                let temp = chart::chart(Chart {
                    series: vec![Series { points: p, kind: Kind::Area, dashed: false, color: BLUE }],
                    y,
                    ticks,
                    bands: vec![],
                    top: vec![],
                    marks,
                    now,
                    x: None,
                    band: None,
                    gradient: None,
                    hover: Some(degrees),
                    height: 150,
                });
                let toggle = adw::ToggleGroup::new();
                toggle.add_css_class("round");
                toggle.add(adw::Toggle::builder().name("actual").label(gettext("Actual")).build());
                toggle.add(adw::Toggle::builder().name("feels").label(gettext("Feels Like")).build());
                toggle.set_active_name(Some(if s.feels { "feels" } else { "actual" }));
                let me = Rc::downgrade(self);
                toggle.connect_active_name_notify(move |t| {
                    let feels = t.active_name().as_deref() == Some("feels");
                    if let Some(me) = me.upgrade() {
                        me.update(|s| s.feels = feels);
                    }
                });
                let about = if s.feels {
                    gettext("What the temperature feels like as a result of humidity, sunlight or wind.")
                } else {
                    gettext("The actual temperature.")
                };
                let mut out = vec![icon_row(f, &s.date).upcast(), temp.upcast(), toggle.upcast(), small(&about).upcast(), separator().upcast()];
                out.extend(chance(f, &s.date, now));
                out
            }
            Metric::Wind => {
                let (_, max) = combined_range(f, &[Col::Wind, Col::Gusts]).unwrap_or((0.0, 20.0));
                let top = units::speed(max.max(20.0));
                let step = nice_step(top);
                let y = (0.0, (top / step).ceil() * step);
                let dirs = points(Col::Direction);
                let arrows = dirs.iter().filter(|p| p.0 as i64 % 2 == 0).filter_map(|&(h, d)| Some((h + 0.5, arrow(d?).to_string()))).collect();
                vec![chart::chart(Chart {
                    series: vec![
                        Series { points: conv(points(Col::Wind), units::speed), kind: Kind::Area, dashed: false, color: TEAL },
                        Series { points: conv(points(Col::Gusts), units::speed), kind: Kind::Line, dashed: true, color: TEAL },
                    ],
                    y,
                    ticks: ticks_every(y, step, ""),
                    bands: vec![],
                    top: arrows,
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: None,
                    hover: Some(|v| format!("{} {}", v.round() as i64, units::speed_unit())),
                    height: 170,
                })
                .upcast(), legend(&[(&gettext("Wind"), false), (&gettext("Gusts"), true)]).upcast()]
            }
            Metric::Uv => {
                let p = points(Col::Uv);
                let top = every_two_hours(&p, |v| format!("{}", v.round() as i64));
                let y = (0.0, days::range(f, Col::Uv).map_or(11.0, |r| r.1.max(11.0).ceil()));
                vec![chart::chart(Chart {
                    series: vec![Series { points: p, kind: Kind::Area, dashed: false, color: GREEN }],
                    y,
                    ticks: ticks_every(y, 1.0, ""),
                    bands: vec![(1.0, gettext("Low")), (3.5, gettext("Moderate")), (6.5, gettext("High")), (8.5, gettext("Very High"))],
                    top,
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: Some(vec![(0.0, GREEN), (3.0, (0.97, 0.82, 0.27)), (6.0, (0.95, 0.6, 0.22)), (8.0, (0.91, 0.27, 0.24)), (11.0, (0.61, 0.35, 0.82))]),
                    hover: Some(|v| format!("{}", v.round() as i64)),
                    height: 170,
                })
                .upcast()]
            }
            Metric::Precipitation => {
                // Intensity bands are defined in mm/h and converted for display.
                let max = days::range(f, Col::Precip).map_or(0.0, |r| r.1);
                let y = (0.0, units::precip(max.max(10.0).ceil()));
                let mut out: Vec<gtk::Widget> = vec![chart::chart(Chart {
                    series: vec![Series { points: conv(points(Col::Precip), units::precip), kind: Kind::Bars, dashed: false, color: BLUE }],
                    y,
                    ticks: vec![],
                    bands: vec![(units::precip(0.6), gettext("Light")), (units::precip(3.0), gettext("Moderate")), (units::precip(8.0), gettext("Heavy"))],
                    top: vec![],
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: None,
                    hover: Some(precip_amount),
                    height: 120,
                })
                .upcast()];
                out.extend(chance(f, &s.date, now));
                out.push(small(&gettext("The chance for the whole day tends to be higher than the chance for each hour.")).upcast());
                out
            }
            Metric::Visibility => {
                let p = conv(points(Col::Visibility), units::distance);
                let top = every_two_hours(&p, |v| format!("{}", v.round() as i64));
                let max = units::distance(days::range(f, Col::Visibility).map_or(25.0, |r| r.1.max(25.0)));
                let step = nice_step(max);
                let y = (0.0, (max / step).ceil() * step);
                vec![chart::chart(Chart {
                    series: vec![Series { points: p, kind: Kind::Line, dashed: false, color: if icons::is_dark() { WHITE } else { GREY } }],
                    y,
                    ticks: unit_on_zero(ticks_every(y, step, ""), &format!(" {}", units::distance_unit())),
                    bands: vec![],
                    top,
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: None,
                    hover: Some(|v| if v >= 10.0 { format!("{} {}", v.round() as i64, units::distance_unit()) } else { format!("{v:.1} {}", units::distance_unit()) }),
                    height: 170,
                })
                .upcast()]
            }
            Metric::Humidity => {
                let p = points(Col::Humidity);
                let top = p
                    .iter()
                    .filter(|q| q.0 as i64 % 6 == 0)
                    .filter_map(|&(h, v)| Some((h + 0.5, format!("{}%", v?.round() as i64))))
                    .collect();
                let y = (0.0, 100.0);
                vec![chart::chart(Chart {
                    series: vec![Series { points: p, kind: Kind::Area, dashed: false, color: BLUE }],
                    y,
                    ticks: ticks_every(y, 20.0, "%"),
                    bands: vec![],
                    top,
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: Some(vec![(0.0, (0.3, 0.8, 0.6)), (50.0, (0.35, 0.6, 1.0)), (100.0, (0.65, 0.45, 1.0))]),
                    hover: Some(percent),
                    height: 170,
                })
                .upcast()]
            }
            Metric::Pressure => {
                // Trend arrows use hPa; the chart shows the chosen unit.
                let metric = points(Col::Pressure);
                let p = conv(metric.clone(), units::pressure);
                let (lo, hi) = days::range(f, Col::Pressure).unwrap_or((990.0, 1030.0));
                let (lo, hi) = (units::pressure(lo - 3.0), units::pressure(hi + 3.0));
                let step = nice_step(hi - lo);
                let y = ((lo / step).floor() * step, (hi / step).ceil() * step);
                let trend = metric
                    .iter()
                    .filter(|q| q.0 as i64 % 2 == 0)
                    .map(|&(h, v)| {
                        let before = chart::value_at(&metric, (h - 3.0).max(0.0));
                        let sym = match (v, before) {
                            (Some(a), Some(b)) if a - b >= 1.0 => "↑",
                            (Some(a), Some(b)) if a - b <= -1.0 => "↓",
                            _ => "=",
                        };
                        (h + 0.5, sym.to_string())
                    })
                    .collect();
                vec![chart::chart(Chart {
                    series: vec![Series { points: p, kind: Kind::Line, dashed: false, color: PURPLE }],
                    y,
                    ticks: ticks_every(y, step, ""),
                    bands: vec![],
                    top: trend,
                    marks: vec![],
                    now,
                    x: None,
                    band: None,
                    gradient: None,
                    hover: Some(|v| if units::imperial() { format!("{v:.2} inHg") } else { format!("{} hPa", v.round() as i64) }),
                    height: 170,
                })
                .upcast()]
            }
        }
    }
}

const BLUE: Rgb = (0.45, 0.78, 1.0);
const SUN: Rgb = (1.0, 0.82, 0.35);
const TEAL: Rgb = (0.35, 0.8, 0.85);
const GREEN: Rgb = (0.23, 0.71, 0.29);
const WHITE: Rgb = (0.95, 0.95, 0.95);
const GREY: Rgb = (0.5, 0.5, 0.5);
const PURPLE: Rgb = (0.78, 0.45, 1.0);

/// Run `act` on a primary click that isn't on a button or toggle inside the card.
fn clickable(card: &gtk::Widget, act: impl Fn(&gtk::Widget, f64) + 'static) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    click.connect_released(move |g, _, x, y| {
        let Some(card) = g.widget() else { return };
        let mut w = card.pick(x, y, gtk::PickFlags::DEFAULT);
        while let Some(cur) = w {
            if cur == card {
                break;
            }
            if cur.is::<gtk::Button>() || cur.is::<adw::ToggleGroup>() {
                return;
            }
            w = cur.parent();
        }
        act(&card, y);
    });
    card.add_controller(click);
    card.set_cursor_from_name(Some("pointer"));
}

/// Hours before this are past on the chart: now for today, all day for earlier days.
fn now_hour(f: &Forecast, date: &str) -> Option<f64> {
    match date.cmp(days::today(f)) {
        std::cmp::Ordering::Less => Some(24.0),
        std::cmp::Ordering::Equal => hours(date, &f.current.time),
        std::cmp::Ordering::Greater => None,
    }
}

fn combined_range(f: &Forecast, cols: &[Col]) -> Option<(f64, f64)> {
    cols.iter().filter_map(|c| days::range(f, *c)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// A tidy axis around `lo..hi` with ticks every 3, 5 or 10 units.
fn scale(lo: f64, hi: f64, unit: &str) -> ((f64, f64), Vec<(f64, String)>) {
    let step = match hi - lo {
        s if s <= 15.0 => 3.0,
        s if s <= 35.0 => 5.0,
        _ => 10.0,
    };
    let y = ((lo / step).floor() * step, (hi / step).ceil() * step);
    (y, ticks_every(y, step, unit))
}

fn ticks_every(y: (f64, f64), step: f64, unit: &str) -> Vec<(f64, String)> {
    // Steps below 1 (inches, inHg) need decimals.
    let decimals = if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 };
    let mut out = vec![];
    let mut i = 0;
    loop {
        let v = y.0 + step * i as f64;
        if v > y.1 + step * 1e-6 {
            break;
        }
        let shown = if decimals == 0 { format!("{}", v.round() as i64) } else { format!("{v:.decimals$}") };
        out.push((v, format!("{shown}{unit}")));
        i += 1;
    }
    out
}

/// A round step giving at most about six ticks over `span`.
fn nice_step(span: f64) -> f64 {
    const STEPS: [f64; 14] = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0];
    STEPS.iter().copied().find(|s| span / s <= 6.0).unwrap_or(500.0)
}

/// Convert the values of a series for display.
fn conv(points: Vec<(f64, Option<f64>)>, f: fn(f64) -> f64) -> Vec<(f64, Option<f64>)> {
    points.into_iter().map(|(h, v)| (h, v.map(f))).collect()
}

/// Hover readouts; chart values are already in display units.
fn degrees(v: f64) -> String {
    format!("{}°", v.round() as i64)
}

fn percent(v: f64) -> String {
    format!("{}%", v.round() as i64)
}

fn precip_amount(v: f64) -> String {
    if units::imperial() { format!("{v:.2} in") } else { format!("{v:.1} mm") }
}

/// macOS shows the unit only on the zero label.
fn unit_on_zero(mut ticks: Vec<(f64, String)>, unit: &str) -> Vec<(f64, String)> {
    if let Some(first) = ticks.first_mut() {
        first.1.push_str(unit);
    }
    ticks
}

fn every_two_hours(p: &[(f64, Option<f64>)], fmt: impl Fn(f64) -> String) -> Vec<(f64, String)> {
    p.iter().filter(|q| q.0 as i64 % 2 == 0).filter_map(|&(h, v)| Some((h + 0.5, fmt(v?)))).collect()
}

/// Arrow pointing where wind from `from_deg` blows.
fn arrow(from_deg: f64) -> &'static str {
    const ARROWS: [&str; 8] = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
    ARROWS[(((from_deg + 180.0).rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// Weather icons every two hours, lined up with the chart below.
fn icon_row(f: &Forecast, date: &str) -> gtk::Box {
    let row = gtk::Box::builder().homogeneous(true).margin_start(2).margin_end(34).build();
    let h = &f.hourly;
    for (i, t) in h.time.iter().enumerate().filter(|(_, t)| t.starts_with(date)) {
        if t[11..13].parse::<u32>().unwrap_or(1) % 2 == 0 {
            let img = gtk::Image::from_paintable(Some(&icons::texture(Sky::from_wmo(h.weather_code[i]).icon(h.is_day[i] == 1))));
            img.set_pixel_size(20);
            row.append(&img);
        }
    }
    row
}

/// "Chance of Precipitation" heading, the day's peak and an hourly chart.
fn chance(f: &Forecast, date: &str, now: Option<f64>) -> Vec<gtk::Widget> {
    let p = days::day_points(f, date, Col::Chance);
    let peak = days::stats(&p).map_or(0, |s| s.max.round() as i64);
    let peak = peak.to_string();
    let line = match days::offset(f, date) {
        // xgettext:c-format
        Some(0) => i18n_f("Today's chance: %s%%", &[&peak]),
        // xgettext:c-format
        Some(-1) => i18n_f("Yesterday's chance: %s%%", &[&peak]),
        // xgettext:c-format
        Some(1) => i18n_f("Tomorrow's chance: %s%%", &[&peak]),
        // xgettext:c-format
        _ => i18n_f("%s's chance: %s%%", &[&days::weekday(date), &peak]),
    };
    let head = label(&gettext("Chance of Precipitation"), &["detail-h"]);
    head.set_xalign(0.0);
    let line = small(&line);
    let y = (0.0, 100.0);
    let c = chart::chart(Chart {
        series: vec![Series { points: p, kind: Kind::Area, dashed: false, color: BLUE }],
        y,
        ticks: ticks_every(y, 20.0, "%"),
        bands: vec![],
        top: vec![],
        marks: vec![],
        now,
        x: None,
        band: None,
        gradient: None,
        hover: Some(percent),
        height: 110,
    });
    vec![head.upcast(), line.upcast(), c.upcast()]
}

fn legend(items: &[(&str, bool)]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    for (name, dashed) in items {
        row.append(&small(&format!("{} {name}", if *dashed { "┄" } else { "━" })));
    }
    row
}

fn title(metric: Metric) -> gtk::Box {
    title_with(metric.glyph(), &metric.title())
}

fn title_with(glyph: &str, text: &str) -> gtk::Box {
    let row = gtk::Box::builder().spacing(4).halign(gtk::Align::Center).build();
    let img = gtk::Image::from_paintable(Some(&icons::mono(glyph)));
    img.set_pixel_size(24);
    row.append(&img);
    row.append(&label(text, &["detail-title"]));
    row
}

fn headline(body: &gtk::Box, value: &str, sub: &str) {
    let v = label(value, &["detail-value"]);
    v.set_xalign(0.0);
    let s = label(sub, &["detail-sub"]);
    s.set_xalign(0.0);
    body.append(&v);
    body.append(&s);
}

/// Label-and-value rows with rules between them.
fn rows(items: &[(&str, String)]) -> gtk::Box {
    let b = vbox(0);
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

/// Twelve months on a chart's horizontal axis, labelled by initial and named in full on hover.
fn month_axis() -> (f64, f64, Vec<(f64, String)>, fn(f64) -> String) {
    (0.0, 12.0, (1..=12).map(|m| (m as f64 - 1.0, month_letter(m))).collect(), |m| month_name((m as usize).min(11) + 1))
}

/// Month name, 1 for January.
fn month_name(m: usize) -> String {
    match m {
        1 => gettext("January"),
        2 => gettext("February"),
        3 => gettext("March"),
        4 => gettext("April"),
        5 => gettext("May"),
        6 => gettext("June"),
        7 => gettext("July"),
        8 => gettext("August"),
        9 => gettext("September"),
        10 => gettext("October"),
        11 => gettext("November"),
        _ => gettext("December"),
    }
}

/// One-letter month, 1 for January.
fn month_letter(m: usize) -> String {
    match m {
        1 => gettext_q("January|J"),
        2 => gettext_q("February|F"),
        3 => gettext_q("March|M"),
        4 => gettext_q("April|A"),
        5 => gettext_q("May|M"),
        6 => gettext_q("June|J"),
        7 => gettext_q("July|J"),
        8 => gettext_q("August|A"),
        9 => gettext_q("September|S"),
        10 => gettext_q("October|O"),
        11 => gettext_q("November|N"),
        _ => gettext_q("December|D"),
    }
}

/// "08:01" for minutes after local midnight.
fn clock(minutes: f64) -> String {
    let m = minutes.round() as i64;
    format!("{:02}:{:02}", m.div_euclid(60).rem_euclid(24), m.rem_euclid(60))
}

/// "6 hrs 52 min" for a number of minutes.
fn duration(minutes: f64) -> String {
    let m = minutes.round() as i64;
    match (m / 60, m % 60) {
        // xgettext:c-format
        (h, 0) => i18n_f("%s hrs", &[&h.to_string()]),
        // xgettext:c-format
        (h, min) => i18n_f("%s hrs %s min", &[&h.to_string(), &min.to_string()]),
    }
}

/// "406 335" with a thin space between thousands.
fn thousands(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// "21 June" for "2026-06-21".
fn day_month(date: &str) -> String {
    let m: usize = date.get(5..7).and_then(|s| s.parse().ok()).unwrap_or(1);
    let d: u32 = date.get(8..10).and_then(|s| s.parse().ok()).unwrap_or(1);
    let d = d.to_string();
    let d = [d.as_str()];
    match m {
        // xgettext:c-format
        1 => i18n_f("%s January", &d),
        // xgettext:c-format
        2 => i18n_f("%s February", &d),
        // xgettext:c-format
        3 => i18n_f("%s March", &d),
        // xgettext:c-format
        4 => i18n_f("%s April", &d),
        // xgettext:c-format
        5 => i18n_f("%s May", &d),
        // xgettext:c-format
        6 => i18n_f("%s June", &d),
        // xgettext:c-format
        7 => i18n_f("%s July", &d),
        // xgettext:c-format
        8 => i18n_f("%s August", &d),
        // xgettext:c-format
        9 => i18n_f("%s September", &d),
        // xgettext:c-format
        10 => i18n_f("%s October", &d),
        // xgettext:c-format
        11 => i18n_f("%s November", &d),
        // xgettext:c-format
        _ => i18n_f("%s December", &d),
    }
}

fn section(head: &str, text: &str) -> gtk::Box {
    let b = vbox(2);
    let h = label(head, &["detail-h"]);
    h.set_xalign(0.0);
    b.append(&h);
    b.append(&small(text));
    b
}

fn small(text: &str) -> gtk::Label {
    let l = label(text, &["detail-text"]);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(pango::WrapMode::WordChar);
    l.set_max_width_chars(40);
    l
}

fn separator() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.add_css_class("glass-sep");
    s
}

/// "Friday, 11 December 2026" for "2026-12-11".
fn long_date(date: &str) -> String {
    // xgettext:c-format
    i18n_f("%s, %s %s", &[&days::weekday(date), &day_month(date), &date[..4]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_arrows() {
        let (y, t) = scale(-7.3, 4.2, "°");
        assert_eq!(y, (-9.0, 6.0));
        assert_eq!(t.first().unwrap().1, "-9°");
        assert_eq!(arrow(90.0), "←");
        assert_eq!(nice_step(0.9), 0.2);
        assert_eq!(nice_step(40.0), 10.0);
        let t = ticks_every((29.0, 29.6), 0.2, "");
        assert_eq!(t.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["29.0", "29.2", "29.4", "29.6"]);
        assert_eq!(arrow(0.0), "↓");
        assert_eq!(long_date("2026-12-11"), "Friday, 11 December 2026");
        assert_eq!(clock(8.0 * 60.0 + 1.0), "08:01");
        assert_eq!(duration(412.0), "6 hrs 52 min");
        assert_eq!(thousands(406335), "406\u{2009}335");
        assert_eq!(day_month("2026-06-21"), "21 June");
    }
}
