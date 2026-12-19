//! The text above the cards. As the page scrolls it shrinks to a title with one line under
//! it, and only then do the cards scroll away under it.

use crate::api::{Forecast, Place};
use crate::sky::{self, deg};
use gtk::graphene::Point;
use gtk::{glib, gsk, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

/// Adwaita's Title 1 (181% of the 11pt base, 26.5px) over the city's 32px.
const TITLE_1: f32 = 26.5 / 32.0;
/// The description shrinks from 19px to 15px.
const SMALL: f32 = 15.0 / 19.0;

// Lines from the top. NOW is the temperature that joins the description in the compact title.
const LOC: usize = 0;
const CITY: usize = 1;
const TEMP: usize = 2;
const NOW: usize = 3;
const DESC: usize = 4;
const HL: usize = 5;
const CLASSES: [&str; 6] = ["hero-loc", "hero-city", "hero-temp", "hero-desc", "hero-desc", "hero-hl"];

/// Where a line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spot {
    x: f32,
    y: f32,
    scale: f32,
    opacity: f32,
}

/// Each line's spot and the height of them all, at shrink progress `p`: 0 is the full text,
/// 1 the compact title. `sizes` are the lines' natural widths and heights. Every size is
/// linear in `p`, so the height follows the scroll one to one.
fn place(sizes: &[(f32, f32); 6], width: f32, p: f32) -> ([Spot; 6], f32) {
    let gone = 1.0 - p;
    let small = 1.0 - p * (1.0 - SMALL);
    let mut scale = [gone; 6];
    // Fading faster than shrinking keeps the last small text from lingering.
    let mut opacity = [gone * gone; 6];
    (scale[CITY], opacity[CITY]) = (1.0 - p * (1.0 - TITLE_1), 1.0);
    (scale[DESC], opacity[DESC]) = (small, 1.0);
    (scale[NOW], opacity[NOW]) = (small, p);
    let mut spots = [Spot::default(); 6];
    let mut y = 0.0;
    for i in 0..6 {
        let (w, h) = sizes[i];
        spots[i] = Spot { x: (width - w * scale[i]) / 2.0, y, scale: scale[i], opacity: opacity[i] };
        // NOW shares the description's line.
        if i != NOW {
            y += h * scale[i];
        }
    }
    // The temperature comes in left of the description, and the pair stays centred.
    let now_width = sizes[NOW].0 * small;
    spots[DESC].x += now_width * p / 2.0;
    spots[NOW].x = spots[DESC].x - now_width;
    (spots, y)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Hero {
        pub lines: [gtk::Label; 6],
        /// How far the page has scrolled, in pixels.
        pub scroll: Cell<f64>,
        /// Scroll distance over which the text shrinks, and its compact height with margins.
        pub metrics: Cell<(i32, i32)>,
        pub on_metrics: RefCell<Option<Box<dyn Fn(i32, i32)>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Hero {
        const NAME: &'static str = "WeatherHero";
        type Type = super::Hero;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Hero {
        fn constructed(&self) {
            self.parent_constructed();
            for (line, class) in self.lines.iter().zip(CLASSES) {
                line.add_css_class(class);
                line.set_parent(&*self.obj());
            }
        }

        fn dispose(&self) {
            for line in &self.lines {
                line.unparent();
            }
        }
    }

    impl WidgetImpl for Hero {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let sizes = self.sizes();
            if orientation == gtk::Orientation::Vertical {
                let full = place(&sizes, 0.0, 0.0).1 as i32;
                (full, full, -1, -1)
            } else {
                // Pinned over the pane, so a long name never sets the pane's width.
                (0, sizes.iter().map(|s| s.0 as i32).max().unwrap_or(0), -1, -1)
            }
        }

        fn size_allocate(&self, width: i32, _height: i32, _baseline: i32) {
            let sizes = self.sizes();
            let range = (place(&sizes, 0.0, 0.0).1 - place(&sizes, 0.0, 1.0).1) as i32;
            let full = self.obj().measure(gtk::Orientation::Vertical, -1).1;
            let metrics = (range, full - range);
            if self.metrics.replace(metrics) != metrics {
                if let Some(f) = self.on_metrics.borrow().as_ref() {
                    f(metrics.0, metrics.1);
                }
            }
            let p = if range > 0 { (self.scroll.get() / range as f64).clamp(0.0, 1.0) as f32 } else { 0.0 };
            for ((line, size), spot) in self.lines.iter().zip(sizes).zip(place(&sizes, width as f32, p).0) {
                line.set_opacity(spot.opacity.into());
                // A zero scale cannot be inverted; such a line is transparent anyway.
                let scale = spot.scale.max(0.01);
                let at = Point::new(spot.x.floor(), spot.y.round());
                let transform = gsk::Transform::new().translate(&at).scale(scale, scale);
                line.allocate(size.0 as i32, size.1 as i32, -1, Some(transform));
            }
        }
    }

    impl Hero {
        /// Natural width and height of each line; a hidden line takes no room.
        fn sizes(&self) -> [(f32, f32); 6] {
            std::array::from_fn(|i| {
                let (_, natural) = self.lines[i].preferred_size();
                (natural.width() as f32, natural.height() as f32)
            })
        }
    }
}

glib::wrapper! {
    pub struct Hero(ObjectSubclass<imp::Hero>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Hero {
    pub fn new() -> Self {
        let hero: Self = glib::Object::new();
        hero.add_css_class("hero");
        hero
    }

    pub fn set(&self, place: &Place, f: &Forecast) {
        let now = deg(f.current.temperature_2m);
        let mut texts = [const { String::new() }; 6];
        texts[LOC] = place.subtitle().to_uppercase();
        texts[CITY] = place.name.clone();
        texts[NOW] = format!("{now} | ");
        texts[TEMP] = now;
        texts[DESC] = sky::description(f.current.weather_code).into();
        texts[HL] = format!("H:{}  L:{}", deg(f.daily.temperature_2m_max[0]), deg(f.daily.temperature_2m_min[0]));
        for (line, text) in self.imp().lines.iter().zip(texts) {
            line.set_visible(!text.is_empty());
            line.set_text(&text);
        }
    }

    /// Follow the page: `offset` is how far it has scrolled, in pixels.
    pub fn set_scroll(&self, offset: f64) {
        let imp = self.imp();
        let range = imp.metrics.get().0 as f64;
        // Past the range the title is compact and stays as it is.
        if imp.scroll.replace(offset).min(range) != offset.min(range) {
            self.queue_allocate();
        }
    }

    /// Call `f` with the scroll distance over which the text shrinks and with the compact
    /// title's height, whenever either changes.
    pub fn connect_metrics(&self, f: impl Fn(i32, i32) + 'static) {
        self.imp().on_metrics.replace(Some(Box::new(f)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(f32, f32); 6] = [(60.0, 16.0), (80.0, 40.0), (100.0, 106.0), (30.0, 24.0), (70.0, 24.0), (90.0, 20.0)];

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn full_text_is_a_centred_stack() {
        let (spots, height) = place(&SIZES, 400.0, 0.0);
        assert_eq!(height, 206.0);
        assert_eq!(spots[TEMP], Spot { x: 150.0, y: 56.0, scale: 1.0, opacity: 1.0 });
        assert_eq!(spots[DESC], Spot { x: 165.0, y: 162.0, scale: 1.0, opacity: 1.0 });
        assert_eq!(spots[NOW].opacity, 0.0);
    }

    #[test]
    fn compact_is_a_title_and_one_line() {
        let (spots, height) = place(&SIZES, 400.0, 1.0);
        assert!(near(height, 40.0 * TITLE_1 + 24.0 * SMALL));
        assert_eq!((spots[CITY].y, spots[CITY].scale), (0.0, TITLE_1));
        for gone in [LOC, TEMP, HL] {
            assert_eq!(spots[gone].opacity, 0.0);
        }
        // "1° | Cloudy" is centred as one line.
        let (now, desc) = (30.0 * SMALL, 70.0 * SMALL);
        assert!(near(spots[NOW].x, (400.0 - now - desc) / 2.0));
        assert!(near(spots[DESC].x, spots[NOW].x + now));
        assert_eq!(spots[NOW].y, spots[DESC].y);
        assert_eq!(spots[NOW].opacity, 1.0);
    }

    #[test]
    fn height_follows_the_scroll_one_to_one() {
        let height = |p| place(&SIZES, 400.0, p).1;
        assert!(near(height(0.5), (height(0.0) + height(1.0)) / 2.0));
    }
}
