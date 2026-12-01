//! The daemon's brain: settings, the dimming controller, the monitor list and the dim schedule.
//! It runs on one thread and is driven by `Msg`s (D-Bus calls, timers, finished monitor scans).
//! Mirrors the Windows `App`, minus everything that draws.

use super::monitors::{self, MonitorInfo};
use crate::dim::DimController;
use crate::nightmode;
use crate::settings::{AppSettings, MAX_LEVEL, STEP};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub enum Msg {
    SetLevel(i32),
    StepLevel(i32),
    SetNight(bool),
    SetBrightness(String, i32),
    PowerOff(String),
    SetSuppressPowerWarning(bool),
    Rescan,
    SetSettings(Box<AppSettings>),
    ScanDone(u32, monitors::Scan),
    Resume,
    Quit,
}

pub struct Daemon {
    pub settings: AppSettings,
    dim: DimController,
    monitors: Vec<MonitorInfo>,
    detecting: bool,
    hint: String,
    token: u32,
    tx: Sender<Msg>,
    /// Dim schedule state: last position applied, whether a scan was started for it, and the last
    /// (brightness, monitor count) written to hardware.
    sched_f: f64,
    sched_scanned: bool,
    sched_hw: Option<(i32, usize)>,
}

/// What the loop publishes after handling a message.
pub struct Published {
    pub state: String,
    pub settings: String,
    pub has_location: bool,
}

impl Daemon {
    pub fn new(settings: AppSettings, tx: Sender<Msg>) -> Self {
        let dim = DimController::new(&settings);
        Self { settings, dim, monitors: Vec::new(), detecting: false, hint: String::new(), token: 0, tx, sched_f: 0.0, sched_scanned: false, sched_hw: None }
    }

    pub fn publish(&self) -> Published {
        let s = &self.settings;
        let g = self.dim.gains();
        let mons: Vec<Value> = self
            .monitors
            .iter()
            .map(|m| json!({ "id": m.id, "kind": m.kind.as_str(), "name": m.name, "percent": m.percent, "power": m.supports_power() }))
            .collect();
        let state = json!({
            "level": self.dim.level(),
            "effective_level": self.dim.effective_level(s),
            "dimming_enabled": s.dimming_enabled,
            "max_level": MAX_LEVEL,
            "step": STEP,
            "night_enabled": s.night_enabled,
            "night_kelvin": self.dim.night_kelvin(s).round(),
            "has_location": s.has_location,
            "gains": [g[0], g[1], g[2]],
            "monitors": mons,
            "detecting": self.detecting,
            "hint": self.hint,
            "show_hardware_brightness": s.show_hardware_brightness,
            "show_power_control": s.show_power_control,
            "suppress_power_warning": s.suppress_power_warning,
        });
        Published { state: state.to_string(), settings: serde_json::to_string(s).unwrap_or_default(), has_location: s.has_location }
    }

    // -----------------------------------------------------------------------------------------------
    // Monitors
    // -----------------------------------------------------------------------------------------------

    fn begin_detect(&mut self) {
        self.token = self.token.wrapping_add(1);
        let (token, tx) = (self.token, self.tx.clone());
        std::thread::spawn(move || {
            let scan = monitors::enumerate();
            let _ = tx.send(Msg::ScanDone(token, scan));
        });
    }

    fn rescan(&mut self) {
        self.detecting = self.monitors.is_empty() && self.settings.show_hardware_brightness;
        if self.settings.show_hardware_brightness {
            self.begin_detect();
        }
    }

    // -----------------------------------------------------------------------------------------------
    // Dim schedule
    // -----------------------------------------------------------------------------------------------

    /// Eases brightness along the dim schedule: monitor brightness when a controller exists, otherwise
    /// extra dimming. Idle (and leaves manual changes alone) while outside the schedule.
    fn schedule_tick(&mut self) {
        let s = &self.settings;
        let f = if s.sched_enabled { nightmode::schedule_factor(s, chrono::Local::now()) } else { 0.0 };
        if f <= 0.0 && self.sched_f <= 0.0 {
            return;
        }
        if self.monitors.is_empty() && !self.sched_scanned {
            // No scan has finished yet: look for controllers first.
            self.sched_scanned = true;
            self.begin_detect();
            return;
        }
        let (day, night) = (s.sched_day_brightness, s.sched_night_brightness);
        let target = day as f64 + (night - day) as f64 * f;
        if self.monitors.is_empty() {
            let dim = ((1.0 - target / day as f64) * 100.0) as f32;
            self.dim.set_schedule_dim(&self.settings, dim);
        } else {
            self.dim.set_schedule_dim(&self.settings, 0.0);
            let b = target.round() as i32;
            let key = (b, self.monitors.len());
            if self.sched_hw != Some(key) {
                self.sched_hw = Some(key);
                for m in &mut self.monitors {
                    if m.percent != b {
                        m.request_brightness(b);
                    }
                }
            }
        }
        self.sched_f = f;
        if f <= 0.0 {
            self.sched_hw = None;
        }
    }

    fn reapply(&mut self) {
        self.schedule_tick();
        self.dim.apply(&self.settings);
    }

    // -----------------------------------------------------------------------------------------------
    // Messages
    // -----------------------------------------------------------------------------------------------

    /// Returns false when the daemon should exit.
    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::SetLevel(v) => {
                self.dim.set_level(&mut self.settings, v);
            }
            Msg::StepLevel(d) => {
                let v = self.dim.level() + d;
                self.dim.set_level(&mut self.settings, v);
            }
            Msg::SetNight(on) => {
                self.dim.set_night(&mut self.settings, on);
            }
            Msg::SetBrightness(id, pct) => {
                if let Some(m) = self.monitors.iter_mut().find(|m| m.id == id) {
                    m.request_brightness(pct);
                }
            }
            Msg::PowerOff(id) => {
                if let Some(m) = self.monitors.iter().find(|m| m.id == id) {
                    m.set_power(4); // DPM off
                }
            }
            Msg::SetSuppressPowerWarning(v) => {
                self.settings.suppress_power_warning = v;
                self.settings.save();
            }
            Msg::Rescan | Msg::Resume => self.rescan(),
            Msg::SetSettings(new) => {
                let was_hw = self.settings.show_hardware_brightness;
                self.settings = *new;
                self.settings.sanitize();
                if !self.settings.save() {
                    crate::log_line("could not save settings.json");
                }
                self.sched_scanned = false;
                self.sched_hw = None;
                if !self.settings.sched_enabled {
                    // switched off mid-schedule: drop any software dimming it added
                    self.sched_f = 0.0;
                    self.dim.set_schedule_dim(&self.settings, 0.0);
                }
                self.dim.apply(&self.settings);
                if self.settings.show_hardware_brightness && !was_hw {
                    self.rescan();
                }
            }
            Msg::ScanDone(token, scan) => {
                // A stale scan: dropping it drops its monitors, which stops their writer threads.
                if token == self.token {
                    self.monitors = scan.monitors;
                    self.hint = scan.hint;
                    self.detecting = false;
                    self.sched_hw = None;
                }
            }
            Msg::Quit => return false,
        }
        true
    }

    /// Runs until `Quit`. `on_change` is called with the published state whenever it differs.
    pub fn run(&mut self, rx: Receiver<Msg>, mut on_change: impl FnMut(&Published)) {
        let mut last = self.publish();
        on_change(&last);
        self.rescan();

        let tick = Duration::from_secs(2);
        let mut next_tick = Instant::now() + tick;
        let mut next_poll = Instant::now() + self.poll_interval();
        loop {
            let now = Instant::now();
            let wake = if self.polling() { next_tick.min(next_poll) } else { next_tick };
            let msg = match rx.recv_timeout(wake.saturating_duration_since(now)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if msg.is_some_and(|m| !self.handle(m)) {
                self.dim.shutdown();
                let p = self.publish();
                on_change(&p);
                return;
            }
            let now = Instant::now();
            if now >= next_tick {
                self.reapply();
                next_tick = now + tick;
            }
            if self.polling() && now >= next_poll {
                self.begin_detect();
                next_poll = now + self.poll_interval();
            }
            let p = self.publish();
            if p.state != last.state || p.settings != last.settings {
                on_change(&p);
                last = p;
            }
        }
    }

    fn polling(&self) -> bool {
        self.settings.auto_poll_monitors && self.settings.show_hardware_brightness
    }

    fn poll_interval(&self) -> Duration {
        Duration::from_secs(self.settings.poll_interval_seconds.max(5) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn daemon() -> Daemon {
        let (tx, _rx) = channel();
        let mut s = AppSettings::default();
        s.show_hardware_brightness = false;
        Daemon::new(s, tx)
    }

    fn state(d: &Daemon) -> Value {
        serde_json::from_str(&d.publish().state).unwrap()
    }

    #[test]
    fn dim_level_sets_gains() {
        let mut d = daemon();
        d.settings.dimming_enabled = true;
        d.handle(Msg::SetLevel(50));
        let s = state(&d);
        assert_eq!(s["level"], 50);
        assert!((s["gains"][0].as_f64().unwrap() - 0.5).abs() < 1e-6);
        d.handle(Msg::SetLevel(0));
        assert_eq!(state(&d)["gains"][1].as_f64().unwrap(), 1.0);
    }

    #[test]
    fn step_clamps_to_max() {
        let mut d = daemon();
        d.handle(Msg::StepLevel(1000));
        assert_eq!(state(&d)["level"], MAX_LEVEL);
        d.handle(Msg::StepLevel(-1000));
        assert_eq!(state(&d)["level"], 0);
    }

    #[test]
    fn quit_stops_and_restores_screen() {
        let mut d = daemon();
        d.handle(Msg::SetLevel(40));
        assert!(!d.handle(Msg::Quit));
    }
}
