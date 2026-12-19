use gtk::glib;
use std::ffi::{CString, c_char};
use std::path::{Path, PathBuf};

pub const GETTEXT_PACKAGE: &str = "kiwi-weather";

unsafe extern "C" {
    fn bindtextdomain(domain: *const c_char, dir: *const c_char) -> *mut c_char;
    fn bind_textdomain_codeset(domain: *const c_char, codeset: *const c_char) -> *mut c_char;
    fn textdomain(domain: *const c_char) -> *mut c_char;
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

fn setlocale(locale: &str) -> bool {
    let l = cstr(locale);
    unsafe { !libc::setlocale(libc::LC_ALL, l.as_ptr()).is_null() }
}

pub fn init_i18n() {
    // Runs first in main, before any other thread exists
    if !setlocale("") {
        let fallback = if setlocale("C.UTF-8") { "C.UTF-8" } else { setlocale("C"); "C" };
        unsafe {
            glib::setenv("LC_ALL", fallback, true).ok();
            glib::setenv("LANG", fallback, true).ok();
        }
    }

    let domain = cstr(GETTEXT_PACKAGE);
    let codeset = cstr("UTF-8");
    unsafe {
        // Unbound, gettext uses its default, /usr/share/locale
        if let Some(dir) = locale_dir() {
            let dir = cstr(&dir.to_string_lossy());
            bindtextdomain(domain.as_ptr(), dir.as_ptr());
        }
        bind_textdomain_codeset(domain.as_ptr(), codeset.as_ptr());
        textdomain(domain.as_ptr());
    }
}

fn locale_dir() -> Option<PathBuf> {
    // Check next to the running binary first. This covers local installs
    // and both AppImage layouts without trusting an inherited APPDIR.
    if let Ok(exe) = std::fs::read_link("/proc/self/exe") {
        let local = exe.parent()?.join("../share/locale");
        if local.is_dir() {
            return Some(local);
        }
    }

    if let Some(appdir) = std::env::var_os("APPDIR").filter(|a| !a.is_empty()) {
        let appdir = Path::new(&appdir);
        for dir in [appdir.join("share/locale"), appdir.join("usr/share/locale")] {
            if dir.is_dir() {
                return Some(dir);
            }
        }
    }

    // `cargo run`: build.rs compiles the .po files here
    Some(PathBuf::from(concat!(env!("OUT_DIR"), "/locale"))).filter(|d| d.is_dir())
}

pub fn gettext(msgid: &str) -> String {
    glib::dgettext(Some(GETTEXT_PACKAGE), msgid).to_string()
}

// GLib's Q_(): in "context|text" the context only tells apart identical
// English words, such as Sun the weekday and Sun the star. Translations leave
// it out.
pub fn gettext_q(msgid: &str) -> String {
    glib::dpgettext(Some(GETTEXT_PACKAGE), msgid, 0).to_string()
}

// The singular or a plural form for `n`, with %s replaced by `n`
pub fn ngettext(msgid: &str, plural: &str, n: u32) -> String {
    let format = glib::dngettext(Some(GETTEXT_PACKAGE), msgid, plural, n.into());
    format.replace("%s", &n.to_string())
}

// gettext with %s placeholders filled in order. %1$s, %2$s pick an argument
// by number, so a translation can change their order.
pub fn i18n_f(msgid: &str, args: &[&str]) -> String {
    let format = gettext(msgid);
    let mut next = args.iter();
    let mut result = String::with_capacity(format.len());
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut probe = chars.clone();
            let n: String = std::iter::from_fn(|| probe.next_if(char::is_ascii_digit)).collect();
            if !n.is_empty() && probe.next_if_eq(&'$').is_some() && probe.next_if(|&c| c == 's' || c == 'd').is_some() {
                chars = probe;
                let arg = n.parse::<usize>().ok().and_then(|n| args.get(n.wrapping_sub(1)));
                result.push_str(arg.copied().unwrap_or(""));
                continue;
            }
            match chars.peek() {
                Some('s') | Some('d') => {
                    chars.next();
                    result.push_str(next.next().copied().unwrap_or(""));
                    continue;
                }
                Some('%') => {
                    chars.next();
                    result.push('%');
                    continue;
                }
                _ => {}
            }
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders() {
        assert_eq!(i18n_f("%s to %s", &["1", "2"]), "1 to 2");
        assert_eq!(i18n_f("%2$s, %1$s", &["a", "b"]), "b, a");
        assert_eq!(i18n_f("50%%", &[]), "50%");
    }

    #[test]
    fn untranslated() {
        assert_eq!(gettext_q("weekday|Sun"), "Sun");
        assert_eq!(ngettext("%s day", "%s days", 1), "1 day");
        assert_eq!(ngettext("%s day", "%s days", 13), "13 days");
    }
}
