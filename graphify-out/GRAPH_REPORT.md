# Graph Report - DimmerBut  (2026-12-01)

## Corpus Check
- 35 files · ~28,890 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 8 file(s) not represented in the graph (top: (none) 2, .toml 1, .ico 1)

## Summary
- 848 nodes · 1631 edges · 31 communities (23 shown, 8 thin omitted)
- Extraction: 95% EXTRACTED · 5% INFERRED · 0% AMBIGUOUS · INFERRED: 76 edges (avg confidence: 0.77)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `6781f2f8`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- window.rs
- src/monitors.rs
- ui.rs
- Flyout
- settings_ui.rs
- app.rs
- Dlg
- with
- flyout.rs
- AppSettings
- settings.rs
- steps
- Surface
- geocode.rs
- DimmerBut
- daemon.rs
- DimmerBut
- linux/monitors.rs
- Fmts
- dimmerbut
- DimmerButExtension
- ddc.rs
- Service
- R4
- App
- Hit
- icon.rs

## God Nodes (most connected - your core abstractions)
1. `Dlg` - 48 edges
2. `Flyout` - 42 edges
3. `AppSettings` - 31 edges
4. `Msg` - 24 edges
5. `App` - 23 edges
6. `Service` - 21 edges
7. `Kind` - 20 edges
8. `AppCore` - 19 edges
9. `Surface` - 19 edges
10. `Daemon` - 18 edges

## Surprising Connections (you probably didn't know these)
- `diagnose()` --references--> `env`  [INFERRED]
  dimmerbut-rs/src/linux/mod.rs → .github/workflows/release.yml
- `show()` --calls--> `backdrop_supported()`  [INFERRED]
  dimmerbut-rs/src/settings_ui.rs → dimmerbut-rs/src/ui.rs
- `flyout_proc()` --calls--> `apply_fx()`  [INFERRED]
  dimmerbut-rs/src/flyout.rs → dimmerbut-rs/src/window.rs
- `flyout_proc()` --calls--> `with_app()`  [INFERRED]
  dimmerbut-rs/src/flyout.rs → dimmerbut-rs/src/window.rs
- `Msg` --references--> `Scan`  [INFERRED]
  dimmerbut-rs/src/linux/daemon.rs → dimmerbut-rs/src/linux/monitors.rs

## Import Cycles
- 2-file cycle: `dimmerbut-rs/src/app.rs -> dimmerbut-rs/src/flyout.rs -> dimmerbut-rs/src/app.rs`

## Communities (31 total, 8 thin omitted)

### Community 0 - "window.rs"
Cohesion: 0.06
Nodes (31): is_enabled(), open(), refresh_path(), RUN_KEY, set(), VALUE, log_line(), main() (+23 more)

### Community 1 - "src/monitors.rs"
Cohesion: 0.08
Nodes (15): add_from_hmonitor(), Cmd, Brightness, Power, current_brightness(), enum_proc(), enumerate(), init_com() (+7 more)

### Community 2 - "ui.rs"
Cohesion: 0.11
Nodes (11): FIELD_BG, ACCENT, apply_accent_acrylic(), apply_backdrop(), backdrop_supported(), BLACK, CLEAR, icon_family() (+3 more)

### Community 3 - "Flyout"
Cohesion: 0.17
Nodes (4): AppCore, Flyout, flyout_proc(), Fx

### Community 4 - "settings_ui.rs"
Cohesion: 0.04
Nodes (40): CLIENT_H, CLIENT_W, CW, CX, FOOTER_Y, GeoSlot, ID_EDIT, N_KBED (+32 more)

### Community 5 - "app.rs"
Cohesion: 0.09
Nodes (9): CMD_SETTINGS, CMD_SHOW_FLYOUT, HK_DECREASE, HK_INCREASE, MOD_NOREPEAT, TIMER_APPLY, TIMER_POLL, WM_RUN (+1 more)

### Community 6 - "Dlg"
Cohesion: 0.05
Nodes (40): Act, Cancel, ClearKey, Find, Save, colorref(), Dlg, dlg_proc() (+32 more)

### Community 7 - "with"
Cohesion: 0.09
Nodes (32): jobs, linux, publish, version, windows, needs, runs-on, steps (+24 more)

### Community 8 - "flyout.rs"
Cohesion: 0.05
Nodes (21): WM_MONITORS_DONE, CLASS, Confirm, CONFIRM_H, Fmts, G_BRIGHTNESS, G_MONITOR, G_MOON (+13 more)

### Community 9 - "AppSettings"
Cohesion: 0.08
Nodes (22): Backend, build_matrix(), DimController, at(), daylight_is_neutral(), ease(), get_gains(), get_kelvin() (+14 more)

### Community 10 - "settings.rs"
Cohesion: 0.16
Nodes (9): data_folder(), file_path(), format_hotkey(), key_name(), MAX_KELVIN, MIN_KELVIN, MOD_ALT, MOD_CONTROL (+1 more)

### Community 11 - "steps"
Cohesion: 0.11
Nodes (18): jobs, screenshots, name, on, workflow_dispatch, permissions, contents, runs-on (+10 more)

### Community 13 - "geocode.rs"
Cohesion: 0.26
Nodes (6): agent(), escape(), find(), GeoResult, matches(), tls_config()

### Community 14 - "DimmerBut"
Cohesion: 0.05
Nodes (38): jobs, linux, windows, runs-on, steps, name, on, pull_request (+30 more)

### Community 15 - "daemon.rs"
Cohesion: 0.06
Nodes (34): Daemon, daemon(), dim_level_sets_gains(), Msg, PowerOff, Quit, Rescan, Resume (+26 more)

### Community 16 - "DimmerBut"
Cohesion: 0.50
Nodes (3): DimmerBut, Git, graphify

### Community 17 - "linux/monitors.rs"
Cohesion: 0.07
Nodes (37): Backlight, find(), find_in(), Kind, Firmware, Platform, Raw, Logind (+29 more)

### Community 21 - "DimmerButExtension"
Cohesion: 0.09
Nodes (14): DimmerButExtension, DimmerProxy, GainEffect, Indicator, SliderRow, DimmerButPreferences, DimmerProxy, KELVIN_NAMES (+6 more)

### Community 22 - "ddc.rs"
Cohesion: 0.10
Nodes (22): Bus, candidate_buses(), checksum(), COMMAND_DELAY, DDC_ADDR, EDID_ADDR, get_request(), get_request_matches_spec_example() (+14 more)

### Community 23 - "Service"
Cohesion: 0.10
Nodes (13): BUS_NAME, Error, BadSettings, NeedsLocation, ZBus, IFACE, merge_settings(), merges_partial_changes() (+5 more)

### Community 24 - "R4"
Cohesion: 0.23
Nodes (4): Canvas, col(), d2r(), R4

### Community 26 - "Hit"
Cohesion: 0.21
Nodes (10): Hit, ConfirmCheck, ConfirmNo, ConfirmYes, DimSlider, MonPower, MonSlider, Night (+2 more)

### Community 27 - "icon.rs"
Cohesion: 0.28
Nodes (5): DARK, LIT, moon_icon(), RING, sample()

## Knowledge Gaps
- **43 isolated node(s):** `dimmerbut`, `DimSlider`, `Night`, `Settings`, `ConfirmCheck` (+38 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 303 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **8 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `AppSettings` connect `AppSettings` to `window.rs`, `Flyout`, `settings_ui.rs`, `app.rs`, `Dlg`, `settings.rs`, `daemon.rs`, `Service`, `App`?**
  _High betweenness centrality (0.260) - this node is a cross-community bridge._
- **What connects `dimmerbut`, `DimSlider`, `Night` to the rest of the system?**
  _43 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `window.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.05961538461538462 - nodes in this community are weakly interconnected._
- **Why does `env` connect `daemon.rs` to `with`?**
  _High betweenness centrality (0.187) - this node is a cross-community bridge._
- **Should `src/monitors.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07716701902748414 - nodes in this community are weakly interconnected._
- **Should `ui.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.11333333333333333 - nodes in this community are weakly interconnected._
- **Should `settings_ui.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.0425531914893617 - nodes in this community are weakly interconnected._