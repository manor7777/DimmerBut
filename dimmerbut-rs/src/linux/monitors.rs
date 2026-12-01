//! Hardware brightness / power on Linux: DDC/CI for external monitors and the backlight for laptop panels.
//! Every monitor owns a small writer thread that debounces slider drags, so the daemon never blocks on
//! slow DDC/CI traffic. Mirrors the Windows `monitors` module.

use super::backlight::{self, Backlight, Logind};
use super::ddc::{self, Bus};
use super::edid;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MonitorKind {
    Ddc,
    Backlight,
    /// Pretend display for testing without hardware (`DIMMERBUT_FAKE_MONITORS=N`).
    Fake,
}

impl MonitorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MonitorKind::Ddc => "ddc",
            MonitorKind::Backlight => "backlight",
            MonitorKind::Fake => "fake",
        }
    }
}

enum Cmd {
    Brightness(i32),
    Power(u32),
}

pub struct MonitorInfo {
    pub id: String,
    pub kind: MonitorKind,
    pub name: String,
    pub tag: String,
    pub percent: i32,
    tx: Sender<Cmd>,
}

enum Handle {
    Ddc { bus: Bus, max: u16 },
    Backlight(Backlight),
    Fake(String),
}

impl MonitorInfo {
    fn new(id: String, kind: MonitorKind, name: String, tag: String, percent: i32, handle: Handle) -> Self {
        let (tx, rx) = channel();
        let label = id.clone();
        std::thread::spawn(move || worker(label, handle, rx));
        Self { id, kind, name, tag, percent, tx }
    }

    pub fn supports_power(&self) -> bool {
        matches!(self.kind, MonitorKind::Ddc | MonitorKind::Fake)
    }

    /// Updates local state immediately for UI responsiveness; the hardware write is debounced.
    pub fn request_brightness(&mut self, percent: i32) {
        let p = percent.clamp(0, 100);
        self.percent = p;
        let _ = self.tx.send(Cmd::Brightness(p));
    }

    /// VCP 0xD6 power mode (4 = DPM off).
    pub fn set_power(&self, mode: u32) {
        if self.supports_power() {
            let _ = self.tx.send(Cmd::Power(mode));
        }
    }
}

fn worker(label: String, mut handle: Handle, rx: Receiver<Cmd>) {
    let mut logind = Logind::default();
    while let Ok(first) = rx.recv() {
        let mut pending: Option<i32> = None;
        let mut power: Option<u32> = None;
        let mut disconnected = false;
        match first {
            Cmd::Brightness(p) => pending = Some(p),
            Cmd::Power(m) => power = Some(m),
        }
        // Coalesce a burst of slider moves into one write.
        while power.is_none() && !disconnected {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(Cmd::Brightness(p)) => pending = Some(p),
                Ok(Cmd::Power(m)) => power = Some(m),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => disconnected = true,
            }
        }
        if let Some(p) = pending {
            match &mut handle {
                Handle::Ddc { bus, max } => {
                    let raw = (*max as f64 * p as f64 / 100.0).round() as u16;
                    if let Err(e) = bus.set_vcp(ddc::VCP_BRIGHTNESS, raw) {
                        crate::log_line(&format!("{label}: setting brightness failed: {e}"));
                    }
                }
                Handle::Backlight(b) => b.set_percent(p, &mut logind),
                Handle::Fake(n) => eprintln!("[fake {n}] brightness -> {p}"),
            }
        }
        if let Some(m) = power {
            match &mut handle {
                Handle::Ddc { bus, .. } => {
                    if let Err(e) = bus.set_vcp(ddc::VCP_POWER_MODE, m as u16) {
                        crate::log_line(&format!("{label}: power command failed: {e}"));
                    }
                }
                Handle::Fake(n) => eprintln!("[fake {n}] power -> {m}"),
                Handle::Backlight(_) => {}
            }
        }
        if disconnected {
            break;
        }
    }
}

// ---------------------------------------------------------------------------------------------------
// Enumeration
// ---------------------------------------------------------------------------------------------------

pub struct Scan {
    pub monitors: Vec<MonitorInfo>,
    /// One-line explanation shown when nothing could be controlled (empty if there is nothing useful to say).
    pub hint: String,
    /// Detailed notes for `--diagnose`.
    pub notes: Vec<String>,
}

/// Blocking: call from a worker thread.
pub fn enumerate() -> Scan {
    let mut notes = Vec::new();
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    let mut hint = String::new();

    if let Some(n) = std::env::var("DIMMERBUT_FAKE_MONITORS").ok().and_then(|v| v.parse::<usize>().ok()) {
        for i in 0..n {
            let name = format!("Fake display {}", i + 1);
            monitors.push(MonitorInfo::new(format!("fake:{i}"), MonitorKind::Fake, name.clone(), format!("FAKE-{i}"), 40 + 10 * i as i32, Handle::Fake(name)));
        }
        return Scan { monitors, hint, notes };
    }

    let buses = ddc::candidate_buses();
    if buses.is_empty() {
        let loaded = std::path::Path::new("/sys/module/i2c_dev").exists();
        notes.push(format!("no usable i2c buses (i2c-dev module {})", if loaded { "is loaded" } else { "is NOT loaded" }));
        if !loaded {
            hint = "External monitors need the i2c-dev kernel module (sudo modprobe i2c-dev).".into();
        }
    }
    let (mut denied, mut probed) = (0, 0);
    for path in buses {
        let mut bus = match Bus::open(&path) {
            Ok(b) => b,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    denied += 1;
                }
                notes.push(format!("{}: cannot open ({e})", path.display()));
                continue;
            }
        };
        probed += 1;
        let Some(edid_bytes) = bus.read_edid() else {
            notes.push(format!("{}: no display EDID", path.display()));
            continue;
        };
        let name = edid::display_name(&edid_bytes).unwrap_or_else(|| "Display".into());
        match bus.get_vcp(ddc::VCP_BRIGHTNESS) {
            Ok(v) if v.max > 0 => {
                let pct = ((v.current as f64 * 100.0 / v.max as f64).round() as i32).clamp(0, 100);
                notes.push(format!("{}: {name}: brightness {}/{} (DDC/CI ok)", path.display(), v.current, v.max));
                monitors.push(MonitorInfo::new(format!("ddc:{}", path.display()), MonitorKind::Ddc, name, edid::tag(&edid_bytes), pct, Handle::Ddc { bus, max: v.max }));
            }
            Ok(_) => notes.push(format!("{}: {name}: reports a zero brightness range", path.display())),
            Err(e) => notes.push(format!("{}: {name}: DDC/CI brightness read failed ({e}); enable DDC/CI in the monitor's menu", path.display())),
        }
    }
    if denied > 0 && probed == 0 {
        hint = "No permission to use /dev/i2c-*. Log out and back in after installing, or add yourself to the i2c group.".into();
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    for m in &monitors {
        *counts.entry(m.name.clone()).or_default() += 1;
    }
    for m in &mut monitors {
        if counts[&m.name] > 1 && !m.tag.is_empty() {
            m.name = format!("{} ({})", m.name, m.tag);
        }
    }

    match backlight::find() {
        Some(bl) => match bl.percent() {
            Some(pct) => {
                notes.push(format!("backlight {}: {pct}% (max {})", bl.name, bl.max));
                monitors.push(MonitorInfo::new(format!("backlight:{}", bl.name), MonitorKind::Backlight, "Built-in display".into(), String::new(), pct, Handle::Backlight(bl)));
            }
            None => notes.push(format!("backlight {}: cannot read brightness", bl.name)),
        },
        None => notes.push("no backlight device".into()),
    }
    Scan { monitors, hint, notes }
}
