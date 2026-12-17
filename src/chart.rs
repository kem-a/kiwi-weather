//! Hourly charts for the detail popovers: lines, areas and bars over one day, drawn with
//! Cairo, with Pango labels in the app font.

use crate::gauges::{ink, tint};
use adw::prelude::*;
use gtk::{cairo, glib, pango};
use std::cell::Cell;
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

pub type Rgb = (f64, f64, f64);

pub enum Kind {
    Line,
    Area,
    Bars,
}

pub struct Series {
    /// (hour of day, value); `None` breaks the line.
    pub points: Vec<(f64, Option<f64>)>,
    pub kind: Kind,
    pub dashed: bool,
    pub color: Rgb,
}

#[derive(Default)]
pub struct Chart {
    pub series: Vec<Series>,
    /// Horizontal axis as (from, to, labels, name of a position for the hover readout); `None`
    /// is one day, 0–24 h, labelled every 6 hours.
    pub x: Option<(f64, f64, Vec<(f64, String)>, fn(f64) -> String)>,
    /// A shaded range across the plot, such as the normal temperature range.
    pub band: Option<(f64, f64)>,
    pub y: (f64, f64),
    /// Labels on the right axis.
    pub ticks: Vec<(f64, String)>,
    /// Category labels on the left, above their value (UV levels, rain intensity).
    pub bands: Vec<(f64, String)>,
    /// Small labels in a row above the plot, at an hour.
    pub top: Vec<(f64, String)>,
    /// Marked points with a label, such as the day's low and high.
    pub marks: Vec<(f64, f64, String)>,
    /// Hours before this are drawn dashed and dim; a marker shows it when within the day.
    pub now: Option<f64>,
    /// Colour by value for the first series, as (value, colour) stops.
    pub gradient: Option<Vec<(f64, Rgb)>>,
    /// Formats the first series' value shown under the pointer; `None` turns hovering off.
    pub hover: Option<fn(f64) -> String>,
    pub height: i32,
}

const RIGHT: f64 = 34.0;
const BOTTOM: f64 = 14.0;

pub fn chart(c: Chart) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().hexpand(true).content_height(c.height).build();
    let progress = Rc::new(Cell::new(0.0));
    let pointer = Rc::new(Cell::new(None));
    let (p, at) = (progress.clone(), pointer.clone());
    area.set_draw_func(move |area, cr, w, h| draw(area, cr, &c, w as f64, h as f64, p.get(), at.get()));
    let motion = gtk::EventControllerMotion::new();
    let track = glib::clone!(#[weak] area, #[strong] pointer, move |_: &gtk::EventControllerMotion, x: f64, _: f64| {
        pointer.set(Some(x));
        area.queue_draw();
    });
    motion.connect_enter(track.clone());
    motion.connect_motion(track);
    motion.connect_leave(glib::clone!(#[weak] area, move |_| {
        pointer.set(None);
        area.queue_draw();
    }));
    area.add_controller(motion);
    // Lines draw in from the left when the chart appears. With animations turned off,
    // or if the widget is unmapped, libadwaita jumps straight to the end value.
    let target = adw::CallbackAnimationTarget::new(glib::clone!(#[weak] area, move |v| {
        progress.set(v);
        area.queue_draw();
    }));
    let anim = adw::TimedAnimation::builder()
        .widget(&area)
        .value_from(0.0)
        .value_to(1.0)
        .duration(650)
        .easing(adw::Easing::EaseOutCubic)
        .target(&target)
        .build();
    area.connect_map(move |_| anim.play());
    area
}

fn layout(area: &gtk::DrawingArea, s: &str, size: i32) -> pango::Layout {
    let layout = area.create_pango_layout(Some(s));
    let mut font = area.pango_context().font_description().unwrap_or_default();
    font.set_size(size * pango::SCALE);
    font.set_weight(pango::Weight::Semibold);
    layout.set_font_description(Some(&font));
    layout
}

fn text(area: &gtk::DrawingArea, cr: &cairo::Context, s: &str, size: i32, x: f64, y: f64, align: f64, alpha: f64) {
    let layout = layout(area, s, size);
    let (tw, th) = layout.pixel_size();
    ink(cr, area, alpha);
    cr.move_to(x - tw as f64 * align, y - th as f64 / 2.0);
    pangocairo::functions::show_layout(cr, &layout);
}

fn draw(area: &gtk::DrawingArea, cr: &cairo::Context, c: &Chart, w: f64, h: f64, progress: f64, pointer: Option<f64>) {
    // Room above the plot for the top row, or at least for the highest axis label.
    let top = if c.top.is_empty() { 8.0 } else { 18.0 };
    let (px, py, pw, ph) = (2.0, top, w - RIGHT - 2.0, h - top - BOTTOM - 2.0);
    let (y0, y1) = c.y;
    let hourly = || (0.0, 24.0, [0.0, 6.0, 12.0, 18.0].iter().map(|h| (*h, format!("{:02}", *h as i64))).collect(), time_of_day as fn(f64) -> String);
    let (x0, x1, x_labels, name) = c.x.clone().unwrap_or_else(hourly);
    let x = |v: f64| px + ((v - x0) / (x1 - x0)).clamp(0.0, 1.0) * pw;
    let y = |v: f64| py + (1.0 - ((v - y0) / (y1 - y0)).clamp(0.0, 1.0)) * ph;

    cr.set_line_width(1.0);
    for (at, _) in x_labels.iter().chain(std::iter::once(&(x1, String::new()))) {
        ink(cr, area, 0.1);
        cr.move_to(x(*at).round() + 0.5, py);
        cr.line_to(x(*at).round() + 0.5, py + ph);
        let _ = cr.stroke();
    }
    for (at, label) in &x_labels {
        text(area, cr, label, 8, x(*at) + 2.0, py + ph + BOTTOM / 2.0 + 1.0, 0.0, 0.55);
    }
    if let Some((b0, b1)) = c.band {
        cr.rectangle(px, y(b1), pw, y(b0) - y(b1));
        ink(cr, area, 0.12);
        let _ = cr.fill();
    }
    for (v, label) in &c.ticks {
        ink(cr, area, 0.08);
        cr.move_to(px, y(*v).round() + 0.5);
        cr.line_to(px + pw, y(*v).round() + 0.5);
        let _ = cr.stroke();
        text(area, cr, label, 8, px + pw + 4.0, y(*v), 0.0, 0.7);
    }
    for (v, label) in &c.bands {
        text(area, cr, label, 8, px + 4.0, y(*v) - 7.0, 0.0, 0.6);
    }
    for (hour, label) in &c.top {
        // Keep edge labels inside the plot.
        let half = area.create_pango_layout(Some(label)).pixel_size().0 as f64 * 0.45;
        text(area, cr, label, 8, x(*hour).clamp(px + half, px + pw - half), top / 2.0, 0.5, 0.75);
    }

    // Everything drawn from here on is revealed left to right by `progress`.
    let edge = px + progress.clamp(0.0, 1.0) * pw;
    cr.save().ok();
    cr.rectangle(0.0, 0.0, edge, h);
    cr.clip();
    for (i, s) in c.series.iter().enumerate() {
        let gradient = if i == 0 { c.gradient.as_deref() } else { None };
        match c.now {
            Some(now) => {
                for (from, to, past) in [(0.0, x(now), true), (x(now), w, false)] {
                    cr.save().ok();
                    cr.rectangle(from, 0.0, to - from, h);
                    cr.clip();
                    series(cr, s, gradient, past, &x, &y, y0);
                    cr.restore().ok();
                }
            }
            None => series(cr, s, gradient, false, &x, &y, y0),
        }
    }
    cr.restore().ok();
    if progress < 0.999 {
        return;
    }

    for (hour, v, label) in &c.marks {
        cr.arc(x(*hour), y(*v), 3.0, 0.0, std::f64::consts::TAU);
        ink(cr, area, 0.9);
        let _ = cr.fill();
        text(area, cr, label, 8, x(*hour), y(*v) - 10.0, 0.5, 0.8);
    }

    if let (Some(now), Some(first)) = (c.now.filter(|n| *n < 24.0), c.series.first()) {
        ink(cr, area, 0.25);
        cr.move_to(x(now).round() + 0.5, py);
        cr.line_to(x(now).round() + 0.5, py + ph);
        let _ = cr.stroke();
        if let Some(v) = value_at(&first.points, now) {
            dot(cr, x(now), y(v));
        }
    }

    // A line at the pointer, with the first series' value in a pill by its dot.
    let (Some(mx), Some(format), Some(first)) = (pointer, c.hover, c.series.first()) else { return };
    let Some((at, v)) = pick(first, x0 + ((mx - px) / pw).clamp(0.0, 1.0) * (x1 - x0)) else { return };
    // Bars stand in the middle of their hour.
    let lx = x(if matches!(first.kind, Kind::Bars) { at + 0.5 } else { at });
    ink(cr, area, 0.5);
    cr.set_line_width(1.0);
    cr.move_to(lx.round() + 0.5, py);
    cr.line_to(lx.round() + 0.5, py + ph);
    let _ = cr.stroke();
    let Some(v) = v else { return };
    dot(cr, lx, y(v));
    let label = format!("{} · {}", name(at), format(v));
    let pill = layout(area, &label, 9);
    let (tw, th) = pill.pixel_size();
    let (bw, bh) = (tw as f64 + 12.0, th as f64 + 4.0);
    let bx = (lx - bw / 2.0).clamp(0.0, (w - bw).max(0.0));
    // Above the dot, or below it when there is no room.
    let by = if y(v) - 10.0 - bh >= 0.0 { y(v) - 10.0 - bh } else { y(v) + 10.0 };
    let r = bh / 2.0;
    cr.new_sub_path();
    cr.arc(bx + bw - r, by + r, r, -FRAC_PI_2, FRAC_PI_2);
    cr.arc(bx + r, by + r, r, FRAC_PI_2, 3.0 * FRAC_PI_2);
    cr.close_path();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    let _ = cr.fill();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.move_to(bx + 6.0, by + 2.0);
    pangocairo::functions::show_layout(cr, &pill);
}

fn dot(cr: &cairo::Context, x: f64, y: f64) {
    cr.arc(x, y, 4.0, 0.0, std::f64::consts::TAU);
    cr.set_source_rgb(1.0, 1.0, 1.0);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
    cr.set_line_width(1.5);
    let _ = cr.stroke();
}

/// "08:42" for an hour of the day.
fn time_of_day(hour: f64) -> String {
    let m = (hour * 60.0).round() as i64;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The position and value under the pointer at `hour`: bars snap to the point of the bar
/// under the pointer, lines interpolate within their first and last points.
fn pick(s: &Series, hour: f64) -> Option<(f64, Option<f64>)> {
    match s.kind {
        Kind::Bars => {
            let p = s.points.iter().rev().find(|p| p.0 <= hour).or(s.points.first())?;
            Some((p.0, p.1))
        }
        Kind::Line | Kind::Area => {
            let hour = hour.clamp(s.points.first()?.0, s.points.last()?.0);
            Some((hour, value_at(&s.points, hour)))
        }
    }
}

/// Linear interpolation between the hourly points around `hour`.
pub fn value_at(points: &[(f64, Option<f64>)], hour: f64) -> Option<f64> {
    let after = points.iter().position(|p| p.0 >= hour)?;
    let (h1, v1) = points[after];
    let v1 = v1?;
    if after == 0 || h1 == hour {
        return Some(v1);
    }
    let (h0, v0) = points[after - 1];
    let v0 = v0?;
    Some(v0 + (v1 - v0) * (hour - h0) / (h1 - h0))
}

/// Runs of consecutive points with values, so gaps break the line.
fn runs(points: &[(f64, Option<f64>)]) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    let mut cur = vec![];
    for &(h, v) in points {
        match v {
            Some(v) => cur.push((h, v)),
            None if !cur.is_empty() => out.push(std::mem::take(&mut cur)),
            None => {}
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn series(
    cr: &cairo::Context,
    s: &Series,
    gradient: Option<&[(f64, Rgb)]>,
    past: bool,
    x: &dyn Fn(f64) -> f64,
    y: &dyn Fn(f64) -> f64,
    base: f64,
) {
    let alpha = if past { 0.45 } else { 1.0 };
    let paint = |cr: &cairo::Context, a: f64| match gradient {
        Some(stops) => {
            let (top, bottom) = (y(stops.last().map_or(base, |s| s.0)), y(stops.first().map_or(base, |s| s.0)));
            let g = cairo::LinearGradient::new(0.0, bottom, 0.0, top.min(bottom - 1.0));
            let span = (stops.last().unwrap().0 - stops[0].0).max(1e-6);
            for (v, c) in stops {
                let (r, gr, b) = tint(*c);
                g.add_color_stop_rgba((v - stops[0].0) / span, r, gr, b, a);
            }
            let _ = cr.set_source(&g);
        }
        None => {
            let (r, g, b) = tint(s.color);
            cr.set_source_rgba(r, g, b, a);
        }
    };
    match s.kind {
        Kind::Bars => {
            let width = (x(1.0) - x(0.0)) * 0.6;
            for &(h, v) in &s.points {
                if let Some(v) = v.filter(|v| *v > 0.0) {
                    cr.rectangle(x(h + 0.5) - width / 2.0, y(v), width, y(base) - y(v));
                }
            }
            paint(cr, alpha);
            let _ = cr.fill();
        }
        Kind::Line | Kind::Area => {
            for run in runs(&s.points) {
                if matches!(s.kind, Kind::Area) {
                    cr.move_to(x(run[0].0), y(base));
                    for &(h, v) in &run {
                        cr.line_to(x(h), y(v));
                    }
                    cr.line_to(x(run.last().unwrap().0), y(base));
                    cr.close_path();
                    paint(cr, 0.3 * alpha);
                    let _ = cr.fill();
                }
                cr.move_to(x(run[0].0), y(run[0].1));
                for &(h, v) in &run[1..] {
                    cr.line_to(x(h), y(v));
                }
                cr.set_line_width(2.0);
                cr.set_line_cap(cairo::LineCap::Round);
                cr.set_line_join(cairo::LineJoin::Round);
                cr.set_dash(if s.dashed || past { &[4.0, 3.0] } else { &[] }, 0.0);
                paint(cr, alpha);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_split_runs_and_interpolation() {
        let p = [(0.0, Some(1.0)), (1.0, Some(3.0)), (2.0, None), (3.0, Some(5.0))];
        assert_eq!(runs(&p).len(), 2);
        assert_eq!(value_at(&p, 0.5), Some(2.0));
        assert_eq!(value_at(&p, 2.5), None);
        assert_eq!(value_at(&p, 3.0), Some(5.0));
    }

    #[test]
    fn hover_pick() {
        let line = Series { points: vec![(0.5, Some(2.0)), (1.5, Some(4.0)), (2.5, None)], kind: Kind::Line, dashed: false, color: (1.0, 1.0, 1.0) };
        assert_eq!(pick(&line, 1.0), Some((1.0, Some(3.0))));
        assert_eq!(pick(&line, 0.0), Some((0.5, Some(2.0))));
        assert_eq!(pick(&line, 2.0), Some((2.0, None)));
        assert_eq!(pick(&line, 9.0), Some((2.5, None)));
        let bars = Series { points: vec![(0.0, Some(1.0)), (1.0, Some(5.0))], kind: Kind::Bars, dashed: false, color: (1.0, 1.0, 1.0) };
        assert_eq!(pick(&bars, 1.7), Some((1.0, Some(5.0))));
        assert_eq!(pick(&bars, 0.2), Some((0.0, Some(1.0))));
        assert_eq!(pick(&bars, 24.0), Some((1.0, Some(5.0))));
        let empty = Series { points: vec![], kind: Kind::Area, dashed: false, color: (1.0, 1.0, 1.0) };
        assert_eq!(pick(&empty, 1.0), None);
        assert_eq!(time_of_day(8.7), "08:42");
        assert_eq!(time_of_day(13.0), "13:00");
    }
}
