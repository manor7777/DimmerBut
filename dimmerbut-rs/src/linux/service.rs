//! The session-bus API the GNOME Shell extension (and the command-line flags) talk to.
//!
//! Complex values travel as JSON strings, which keeps the D-Bus signatures trivial and lets both sides
//! evolve without breaking each other.

use super::daemon::{Msg, Published};
use crate::settings::AppSettings;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use zbus::interface;
use zbus::object_server::SignalEmitter;

pub const BUS_NAME: &str = "io.github.manor7777.DimmerBut";
pub const PATH: &str = "/io/github/manor7777/DimmerBut";
pub const IFACE: &str = "io.github.manor7777.DimmerBut1";

#[derive(Default)]
pub struct Shared {
    pub state: String,
    pub settings: String,
    pub has_location: bool,
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.manor7777.DimmerBut.Error")]
pub enum Error {
    #[zbus(error)]
    ZBus(zbus::Error),
    /// Night mode can't be switched on until a location is set.
    NeedsLocation,
    BadSettings(String),
}

pub struct Service {
    pub tx: Sender<Msg>,
    pub shared: Arc<Mutex<Shared>>,
}

impl Service {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }

    fn shared(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[interface(name = "io.github.manor7777.DimmerBut1")]
impl Service {
    /// Everything the flyout shows, as JSON.
    fn get_state(&self) -> String {
        self.shared().state.clone()
    }

    fn get_settings(&self) -> String {
        self.shared().settings.clone()
    }

    /// Applies settings. `json` may hold just the keys that changed: they are merged onto the current ones.
    fn set_settings(&self, json: String) -> Result<(), Error> {
        let s = merge_settings(&self.shared().settings, &json).map_err(Error::BadSettings)?;
        self.send(Msg::SetSettings(Box::new(s)));
        Ok(())
    }

    fn set_level(&self, level: i32) {
        self.send(Msg::SetLevel(level));
    }

    fn step_level(&self, delta: i32) {
        self.send(Msg::StepLevel(delta));
    }

    fn set_night(&self, on: bool) -> Result<(), Error> {
        if on && !self.shared().has_location {
            return Err(Error::NeedsLocation);
        }
        self.send(Msg::SetNight(on));
        Ok(())
    }

    fn toggle_night(&self) -> Result<(), Error> {
        let on = serde_json::from_str::<serde_json::Value>(&self.shared().state).ok().and_then(|v| v["night_enabled"].as_bool()).unwrap_or(false);
        self.set_night(!on)
    }

    fn set_monitor_brightness(&self, id: String, percent: i32) {
        self.send(Msg::SetBrightness(id, percent));
    }

    fn power_off_monitor(&self, id: String) {
        self.send(Msg::PowerOff(id));
    }

    fn set_suppress_power_warning(&self, suppress: bool) {
        self.send(Msg::SetSuppressPowerWarning(suppress));
    }

    fn rescan(&self) {
        self.send(Msg::Rescan);
    }

    /// Looks a city up. Returns JSON: `{"name","latitude","longitude"}`, `{"none":true}` or `{"error":"..."}`.
    async fn geocode(&self, query: String) -> String {
        let r = blocking::unblock(move || crate::geocode::find(&query)).await;
        match r {
            Ok(Some(g)) => serde_json::json!({ "name": g.display_name, "latitude": g.latitude, "longitude": g.longitude }).to_string(),
            Ok(None) => serde_json::json!({ "none": true }).to_string(),
            Err(e) => serde_json::json!({ "error": e }).to_string(),
        }
    }

    fn quit(&self) {
        self.send(Msg::Quit);
    }

    /// Emitted with the full state JSON whenever anything visible changes.
    #[zbus(signal)]
    pub async fn state_changed(emitter: &SignalEmitter<'_>, state: String) -> zbus::Result<()>;
}

/// `current` (full settings JSON) overlaid with the keys present in `changes`.
fn merge_settings(current: &str, changes: &str) -> Result<AppSettings, String> {
    let mut base: serde_json::Value = serde_json::from_str(current).unwrap_or_else(|_| serde_json::json!({}));
    let delta: serde_json::Value = serde_json::from_str(changes).map_err(|e| e.to_string())?;
    let (Some(b), Some(d)) = (base.as_object_mut(), delta.as_object()) else {
        return Err("settings must be a JSON object".into());
    };
    for (k, v) in d {
        b.insert(k.clone(), v.clone());
    }
    serde_json::from_value(base).map_err(|e| e.to_string())
}

/// Stores the new snapshot and emits `StateChanged`.
pub fn publish(conn: &zbus::blocking::Connection, shared: &Mutex<Shared>, p: &Published) {
    {
        let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
        g.state = p.state.clone();
        g.settings = p.settings.clone();
        g.has_location = p.has_location;
    }
    if let Ok(emitter) = SignalEmitter::new(conn.inner(), PATH) {
        let _ = zbus::block_on(Service::state_changed(&emitter, p.state.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_partial_changes() {
        let cur = serde_json::to_string(&AppSettings::default()).unwrap();
        let s = merge_settings(&cur, r#"{"DayKelvin": 5000, "NightEnabled": true}"#).unwrap();
        assert_eq!(s.day_kelvin, 5000);
        assert!(s.night_enabled);
        assert_eq!(s.sunset_kelvin, AppSettings::default().sunset_kelvin);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(merge_settings("{}", "[1]").is_err());
        assert!(merge_settings("{}", "nope").is_err());
        assert!(merge_settings("{}", r#"{"DayKelvin": "warm"}"#).is_err());
    }
}
