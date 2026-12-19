# <img width="48" height="48" alt="Kiwi Weather" src="data/icons/hicolor/scalable/apps/com.github.KiwiWeather.svg" /> Kiwi Weather

<!-- Core project info -->
[![Download](https://img.shields.io/badge/Download-latest-blue)](https://github.com/kem-a/kiwi-weather/releases/latest)
[![Release](https://img.shields.io/github/v/release/kem-a/kiwi-weather?semver)](https://github.com/kem-a/kiwi-weather/releases/latest)
[![License](https://img.shields.io/github/license/kem-a/kiwi-weather)](https://github.com/kem-a/kiwi-weather/blob/main/LICENSE)
[![AnyLinux](https://img.shields.io/badge/AnyLinux-compatible-green?logo=linux&logoColor=white)](https://pkgforge-dev.github.io/Anylinux-AppImages/)
![GTK 4](https://img.shields.io/badge/GTK-4-blue?logo=gtk)
![Rust](https://img.shields.io/badge/Rust-language-orange?logo=rust)
[![Stars](https://img.shields.io/github/stars/kem-a/kiwi-weather?style=social)](https://github.com/kem-a/kiwi-weather/stargazers)

A weather app for the Linux desktop, written in Rust with GTK 4 and libadwaita. The layout follows macOS Weather: a grid of cards over a sky that moves with the current conditions.

> This AppImage bundles everything and it should work on any Linux distro, including old and musl-based ones.

Kiwi Weather doesn't require FUSE to run, thanks to the [uruntime](https://github.com/VHSgunzo/uruntime)

## Preview

<img width="800" height="739" alt="snowing" src="https://github.com/user-attachments/assets/223ca2ac-64ef-41e8-8b0b-de41afa59480" />

## Top bar and date menu

On KDE Plasma, "Show in Top Bar" puts the current conditions and temperature in the system tray.

GNOME has no tray of its own. With the [Kiwi (is not Apple)](https://extensions.gnome.org/extension/8276/kiwi-is-not-apple/) extension installed, Kiwi Weather gets a top bar button with the icon and temperature. It can also replace GNOME's weather section in the date menu with the next five hours of temperature, precipitation or wind. Without Kiwi, a tray extension such as `AppIndicator Support` or `Better Tray Icons` is enough for the top bar icon.

Both options are in Preferences. While the top bar icon is on, closing the window keeps the app running.

## Installing

Kiwi Weather ships as an [AppImage](https://github.com/kem-a/kiwi-weather/releases). Download it, enable execute and run it or use [AppManager](https://github.com/kem-a/AppManager) to seemlesly integrate with your linux desktop.

## Development

You need Rust 1.92 or newer, plus GTK 4.14+ and libadwaita 1.7+ with their development files:

```sh
sudo dnf install gtk4-devel libadwaita-devel        # Fedora
sudo apt install libgtk-4-dev libadwaita-1-dev      # Debian, Ubuntu
sudo pacman -S gtk4 libadwaita                      # Arch
```

Then run it straight from the source tree:

```sh
git clone https://github.com/kem-a/kiwi-weather.git
cd kiwi-weather
cargo run
cargo test
```

Or build AppImages:

```sh
./scripts/make-anyimage.sh
```

This builds a portable AppImage that should run on most distributions. The build runs inside an Arch Linux container, so all you need is podman, unless you are on Arch already. The result ends up in `build-anyimage/dist/`. Put it anywhere and run it.

`scripts/make-appimage.sh` is the quick variant. It packages an existing `cargo build --release` and uses the GTK and libadwaita installed on the host.

A few environment variables help when working on the UI:

- `WF_FIXTURE=file.json` shows a saved forecast instead of calling the API. `tests/fixtures/forecast.json` is one.
- `WF_ARCHIVE_FIXTURE=file.json` does the same for the ten-year history, for example `tests/fixtures/archive-riga.json`.
- `WF_SCREENSHOT=out.png` renders the window to a PNG and quits.
- `WF_SIZE=WxH` sets the starting window size.
- `WF_FAKE_LOCATION=lat,lon` stands in for the location portal.

## Translations

The UI uses gettext. [po/README.md](po/README.md) explains the workflow. To refresh the template without touching the existing `.po` files, run `./scripts/translations.sh --pot-only`.

## Credits

Weather data by [Open-Meteo.com](https://open-meteo.com), licensed under CC BY 4.0. Weather icons from [Meteocons](https://github.com/basmilius/weather-icons) by Bas Milius, MIT licensed (see `assets/icons/LICENSE-meteocons`).
