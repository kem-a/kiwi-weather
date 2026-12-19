//! "My Location" through the XDG desktop portal (org.freedesktop.portal.Location), which asks
//! GeoClue and, where the desktop supports it, the user. City-level accuracy is requested.

use crate::i18n::gettext;
use gtk::gio::{self, prelude::*};
use gtk::glib::{self, Variant, VariantDict};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
/// Portal accuracy levels: 2 is city, enough for a forecast.
const CITY: u32 = 2;

/// Round to about 1 km, so small moves don't refetch and the position isn't stored precisely.
pub fn round(lat: f64, lon: f64) -> (f64, f64) {
    ((lat * 100.0).round() / 100.0, (lon * 100.0).round() / 100.0)
}

impl Session {
    /// Finished: it failed or never started.
    pub fn is_done(&self) -> bool {
        self.done.get()
    }
}

/// A running location session. Dropping it stops updates.
pub struct Session {
    conn: Option<gio::DBusConnection>,
    subs: RefCell<Vec<gio::SignalSubscription>>,
    handle: RefCell<Option<String>>,
    done: Cell<bool>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.subs.borrow_mut().clear();
        if let (Some(conn), Some(handle)) = (&self.conn, self.handle.borrow_mut().take()) {
            conn.call(
                Some(PORTAL),
                &handle,
                "org.freedesktop.portal.Session",
                "Close",
                None,
                None,
                gio::DBusCallFlags::NONE,
                -1,
                gio::Cancellable::NONE,
                |_| {},
            );
        }
    }
}

fn sender_part(conn: &gio::DBusConnection) -> String {
    conn.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default()
}

/// Start following the location. `update` gets rounded coordinates, or an error once (denied,
/// no portal, or no answer within a minute), after which the session is finished.
pub fn start(update: impl Fn(Result<(f64, f64), String>) + 'static) -> Rc<Session> {
    let update: Rc<dyn Fn(Result<(f64, f64), String>)> = Rc::new(update);
    let conn = match gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("location: no session bus: {e}");
            update(Err(gettext("Location services aren't available.")));
            return Rc::new(Session { conn: None, subs: RefCell::default(), handle: RefCell::default(), done: Cell::new(true) });
        }
    };
    let session = Rc::new(Session { conn: Some(conn.clone()), subs: RefCell::default(), handle: RefCell::default(), done: Cell::new(false) });
    let sender = sender_part(&conn);
    let n = glib::random_int();
    let (session_token, request_token) = (format!("kiwi_s{n}"), format!("kiwi_r{n}"));
    let session_path = format!("{PATH}/session/{sender}/{session_token}");
    let request_path = format!("{PATH}/request/{sender}/{request_token}");
    let fail = {
        let (s, update) = (Rc::downgrade(&session), update.clone());
        move |msg: String| {
            if let Some(s) = s.upgrade() {
                if !s.done.replace(true) {
                    // Unsubscribe on the next main-loop pass, not from inside a signal handler.
                    let later = Rc::downgrade(&s);
                    glib::idle_add_local_once(move || {
                        if let Some(s) = later.upgrade() {
                            s.subs.borrow_mut().clear();
                        }
                    });
                    update(Err(msg));
                }
            }
        }
    };

    // Subscribe before calling, so no signal is missed.
    let got_fix = Rc::new(Cell::new(false));
    let located = {
        let (update, got_fix, path) = (update.clone(), got_fix.clone(), session_path.clone());
        conn.subscribe_to_signal(
            Some(PORTAL),
            Some("org.freedesktop.portal.Location"),
            Some("LocationUpdated"),
            Some(PATH),
            None,
            gio::DBusSignalFlags::NONE,
            move |sig| {
                let (handle, loc) = match sig.parameters.get::<(glib::variant::ObjectPath, VariantDict)>() {
                    Some(v) => v,
                    None => return,
                };
                if handle.as_str() != path {
                    return;
                }
                let lat = loc.lookup::<f64>("Latitude").ok().flatten();
                let lon = loc.lookup::<f64>("Longitude").ok().flatten();
                if let (Some(lat), Some(lon)) = (lat, lon) {
                    got_fix.set(true);
                    update(Ok(round(lat, lon)));
                }
            },
        )
    };
    let response = {
        let fail = fail.clone();
        conn.subscribe_to_signal(
            Some(PORTAL),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            Some(&request_path),
            None,
            gio::DBusSignalFlags::NONE,
            move |sig| {
                let code = sig.parameters.child_value(0).get::<u32>().unwrap_or(2);
                if code != 0 {
                    fail(if code == 1 { gettext("Location access was denied.") } else { gettext("The location service didn't answer.") });
                }
            },
        )
    };
    session.subs.borrow_mut().extend([located, response]);

    let options = VariantDict::new(None);
    options.insert_value("session_handle_token", &session_token.to_variant());
    options.insert_value("distance-threshold", &1000u32.to_variant());
    options.insert_value("accuracy", &CITY.to_variant());
    let weak = Rc::downgrade(&session);
    let fail2 = fail.clone();
    let conn2 = conn.clone();
    conn.call(
        Some(PORTAL),
        PATH,
        "org.freedesktop.portal.Location",
        "CreateSession",
        Some(&Variant::tuple_from_iter([options.end()])),
        Some(glib::VariantTy::new("(o)").unwrap()),
        gio::DBusCallFlags::NONE,
        10_000,
        gio::Cancellable::NONE,
        move |res| {
            let Some(session) = weak.upgrade() else { return };
            let handle = match res {
                Ok(v) => v.child_value(0).str().unwrap_or_default().to_string(),
                Err(e) => {
                    eprintln!("location portal: {}", e.message());
                    return fail2(gettext("Location services aren't available."));
                }
            };
            *session.handle.borrow_mut() = Some(handle.clone());
            let start = VariantDict::new(None);
            start.insert_value("handle_token", &request_token.to_variant());
            let path = glib::variant::ObjectPath::try_from(handle).unwrap();
            let fail3 = fail2.clone();
            conn2.call(
                Some(PORTAL),
                PATH,
                "org.freedesktop.portal.Location",
                "Start",
                Some(&Variant::tuple_from_iter([path.to_variant(), "".to_variant(), start.end()])),
                Some(glib::VariantTy::new("(o)").unwrap()),
                gio::DBusCallFlags::NONE,
                10_000,
                gio::Cancellable::NONE,
                move |res| {
                    if let Err(e) = res {
                        eprintln!("location portal: {}", e.message());
                        fail3(gettext("Location services aren't available."));
                    }
                },
            );
        },
    );

    // No position within a minute counts as unavailable.
    let fail4 = fail.clone();
    glib::timeout_add_local_once(Duration::from_secs(60), move || {
        if !got_fix.get() {
            fail4(gettext("No location was found."));
        }
    });
    session
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_is_about_a_kilometre() {
        assert_eq!(round(56.94612, 24.10589), (56.95, 24.11));
        assert_eq!(round(-33.86785, 151.20732), (-33.87, 151.21));
    }
}
