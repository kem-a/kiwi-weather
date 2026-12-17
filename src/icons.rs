//! Meteocons (MIT, see assets/icons/LICENSE-meteocons), embedded at build time.
//! Colour "fill" icons for conditions; monochrome glyphs for card headers. Both have a variant
//! for light cards.

use gtk::{gdk, glib};
use std::{cell::RefCell, collections::HashMap};

macro_rules! icon_set {
    ($fn:ident, $dir:literal, $($name:literal),* $(,)?) => {
        pub fn $fn(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../assets/icons/", $dir, $name, ".svg"))),)*
                _ => None,
            }
        }
    };
}

icon_set!(
    bytes, "",
    "clear-day", "clear-night", "mostly-clear-day", "mostly-clear-night", "partly-cloudy-day",
    "partly-cloudy-night", "cloudy", "fog-day", "fog-night", "drizzle", "rain", "sleet", "snow",
    "thunderstorms-rain", "thunderstorms-hail",
);

icon_set!(
    mono_bytes, "mono/",
    "wind", "sunrise", "sunset", "uv-index", "thermometer", "thermometer-warmer", "raindrop",
    "humidity", "barometer", "mist", "moon-new", "moon-waxing-crescent", "moon-first-quarter",
    "moon-waxing-gibbous", "moon-full", "moon-waning-gibbous", "moon-last-quarter",
    "moon-waning-crescent",
);

thread_local! {
    /// Decoded once per icon and style (dark or not).
    static CACHE: RefCell<HashMap<(String, bool), gdk::Texture>> = RefCell::default();
    static MONO_CACHE: RefCell<HashMap<(String, bool), gdk::Texture>> = RefCell::default();
}

pub fn is_dark() -> bool {
    adw::StyleManager::default().is_dark()
}

/// Colour condition icon.
pub fn texture(name: &str) -> gdk::Texture {
    let dark = is_dark();
    CACHE.with_borrow_mut(|c| {
        c.entry((name.to_owned(), dark))
            .or_insert_with(|| {
                let svg = bytes(name).expect("unknown icon");
                if dark { svg_texture(svg) } else { svg_texture(for_light(svg).as_bytes()) }
            })
            .clone()
    })
}

/// Monochrome glyph, white or black.
pub fn mono(name: &str) -> gdk::Texture {
    let dark = is_dark();
    MONO_CACHE.with_borrow_mut(|c| {
        c.entry((name.to_owned(), dark))
            .or_insert_with(|| {
                let svg = std::str::from_utf8(mono_bytes(name).expect("unknown glyph")).expect("utf-8 svg");
                svg_texture(svg.replace("currentColor", if dark { "#FFFFFF" } else { "#000000" }).as_bytes())
            })
            .clone()
    })
}

/// The near-white of clouds and fog, and the greys that replace it on light cards.
const CLOUD_GREYS: [(&str, &str); 3] = [("#F3F7FE", "#C3CEDD"), ("#E6EFFC", "#A3B2C6"), ("#E2E8F0", "#A3B2C6")];

fn for_light(svg: &[u8]) -> String {
    let svg = std::str::from_utf8(svg).expect("utf-8 svg").to_owned();
    CLOUD_GREYS.iter().fold(svg, |s, (from, to)| s.replace(from, to))
}

fn svg_texture(svg: &[u8]) -> gdk::Texture {
    gdk::Texture::from_bytes(&glib::Bytes::from(svg)).expect("bad svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clouds_and_fog_turn_grey_on_light_cards() {
        for name in ["cloudy", "fog-day", "fog-night", "rain", "snow", "partly-cloudy-day", "thunderstorms-hail"] {
            let svg = std::str::from_utf8(bytes(name).unwrap()).unwrap();
            let light = for_light(svg.as_bytes());
            assert_ne!(light, svg, "{name}");
            assert!(CLOUD_GREYS.iter().all(|(from, _)| !light.contains(from)), "{name}");
        }
        assert_eq!(for_light(bytes("clear-day").unwrap()).as_bytes(), bytes("clear-day").unwrap());
    }
}
