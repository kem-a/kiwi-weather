//! Saved cities: identity, list rules and storage.

use crate::api::Place;
use std::{fs, io, path::Path};

pub fn key(p: &Place) -> String {
    // "My Location" gets its own key, so it never shares caches with a saved city at the same spot.
    format!("{}{:.3},{:.3}", if p.here { "here:" } else { "" }, p.latitude, p.longitude)
}

/// Adds `p` unless it is already saved. Returns its index and whether it is new.
pub fn add(list: &mut Vec<Place>, p: Place) -> (usize, bool) {
    match list.iter().position(|q| key(q) == key(&p)) {
        Some(i) => (i, false),
        None => {
            list.push(p);
            (list.len() - 1, true)
        }
    }
}

/// Index to select after removing index `removed` from a list that now has `len` items.
pub fn neighbor(removed: usize, len: usize) -> Option<usize> {
    (len > 0).then(|| removed.min(len - 1))
}

/// Moves the city at `from` into slot `to`; the cities in between shift by one.
pub fn move_to(list: &mut Vec<Place>, from: usize, to: usize) {
    let p = list.remove(from);
    list.insert(to, p);
}

/// What a sidebar row shows: the pinned "My Location" row comes first when present.
#[derive(Debug, PartialEq, Eq)]
pub enum Row {
    MyLocation,
    City(usize),
}

pub fn row_kind(row: usize, has_location: bool) -> Row {
    match (has_location, row) {
        (true, 0) => Row::MyLocation,
        (true, r) => Row::City(r - 1),
        (false, r) => Row::City(r),
    }
}

/// The sidebar row of city number `city`.
pub fn city_row(city: usize, has_location: bool) -> usize {
    city + usize::from(has_location)
}

pub fn load(dir: &Path) -> Vec<Place> {
    if let Ok(s) = fs::read_to_string(dir.join("places.json")) {
        return serde_json::from_str(&s).unwrap_or_default();
    }
    // v1 stored a single city.
    fs::read_to_string(dir.join("place.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .into_iter()
        .collect()
}

pub fn save(dir: &Path, list: &[Place]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("places.json"), serde_json::to_string_pretty(list).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, lat: f64) -> Place {
        Place { name: name.into(), latitude: lat, longitude: 24.1, country: None, admin1: None, here: false }
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("weather-frog-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn add_skips_duplicates() {
        let mut v = vec![];
        assert_eq!(add(&mut v, place("Riga", 56.946)), (0, true));
        assert_eq!(add(&mut v, place("Oslo", 59.91)), (1, true));
        assert_eq!(add(&mut v, place("Rīga", 56.9461)), (0, false));
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn my_location_never_shares_a_key_with_a_city() {
        let city = place("Riga", 56.95);
        let here = Place { here: true, ..city.clone() };
        assert_ne!(key(&city), key(&here));
    }

    #[test]
    fn rows_with_and_without_location() {
        assert_eq!(row_kind(0, false), Row::City(0));
        assert_eq!(row_kind(0, true), Row::MyLocation);
        assert_eq!(row_kind(2, true), Row::City(1));
        assert_eq!(city_row(1, true), 2);
        assert_eq!(city_row(1, false), 1);
    }

    #[test]
    fn neighbor_after_remove() {
        assert_eq!(neighbor(0, 2), Some(0));
        assert_eq!(neighbor(2, 2), Some(1));
        assert_eq!(neighbor(0, 0), None);
    }

    #[test]
    fn move_to_takes_the_slot() {
        let names = |v: &[Place]| v.iter().map(|p| p.name.as_str()).collect::<String>();
        let mut v = vec![place("A", 1.0), place("B", 2.0), place("C", 3.0)];
        move_to(&mut v, 0, 2);
        assert_eq!(names(&v), "BCA");
        move_to(&mut v, 2, 1);
        assert_eq!(names(&v), "BAC");
        move_to(&mut v, 1, 1);
        assert_eq!(names(&v), "BAC");
    }

    #[test]
    fn loads_v1_single_city_then_saves_list() {
        let d = temp_dir("migrate");
        fs::write(d.join("place.json"), serde_json::to_string(&place("Riga", 56.946)).unwrap()).unwrap();
        let v = load(&d);
        assert_eq!(v.len(), 1);
        save(&d, &[place("Riga", 56.946), place("Oslo", 59.91)]).unwrap();
        assert_eq!(load(&d).len(), 2);
        assert!(load(&temp_dir("empty")).is_empty());
    }
}
