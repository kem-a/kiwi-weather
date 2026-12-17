//! Static card graphics drawn with Cairo. Any text sits on top as GTK labels.

use crate::chart::Rgb;
use crate::icons::is_dark;
use crate::sky;
use gtk::{cairo, prelude::*};
use std::f64::consts::{PI, TAU};

fn area(w: i32, h: i32) -> gtk::DrawingArea {
    gtk::DrawingArea::builder().content_width(w).content_height(h).build()
}

/// Paint with the widget's text colour: white over the sky, dark on light Adwaita cards.
pub fn ink(cr: &cairo::Context, w: &gtk::DrawingArea, a: f64) {
    let c = w.color();
    cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, c.alpha() as f64 * a);
}

/// The palette is picked for dark cards; on light ones make a colour deeper and more saturated.
pub fn tint(c: Rgb) -> Rgb {
    if is_dark() {
        return c;
    }
    (c.0.powf(2.2), c.1.powf(2.2), c.2.powf(2.2))
}

/// Point at compass bearing `deg` (0 = north, clockwise) and radius `r`.
fn bearing(cx: f64, cy: f64, deg: f64, r: f64) -> (f64, f64) {
    let a = deg.to_radians();
    (cx + r * a.sin(), cy - r * a.cos())
}

/// Daily temperature range on a bar spanning the 10-day `min..max`, with a dot for now.
pub fn range_bar(min: f64, max: f64, lo: f64, hi: f64, now: Option<f64>) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).valign(gtk::Align::Center).content_height(10).build();
    a.set_draw_func(move |_, cr, w, h| {
        let (w, mid, thick) = (w as f64, h as f64 / 2.0, 4.0);
        let x = |t| thick / 2.0 + sky::frac(t, min, max) * (w - thick);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_width(thick);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.2);
        cr.move_to(x(min), mid);
        cr.line_to(x(max), mid);
        let _ = cr.stroke();
        let (x0, x1) = (x(lo), x(hi));
        let g = cairo::LinearGradient::new(x0, 0.0, x1.max(x0 + 1.0), 0.0);
        let (c0, c1) = (tint(sky::temp_color(lo)), tint(sky::temp_color(hi)));
        g.add_color_stop_rgb(0.0, c0.0, c0.1, c0.2);
        g.add_color_stop_rgb(1.0, c1.0, c1.1, c1.2);
        let _ = cr.set_source(&g);
        cr.move_to(x0, mid);
        cr.line_to(x1, mid);
        let _ = cr.stroke();
        if let Some(t) = now {
            cr.arc(x(t), mid, 3.5, 0.0, TAU);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
            cr.set_line_width(1.5);
            let _ = cr.stroke();
        }
    });
    a
}

/// Compass ring with the wind's arrow: the dot marks where it comes from, the head where it goes.
pub fn compass(from_deg: f64, size: i32) -> gtk::DrawingArea {
    let a = area(size, size);
    a.set_draw_func(move |area, cr, w, h| {
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = cx.min(cy) - 2.0;
        cr.set_line_width(1.0);
        for i in 0..72 {
            let deg = i as f64 * 5.0;
            // Leave gaps in the ring for the N/E/S/W letters.
            if (deg % 90.0).min(90.0 - deg % 90.0) <= 10.0 {
                continue;
            }
            let (x0, y0) = bearing(cx, cy, deg, r);
            let (x1, y1) = bearing(cx, cy, deg, r - 4.0);
            ink(cr, area, 0.35);
            cr.move_to(x0, y0);
            cr.line_to(x1, y1);
            let _ = cr.stroke();
        }
        // The arrow stops short of the centre (speed label) and of the N/E/S/W letters.
        let (inner, outer) = (r * 0.42, r * 0.66);
        ink(cr, area, 1.0);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        let (tx, ty) = bearing(cx, cy, from_deg, outer);
        let (ix, iy) = bearing(cx, cy, from_deg, inner);
        cr.move_to(tx, ty);
        cr.line_to(ix, iy);
        let to = from_deg + 180.0;
        let (hx, hy) = bearing(cx, cy, to, outer);
        let (jx, jy) = bearing(cx, cy, to, inner);
        cr.move_to(jx, jy);
        cr.line_to(hx, hy);
        let _ = cr.stroke();
        for side in [-150.0, 150.0] {
            let (ax, ay) = bearing(hx, hy, to + side, 6.0);
            cr.move_to(hx, hy);
            cr.line_to(ax, ay);
        }
        let _ = cr.stroke();
        cr.arc(tx, ty, 2.5, 0.0, TAU);
        let _ = cr.fill();
    });
    a
}

/// Small arrow pointing where the wind blows, for the hourly strip.
pub fn wind_arrow(from_deg: f64, size: i32) -> gtk::DrawingArea {
    let a = area(size, size);
    a.set_draw_func(move |area, cr, w, h| {
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = cx.min(cy) - 2.0;
        let to = from_deg + 180.0;
        let (tx, ty) = bearing(cx, cy, from_deg, r);
        let (hx, hy) = bearing(cx, cy, to, r);
        ink(cr, area, 0.95);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.move_to(tx, ty);
        cr.line_to(hx, hy);
        for side in [-145.0, 145.0] {
            let (ax, ay) = bearing(hx, hy, to + side, r * 0.6);
            cr.move_to(hx, hy);
            cr.line_to(ax, ay);
        }
        let _ = cr.stroke();
    });
    a
}

/// Moon disc lit for `phase` (0 new, 0.5 full): waxing on the right, waning on the left,
/// mirrored for the southern hemisphere.
pub fn moon_disc(phase: f64, size: i32, south: bool) -> gtk::DrawingArea {
    let a = area(size, size);
    a.set_draw_func(move |area, cr, w, h| {
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = cx.min(cy) - 2.0;
        // The unlit side stays visible as a grey disc with a faint rim.
        cr.arc(cx, cy, r, 0.0, TAU);
        ink(cr, area, if is_dark() { 0.2 } else { 0.6 });
        let _ = cr.fill_preserve();
        ink(cr, area, 0.35);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        let side = if (phase < 0.5) != south { 1.0 } else { -1.0 };
        let rx = r * (TAU * phase).cos();
        // Lit limb from top to bottom, then back up along the terminator ellipse.
        cr.move_to(cx, cy - r);
        for i in 0..=32 {
            let t = -PI / 2.0 + PI * i as f64 / 32.0;
            cr.line_to(cx + side * r * t.cos(), cy + r * t.sin());
        }
        for i in 0..=32 {
            let t = PI / 2.0 - PI * i as f64 / 32.0;
            cr.line_to(cx + side * rx * t.cos(), cy + r * t.sin());
        }
        cr.close_path();
        cr.set_source_rgba(0.93, 0.92, 0.88, 0.95);
        let _ = cr.fill();
    });
    a
}

/// The sun's daily path with the horizon; the dot marks now. Times in hours since midnight.
pub fn sun_arc(rise: f64, set: f64, now: f64) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).content_height(40).build();
    a.set_draw_func(move |area, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let noon = (rise + set) / 2.0;
        // 1 at solar noon, -1 at midnight; the horizon sits at the sunrise value.
        let alt = |t: f64| (TAU * (t - noon) / 24.0).cos();
        let horizon = alt(rise);
        let y_h = h * 0.58;
        // Separate scales above and below the horizon, so short days still fill the tile.
        let y = |t: f64| {
            let a = alt(t);
            if a >= horizon {
                y_h - (a - horizon) / (1.0 - horizon).max(0.01) * (y_h - 3.0)
            } else {
                y_h + (horizon - a) / (horizon + 1.0).max(0.01) * (h - y_h - 3.0)
            }
        };
        let x = |t: f64| t / 24.0 * w;
        for (above, alpha) in [(true, 0.9), (false, 0.3)] {
            cr.save().ok();
            if above {
                cr.rectangle(0.0, 0.0, w, y_h);
            } else {
                cr.rectangle(0.0, y_h, w, h - y_h);
            }
            cr.clip();
            cr.move_to(0.0, y(0.0));
            for i in 1..=96 {
                let t = i as f64 / 4.0;
                cr.line_to(x(t), y(t));
            }
            ink(cr, area, alpha);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
            cr.restore().ok();
        }
        ink(cr, area, 0.35);
        cr.set_line_width(1.0);
        cr.move_to(0.0, y_h);
        cr.line_to(w, y_h);
        let _ = cr.stroke();
        let (sx, sy) = (x(now), y(now));
        let up = now > rise && now < set;
        if up {
            let g = cairo::RadialGradient::new(sx, sy, 0.0, sx, sy, 10.0);
            g.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.7);
            g.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, 0.0);
            let _ = cr.set_source(&g);
            cr.arc(sx, sy, 10.0, 0.0, TAU);
            let _ = cr.fill();
        }
        cr.arc(sx, sy, 3.5, 0.0, TAU);
        ink(cr, area, if up { 1.0 } else { 0.5 });
        let _ = cr.fill();
    });
    a
}

/// UV scale from low (green) to extreme (purple) with a dot at the current index.
pub fn uv_bar(uv: f64) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).content_height(8).build();
    a.set_draw_func(move |_, cr, w, h| {
        let (w, mid) = (w as f64, h as f64 / 2.0);
        let g = cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
        for (at, (r, gr, b)) in [(0.0, (0.23, 0.71, 0.29)), (0.3, (0.97, 0.82, 0.27)), (0.55, (0.95, 0.6, 0.22)), (0.8, (0.91, 0.27, 0.24)), (1.0, (0.61, 0.35, 0.82))] {
            g.add_color_stop_rgb(at, r, gr, b);
        }
        let _ = cr.set_source(&g);
        cr.set_line_width(4.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.move_to(3.0, mid);
        cr.line_to(w - 3.0, mid);
        let _ = cr.stroke();
        let x = 3.0 + (uv / 11.0).clamp(0.0, 1.0) * (w - 6.0);
        cr.arc(x, mid, 3.5, 0.0, TAU);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.4);
        cr.set_line_width(1.5);
        let _ = cr.stroke();
    });
    a
}

/// Tiny hourly bars for one day in the 10-day list, scaled to `max`.
pub fn mini_bars(values: Vec<f64>, max: f64) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).valign(gtk::Align::Center).content_height(26).build();
    a.set_draw_func(move |area, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let slot = w / 24.0;
        for i in 0..24 {
            let x = i as f64 * slot + slot * 0.2;
            cr.rectangle(x, 0.0, slot * 0.6, h);
            ink(cr, area, 0.08);
            let _ = cr.fill();
            let v = values.get(i).copied().unwrap_or(0.0);
            if v > 0.0 {
                let bh = (v / max).clamp(0.08, 1.0) * h;
                cr.rectangle(x, h - bh, slot * 0.6, bh);
                let (r, g, b) = tint((0.45, 0.78, 1.0));
                cr.set_source_rgba(r, g, b, 0.95);
                let _ = cr.fill();
            }
        }
    });
    a
}

/// Tiny hourly line for one day in the 10-day list, scaled from 0 to `max`.
pub fn mini_line(values: Vec<Option<f64>>, max: f64) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().hexpand(true).valign(gtk::Align::Center).content_height(26).build();
    a.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        let pts: Vec<(f64, f64)> = values
            .iter()
            .enumerate()
            .filter_map(|(i, v)| Some((i as f64 / 23.0 * w, h - 2.0 - ((*v)? / max).clamp(0.0, 1.0) * (h - 4.0))))
            .collect();
        if pts.len() < 2 {
            return;
        }
        cr.move_to(pts[0].0, h);
        for &(x, y) in &pts {
            cr.line_to(x, y);
        }
        cr.line_to(pts.last().unwrap().0, h);
        cr.close_path();
        let (r, g, b) = tint((0.35, 0.8, 0.85));
        cr.set_source_rgba(r, g, b, 0.25);
        let _ = cr.fill();
        cr.move_to(pts[0].0, pts[0].1);
        for &(x, y) in &pts[1..] {
            cr.line_to(x, y);
        }
        cr.set_source_rgb(r, g, b);
        cr.set_line_width(2.0);
        cr.set_line_join(cairo::LineJoin::Round);
        let _ = cr.stroke();
    });
    a
}

/// Lowest and highest pressure on the dial, hPa.
pub const PRESSURE_RANGE: (f64, f64) = (960.0, 1060.0);

/// Pressure gauge: a 270° ring of ticks with a bright mark at the current value.
pub fn pressure_dial(hpa: f64, size: i32) -> gtk::DrawingArea {
    let a = area(size, size);
    a.set_draw_func(move |area, cr, w, h| {
        let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
        let r = cx.min(cy) - 2.0;
        let (lo, hi) = PRESSURE_RANGE;
        // Bearings from -135° (low) to +135° (high), through the top.
        let at = |p: f64| -135.0 + 270.0 * ((p - lo) / (hi - lo)).clamp(0.0, 1.0);
        cr.set_line_width(1.0);
        for i in 0..=54 {
            let deg = -135.0 + i as f64 * 5.0;
            let (x0, y0) = bearing(cx, cy, deg, r);
            let (x1, y1) = bearing(cx, cy, deg, r - 5.0);
            ink(cr, area, 0.3);
            cr.move_to(x0, y0);
            cr.line_to(x1, y1);
            let _ = cr.stroke();
        }
        let deg = at(hpa);
        let (x0, y0) = bearing(cx, cy, deg, r + 1.0);
        let (x1, y1) = bearing(cx, cy, deg, r - 9.0);
        ink(cr, area, 1.0);
        cr.set_line_width(3.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.move_to(x0, y0);
        cr.line_to(x1, y1);
        let _ = cr.stroke();
    });
    a
}
