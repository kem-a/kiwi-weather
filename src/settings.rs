//! User preferences in `settings.json`, and the one-time move from the old `weather-frog` folders.

use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// °F, mph, inches, miles and inHg instead of metric.
    pub imperial: bool,
    /// The desktop's own look in light or dark instead of the sky: Adwaita, or Plasma on KDE.
    pub adwaita: bool,
    /// Moving rain, snow, clouds and stars behind the forecast.
    pub animations: bool,
    /// Show "My Location" from the system location service.
    pub location: bool,
    /// Weather as a tray icon in the panel.
    pub top_bar: bool,
    /// Keep running when the window is closed.
    pub background: bool,
    /// Start hidden at login (an XDG autostart entry).
    pub autostart: bool,
    /// The next hours in GNOME's date menu, drawn by the Kiwi extension (kiwi@kemma).
    pub date_menu: bool,
    /// What the date menu shows: "temperature", "precipitation" or "wind".
    pub calendar_metric: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            imperial: false,
            adwaita: false,
            animations: true,
            location: false,
            top_bar: false,
            background: false,
            autostart: false,
            date_menu: false,
            calendar_metric: "temperature".into(),
        }
    }
}

/// Missing or unreadable settings fall back to the defaults.
pub fn load(dir: &Path) -> Settings {
    fs::read_to_string(dir.join("settings.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Written to a temporary file and renamed, so a crash never leaves half a file.
pub fn save(dir: &Path, s: &Settings) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join("settings.json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(s).unwrap())?;
    fs::rename(tmp, dir.join("settings.json"))
}

/// Copy files from the old folder into the new one, once: only when the new folder has none
/// of them yet. The old folder is left as it is.
pub fn migrate(old: &Path, new: &Path) -> io::Result<usize> {
    let Ok(entries) = fs::read_dir(old) else { return Ok(0) };
    if new.exists() && fs::read_dir(new)?.next().is_some() {
        return Ok(0);
    }
    fs::create_dir_all(new)?;
    let mut copied = 0;
    for e in entries.flatten() {
        if e.file_type()?.is_file() {
            fs::copy(e.path(), new.join(e.file_name()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("kiwi-settings-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn defaults_for_missing_partial_and_corrupt_files() {
        let d = temp("load");
        assert_eq!(load(&d), Settings::default());
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("settings.json"), r#"{"imperial": true}"#).unwrap();
        let s = load(&d);
        assert!(s.imperial && !s.adwaita && !s.location && s.animations);
        fs::write(d.join("settings.json"), "{not json").unwrap();
        assert_eq!(load(&d), Settings::default());
        let mut s = Settings::default();
        s.top_bar = true;
        save(&d, &s).unwrap();
        assert_eq!(load(&d), s);
        assert!(!d.join("settings.json.tmp").exists());
    }

    #[test]
    fn migration_copies_once_and_keeps_the_old_folder() {
        let (old, new) = (temp("old"), temp("new"));
        assert_eq!(migrate(&old, &new).unwrap(), 0, "neither");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("places.json"), "[]").unwrap();
        fs::write(old.join("history-1,2-2016-2025.json"), "{}").unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 2, "old only");
        assert!(new.join("places.json").exists() && old.join("places.json").exists());
        fs::write(old.join("places.json"), "[1]").unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 0, "both: new wins");
        assert_eq!(fs::read_to_string(new.join("places.json")).unwrap(), "[]");
    }
}
