use std::{env, fs, path::Path, process::Command};

// KWin title bars (src/kwin_frames.rs). The C helper needs GTK's Wayland
// backend and the KDE protocol code from wayland-scanner. Without them it
// builds as a stub that reports no KWin.
fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();
    let source = "src/kwin_decoration.c";
    let protocol = "data/protocols/server-decoration.xml";
    println!("cargo::rerun-if-changed={source}");
    println!("cargo::rerun-if-changed={protocol}");

    let probe = |name| pkg_config::Config::new().cargo_metadata(false).probe(name);
    let mut build = cc::Build::new();
    build.file(source).includes(probe("gtk4").unwrap().include_paths);

    let scanner = pkg_config::get_variable("wayland-scanner", "wayland_scanner")
        .unwrap_or_else(|_| "wayland-scanner".into());
    let header = Path::new(&out_dir).join("server-decoration-client-protocol.h");
    let code = Path::new(&out_dir).join("server-decoration-protocol.c");
    let scan = |mode, output: &Path| {
        Command::new(&scanner).args([mode, protocol]).arg(output).status().is_ok_and(|status| status.success())
    };
    let wayland = probe("gtk4-wayland").is_ok()
        && probe("wayland-client").is_ok()
        && scan("client-header", &header)
        && scan("private-code", &code);

    if wayland {
        build.define("HAVE_KWIN_DECORATION", None).file(&code).include(&out_dir);
    } else {
        println!("cargo::warning=no gtk4-wayland, wayland-client or wayland-scanner: no KWin frames");
    }
    build.compile("kwin_decoration");

    // After the static library, so the linker keeps it
    if wayland {
        pkg_config::probe_library("wayland-client").unwrap();
    }

    compile_translations(&out_dir);
}

// .mo files for `cargo run` (src/i18n.rs). The AppImage scripts build their own.
fn compile_translations(out_dir: &str) {
    println!("cargo::rerun-if-changed=po");
    let linguas = fs::read_to_string("po/LINGUAS").unwrap_or_default();
    for lang in linguas.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let po = format!("po/{lang}.po");
        if !Path::new(&po).exists() {
            continue;
        }
        let dir = Path::new(out_dir).join("locale").join(lang).join("LC_MESSAGES");
        fs::create_dir_all(&dir).unwrap();
        let built = Command::new("msgfmt").arg("-o").arg(dir.join("kiwi-weather.mo")).arg(&po).status();
        if !built.is_ok_and(|status| status.success()) {
            println!("cargo::warning=msgfmt failed for {po}: no translations in this build");
            return;
        }
    }
}
