//! Laptop panel brightness through `/sys/class/backlight`.
//!
//! Writes go through systemd-logind's `SetBrightness` so no root or udev rule is needed in a normal
//! desktop session; if logind refuses (or isn't there) we try the sysfs file directly.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Backlight {
    pub name: String,
    path: PathBuf,
    pub max: u32,
    kind: Kind,
}

/// Same preference order as GNOME and `libbacklight`: the firmware interface, then the platform driver,
/// then the raw GPU one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Firmware,
    Platform,
    Raw,
}

pub fn percent_from_raw(raw: u32, max: u32) -> i32 {
    if max == 0 {
        return 0;
    }
    ((raw as f64 * 100.0 / max as f64).round() as i32).clamp(0, 100)
}

/// Raw value for a percentage. Never 0 for a non-empty range: a fully black panel is easy to get stuck in.
pub fn raw_from_percent(pct: i32, max: u32) -> u32 {
    let raw = (max as f64 * pct.clamp(0, 100) as f64 / 100.0).round() as u32;
    raw.max(1).min(max.max(1))
}

pub fn find() -> Option<Backlight> {
    find_in(&PathBuf::from("/sys/class/backlight"))
}

fn find_in(root: &std::path::Path) -> Option<Backlight> {
    let mut best: Option<Backlight> = None;
    for e in std::fs::read_dir(root).ok()?.flatten() {
        let path = e.path();
        let read = |f: &str| std::fs::read_to_string(path.join(f)).ok().map(|s| s.trim().to_string());
        let Some(max) = read("max_brightness").and_then(|s| s.parse::<u32>().ok()).filter(|m| *m > 0) else { continue };
        let kind = match read("type").as_deref() {
            Some("firmware") => Kind::Firmware,
            Some("platform") => Kind::Platform,
            _ => Kind::Raw,
        };
        let cand = Backlight { name: e.file_name().to_string_lossy().to_string(), path, max, kind };
        let better = match &best {
            None => true,
            Some(b) => (cand.kind, &cand.name) < (b.kind, &b.name),
        };
        if better {
            best = Some(cand);
        }
    }
    best
}

impl Backlight {
    pub fn percent(&self) -> Option<i32> {
        let raw: u32 = std::fs::read_to_string(self.path.join("brightness")).ok()?.trim().parse().ok()?;
        Some(percent_from_raw(raw, self.max))
    }

    pub fn set_percent(&self, pct: i32, logind: &mut Logind) {
        let raw = raw_from_percent(pct, self.max);
        if logind.set_brightness(&self.name, raw) {
            return;
        }
        let _ = std::fs::write(self.path.join("brightness"), raw.to_string());
    }
}

/// A lazily opened system-bus connection to logind's session object.
#[derive(Default)]
pub struct Logind {
    conn: Option<zbus::blocking::Connection>,
}

impl Logind {
    fn set_brightness(&mut self, device: &str, raw: u32) -> bool {
        if self.conn.is_none() {
            self.conn = zbus::blocking::Connection::system().ok();
        }
        let Some(conn) = &self.conn else { return false };
        let r = conn.call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/session/auto",
            Some("org.freedesktop.login1.Session"),
            "SetBrightness",
            &("backlight", device, raw),
        );
        if r.is_err() {
            self.conn = None; // reconnect next time
        }
        r.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_round_trips() {
        for max in [100u32, 255, 937, 96000] {
            for pct in [0, 1, 25, 50, 99, 100] {
                let back = percent_from_raw(raw_from_percent(pct, max), max);
                assert!((back - pct).abs() <= 1, "max {max} pct {pct} back {back}");
            }
        }
    }

    #[test]
    fn never_writes_zero() {
        assert_eq!(raw_from_percent(0, 255), 1);
        assert_eq!(raw_from_percent(0, 1), 1);
        assert_eq!(raw_from_percent(100, 255), 255);
        assert_eq!(raw_from_percent(150, 255), 255);
    }

    #[test]
    fn prefers_firmware_over_raw() {
        let dir = std::env::temp_dir().join(format!("dimmerbut-bl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, kind, max) in [("intel_backlight", "raw", "937"), ("acpi_video0", "firmware", "15"), ("nvidia_0", "platform", "100")] {
            let d = dir.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("type"), kind).unwrap();
            std::fs::write(d.join("max_brightness"), max).unwrap();
            std::fs::write(d.join("brightness"), "5").unwrap();
        }
        let b = find_in(&dir).unwrap();
        assert_eq!(b.name, "acpi_video0");
        assert_eq!(b.percent(), Some(33));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
