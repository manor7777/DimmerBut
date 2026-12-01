//! Watches systemd-logind for suspend/resume so the monitor list is refreshed after the machine wakes
//! (displays have usually been power-cycled by then).

use super::daemon::Msg;
use std::sync::mpsc::Sender;

pub fn watch_resume(tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let Ok(conn) = zbus::blocking::Connection::system() else { return };
        let Ok(proxy) = zbus::blocking::Proxy::new(&conn, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager") else { return };
        let Ok(signals) = proxy.receive_signal("PrepareForSleep") else { return };
        for sig in signals {
            // PrepareForSleep(false) fires when the machine has just woken up.
            if let Ok(false) = sig.body().deserialize::<bool>() {
                // give the displays a moment to come back before probing them
                std::thread::sleep(std::time::Duration::from_secs(3));
                if tx.send(Msg::Resume).is_err() {
                    return;
                }
            }
        }
    });
}

/// Quits when the session bus goes away (its daemon died or the session ended), so the service never
/// outlives the login it belongs to.
pub fn watch_bus(conn: zbus::blocking::Connection, tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let mut failures = 0;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            let ping = conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "GetNameOwner", &(super::service::BUS_NAME,));
            match ping {
                Ok(_) => failures = 0,
                Err(_) => {
                    failures += 1;
                    if failures >= 2 {
                        let _ = tx.send(Msg::Quit);
                        return;
                    }
                }
            }
        }
    });
}
