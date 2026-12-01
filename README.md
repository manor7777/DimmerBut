# DimmerBut

Dims your screen below its minimum brightness, adjusts monitor brightness, and applies an f.lux-style night mode, all from a flyout next to the clock. It runs on **Windows 10/11** and on **Ubuntu 26.04 / GNOME (Wayland)**, and both ship together in every release with the same features.

On Windows it is a tray app written in Rust (`dimmerbut-rs/`) with native Win32 and Direct2D drawing, in a single exe that needs no installer or extra runtime. On Ubuntu it is a small Rust background service plus a GNOME Shell extension (`gnome-extension/`) that puts the flyout in the top bar.

![Flyout](docs/screenshots/flyout.png)

![Settings](docs/screenshots/settings.png)

On Ubuntu the flyout drops down from the top bar (shown here with two stand-in displays):

![Flyout on GNOME](docs/screenshots/flyout-linux.png)

## Features

- **Software dimming.** Dims the whole screen, including video overlays, the taskbar and the Start menu, through the Windows Magnification API. On GNOME it is a colour shader over the whole shell output. Levels go from 0 to 90 in steps of 10.
- **Hardware brightness.** Shows a slider for each display. External monitors are controlled over DDC/CI, and laptop panels through WMI on Windows or the backlight on Linux.
- **Monitor power.** Can turn an external monitor off from the flyout. You can hide this control in settings.
- **Dim schedule.** Fades the screen down between a start and end time and back up afterwards, easing smoothly over a configurable ramp. It changes monitor brightness (DDC/CI or laptop panel), and falls back to extra dimming when no display can be controlled.
- **Night mode.** Shifts colour temperature from daytime, to sunset, to bedtime, then back in the morning. Sunrise and sunset are calculated offline from your location. You can set your location by city name, which uses the [Open-Meteo geocoding API](https://open-meteo.com/en/docs/geocoding-api).
- **Global hotkeys.** Optional keys to raise or lower the dim level.
- **Start with Windows / at login.** On Windows this adds a per-user `Run` entry, so no admin rights are needed. On Ubuntu the extension starts the service at login.

## Requirements

- Windows 10 or 11, **or** Ubuntu 26.04 (GNOME 50) in a Wayland session. The extension also declares support for GNOME 46 to 49, but only the newest is a target.
- To build from source: a stable Rust toolchain (edition 2024, Rust 1.85 or newer), with the MSVC target on Windows

## Install

### Windows

Download `dimmerbut.exe` from the [Releases page](../../releases) and run it. The icon appears in the tray; click it to open the flyout. Turn on **Start with Windows** in settings if you want it to launch at sign-in.

### Ubuntu / GNOME

Download `dimmerbut_<version>_amd64.deb` from the [Releases page](../../releases), then:

```sh
sudo apt install ./dimmerbut_<version>_amd64.deb
```

Log out and back in once (GNOME on Wayland only finds new extensions at login), then enable the extension:

```sh
gnome-extensions enable dimmerbut@manor7777.github.io
```

A moon icon appears in the top bar; click it to open the flyout. The package also installs a udev rule and loads the `i2c-dev` module, so DDC/CI monitor control works without root. If the monitor sliders are missing, run `dimmerbut --diagnose`.

> **Linux beta:** the Linux build has been exercised in a headless GNOME Shell session (the shader, flyout, settings window, hotkeys, the extension enable/disable cycle and a `.deb` install) but not yet on real hardware. DDC/CI on real monitors, and how fullscreen video behaves under the dimming shader, are the parts most worth reporting back on.

### How it works on Ubuntu

GNOME has no tray, and a Wayland app cannot place its own window or tint the screen, so the work is split in two:

- **`dimmerbut --daemon`** is a headless service on the session bus. It owns the settings, the night-mode and dim schedules, and the hardware: DDC/CI over `/dev/i2c-*` (the same protocol as `ddcutil`, built in) and laptop backlights through systemd-logind. The extension starts it on demand.
- **The GNOME Shell extension** draws the flyout under the clock, applies the dim and tint as a shader over the whole compositor output, registers the hotkeys, and hosts the settings window.

Differences from Windows:

- Settings apply as you change them (there is no Save/Cancel), and there is no acrylic option because the flyout uses GNOME's own popup style.
- Hotkeys are GNOME accelerators stored in GSettings. You can also bind `dimmerbut --increase` and `dimmerbut --decrease` in GNOME's keyboard settings.
- The dim and tint pause while the screen is locked, because GNOME disables extensions on the lock screen. They come straight back on unlock.
- Stopping the service from **Quit DimmerBut** restores the screen straight away, and so does the service dying.

## Building

Windows:

```powershell
cd dimmerbut-rs
cargo build --release
```

The binary is written to `dimmerbut-rs/target/release/dimmerbut.exe`. The build statically links the C runtime, so the exe runs without extra installs.

Ubuntu:

```sh
cd dimmerbut-rs
cargo test
cargo build --release
../packaging/linux/build-deb.sh 0.2.0 target/release/dimmerbut ../dist   # needs libglib2.0-bin, binutils, dpkg-deb
```

The Linux build is pure Rust (no system libraries to link), so it can be built on any recent Ubuntu and runs on newer ones.

## Releases

The [Release workflow](.github/workflows/release.yml) builds `dimmerbut.exe` on Windows and the `.deb` on Linux, and publishes them as **one** release, so both platforms always ship together at the same version. If either build fails, nothing is published. Run it from the Actions tab with **Run workflow**; there is nothing to fill in. The version is the latest `v*` tag with the patch number bumped by one, or the `Cargo.toml` version for the very first release. The first release uses this README as its notes; later ones use GitHub's generated notes. The [CI workflow](.github/workflows/ci.yml) tests the Linux build and type-checks the Windows one on every push.

## Command-line flags

Windows, for testing:

| Flag | Effect |
| --- | --- |
| `--flyout` | Opens the tray flyout and keeps it pinned open. |
| `--settings` | Opens the settings window straight away. |

Ubuntu:

| Flag | Effect |
| --- | --- |
| `--daemon` (or none) | Runs the background service. |
| `--increase` / `--decrease` | Dims one step further or less, handy for custom keyboard shortcuts. |
| `--level N` | Sets the dim level (0 to 90). |
| `--toggle-night` | Toggles night mode. |
| `--settings` | Opens the settings window. |
| `--diagnose` | Prints the i2c buses, DDC/CI replies, backlights and extension state, for troubleshooting. |

Setting `DIMMERBUT_FAKE_MONITORS=2` before starting the service on Linux adds two pretend displays, which is how the flyout was tested without hardware.

## Files

| Path | Purpose |
| --- | --- |
| `%APPDATA%\DimmerBut\settings.json` | Settings on Windows. PascalCase keys. |
| `%APPDATA%\DimmerBut\error.log` | Crash and panic log on Windows, capped at 512 KB. |
| `~/.config/DimmerBut/settings.json` | Settings on Ubuntu, same format. |
| `~/.config/DimmerBut/error.log` | Service log on Ubuntu, capped at 512 KB. |

## Screenshots

The Windows screenshots are generated by the [Screenshots workflow](.github/workflows/screenshots.yml). It runs on a Windows runner, starts the Rust build with the test flags above, captures the windows, and commits the PNGs to `docs/screenshots/`. Run it from the Actions tab with **Run workflow**. `flyout-linux.png` was captured from a headless GNOME Shell session with fake displays.

## Repository layout

```
dimmerbut-rs/        Rust app: Win32 + Direct2D on Windows, headless D-Bus service on Linux (src/linux/)
gnome-extension/     GNOME Shell extension: top-bar flyout, dim/tint shader, hotkeys, settings window
packaging/linux/     .deb build script, D-Bus service file, udev rule
docs/screenshots/    Screenshots used in this README
.github/workflows/   CI, screenshots and release builds
CLAUDE.md            Notes for Claude Code, including the graphify knowledge graph
graphify-out/        Generated code knowledge graph (see below)
```

## Knowledge graph

`graphify-out/` holds a [graphify](https://github.com/safishamsi/graphify) knowledge graph of the code: `GRAPH_REPORT.md` is a readable summary, `graph.html` an interactive view, and `graph.json` the raw data. After changing code, refresh it with:

```powershell
graphify update .
```
