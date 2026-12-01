//! Linux build: a headless daemon that owns the settings, schedule and hardware control, and exposes them
//! over the session bus. The GNOME Shell extension (`gnome-extension/`) draws the top-bar flyout, applies the
//! dim/tint as a shader on the compositor stage, grabs the hotkeys and hosts the settings window.

mod backlight;
mod daemon;
mod ddc;
mod edid;
mod monitors;
mod service;
mod session;

use crate::settings::{AppSettings, STEP};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};

const HELP: &str = "\
DimmerBut - software dimming, monitor brightness and night mode for GNOME

Usage: dimmerbut [OPTION]

  (no option), --daemon  Run the background service (normally started on demand by the shell extension)
  --increase             Dim the screen one step further
  --decrease             Dim the screen one step less
  --level N              Set the dim level (0-90)
  --toggle-night         Toggle night mode
  --settings             Open the settings window
  --diagnose             Print what DimmerBut can see: i2c buses, DDC/CI replies, backlights, extension state
  --version              Print the version
";

pub const EXTENSION_UUID: &str = "dimmerbut@manor7777.github.io";

pub fn main() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("--daemon") => run_daemon(),
        Some("--increase") => call("StepLevel", &(STEP,)),
        Some("--decrease") => call("StepLevel", &(-STEP,)),
        Some("--level") => match args.get(1).and_then(|v| v.parse::<i32>().ok()) {
            Some(n) => call("SetLevel", &(n,)),
            None => usage_error("--level needs a number"),
        },
        Some("--toggle-night") => call("ToggleNight", &()),
        Some("--settings") => open_settings(),
        Some("--diagnose") => diagnose(),
        Some("--version") | Some("-V") => {
            println!("dimmerbut {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("--help") | Some("-h") => {
            print!("{HELP}");
            0
        }
        Some(other) => usage_error(&format!("unknown option {other}")),
    }
}

fn usage_error(msg: &str) -> i32 {
    eprintln!("dimmerbut: {msg}\n\n{HELP}");
    2
}

fn run_daemon() -> i32 {
    let (tx, rx) = channel();
    let mut d = daemon::Daemon::new(AppSettings::load(), tx.clone());

    // Publish the first snapshot before the bus name appears so an early GetState never sees an empty one.
    let shared = Arc::new(Mutex::new(service::Shared::default()));
    let first = d.publish();
    {
        let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
        g.state = first.state;
        g.settings = first.settings;
        g.has_location = first.has_location;
    }

    let built = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.serve_at(service::PATH, service::Service { tx: tx.clone(), shared: shared.clone() }))
        .and_then(|b| b.build());
    let conn = match built {
        Ok(c) => c,
        Err(e) => {
            crate::log_line(&format!("could not start the D-Bus service: {e}"));
            eprintln!("dimmerbut: could not connect to the session bus: {e}");
            return 1;
        }
    };
    // Only one daemon may run: refuse (rather than queue for) a name somebody already owns.
    use zbus::fdo::RequestNameReply::{AlreadyOwner, PrimaryOwner};
    match conn.request_name_with_flags(service::BUS_NAME, zbus::fdo::RequestNameFlags::DoNotQueue.into()) {
        Ok(PrimaryOwner | AlreadyOwner) => {}
        Ok(_) | Err(zbus::Error::NameTaken) => {
            eprintln!("dimmerbut: already running");
            return 0;
        }
        Err(e) => {
            crate::log_line(&format!("could not claim {}: {e}", service::BUS_NAME));
            eprintln!("dimmerbut: could not claim the bus name: {e}");
            return 1;
        }
    }

    session::watch_resume(tx.clone());
    session::watch_bus(conn.clone(), tx);
    d.run(rx, |p| service::publish(&conn, &shared, p));
    0
}

fn call<B: serde::Serialize + zbus::zvariant::DynamicType>(method: &str, body: &B) -> i32 {
    let result = zbus::blocking::Connection::session().and_then(|c| c.call_method(Some(service::BUS_NAME), service::PATH, Some(service::IFACE), method, body));
    match result {
        Ok(_) => 0,
        Err(zbus::Error::MethodError(name, desc, _)) => {
            eprintln!("dimmerbut: {name}: {}", desc.unwrap_or_default());
            if name.as_str().ends_with("NeedsLocation") {
                eprintln!("dimmerbut: night mode needs a location first (run `dimmerbut --settings`)");
            }
            1
        }
        Err(e) => {
            eprintln!("dimmerbut: could not reach the service: {e}");
            1
        }
    }
}

fn open_settings() -> i32 {
    match std::process::Command::new("gnome-extensions").args(["prefs", EXTENSION_UUID]).status() {
        Ok(s) if s.success() => 0,
        Ok(_) => {
            eprintln!("dimmerbut: could not open the settings; is the extension installed? (gnome-extensions enable {EXTENSION_UUID})");
            1
        }
        Err(e) => {
            eprintln!("dimmerbut: could not run gnome-extensions: {e}");
            1
        }
    }
}

fn diagnose() -> i32 {
    let env = |k: &str| std::env::var(k).unwrap_or_else(|_| "(unset)".into());
    println!("DimmerBut {} diagnostics", env!("CARGO_PKG_VERSION"));
    println!("\n== Session ==");
    println!("XDG_SESSION_TYPE    {}", env("XDG_SESSION_TYPE"));
    println!("XDG_CURRENT_DESKTOP {}", env("XDG_CURRENT_DESKTOP"));
    if let Ok(o) = std::process::Command::new("gnome-shell").arg("--version").output() {
        println!("gnome-shell         {}", String::from_utf8_lossy(&o.stdout).trim());
    }
    println!("settings file       {}", crate::settings::data_folder().join("settings.json").display());

    println!("\n== Extension ==");
    match std::process::Command::new("gnome-extensions").args(["info", EXTENSION_UUID]).output() {
        Ok(o) if o.status.success() => print!("{}", String::from_utf8_lossy(&o.stdout)),
        Ok(_) => println!("not installed ({EXTENSION_UUID})"),
        Err(_) => println!("gnome-extensions is not available"),
    }

    println!("\n== Service ==");
    match zbus::blocking::Connection::session().and_then(|c| c.call_method(Some(service::BUS_NAME), service::PATH, Some(service::IFACE), "GetState", &())) {
        Ok(m) => match m.body().deserialize::<String>() {
            Ok(s) => println!("running; state: {s}"),
            Err(e) => println!("running, but unreadable reply: {e}"),
        },
        Err(e) => println!("not reachable ({e})"),
    }

    println!("\n== Displays ==");
    let scan = monitors::enumerate();
    for n in &scan.notes {
        println!("{n}");
    }
    println!("controllable displays: {}", scan.monitors.len());
    for m in &scan.monitors {
        println!("  {} [{}] {} {}%", m.id, m.kind.as_str(), m.name, m.percent);
    }
    if !scan.hint.is_empty() {
        println!("hint: {}", scan.hint);
    }
    0
}
