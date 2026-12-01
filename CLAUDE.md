# DimmerBut

Software dimming, monitor brightness and night mode, on two platforms that release together with the same features:

- **Windows:** tray app in Rust (`dimmerbut-rs/`, Win32 + Direct2D).
- **Ubuntu/GNOME (Wayland):** the same crate builds a headless D-Bus service (`dimmerbut-rs/src/linux/`) driven by a GNOME Shell extension (`gnome-extension/`). Shared logic (`nightmode.rs`, `settings.rs`, `dim.rs`, `geocode.rs`) is cross-platform; Win32 modules are `#[cfg(windows)]`.

Check both after a change: `cargo test` and `cargo check --target x86_64-pc-windows-msvc` (installable with `rustup target add`) in `dimmerbut-rs/`. Features added to one platform need adding to the other.

## graphify

This project has a graphify knowledge graph at `graphify-out/` (`GRAPH_REPORT.md`, `graph.json`, `graph.html`).

- Before answering questions about the codebase or architecture, read `graphify-out/GRAPH_REPORT.md`, and use `graphify query "<question>"` / `graphify path "A" "B"` / `graphify explain "X"` for specifics.
- **After every change to code, run `graphify update .`** (AST only, no LLM or API key needed) so the graph stays current, and include the updated `graphify-out/` files in the same commit.
- For changes to docs or images, run `/graphify . --update` instead.

## Git

After finishing a change, commit it automatically (including the refreshed `graphify-out/` files) and push to `origin`. Don't wait to be asked.
