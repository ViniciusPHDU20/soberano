# `soberano-bar-rs` — Soberano Native Wayland Shell

Native Wayland bar, notification daemon, systray (SNI + DBusMenu), interactive popups, tooltips, and OSD written in pure Rust (`smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + GIO D-Bus) with **zero GTK4**, **zero EGL/Vulkan/OpenGL linkage**, and **`0 GPU FDs`**.

Replaces `wayle-bin` (`173.8 MB PSS`, `23 GPU FDs`) with **`~13.8 MB idle / 22.4 MB active PSS` (`-87%` to `-92%` RAM, `-100%` GPU FDs)** while preserving 100% compatibility with `~/.config/wayle/config.toml`, all 48 themes (23 built-in + 25 Store), and all 26 bar presets.

## Architecture

- **Wayland Layer-Shell (`zwlr_layer_shell_v1`)**: supports Top, Bottom, Left, and Right edges (horizontal and vertical rails), multi-monitor layouts, `wp_cursor_shape_v1` hand cursors, and live `<5 ms` `inotify` reloads without process restarts.
- **Native Visual DNAs**: parses `[styling].scale`, `button-*` keys, `_external_theme.scss`, asymmetric corner radii, and all 23 built-in theme DNAs.
- **Headless D-Bus Services (`gio`)**:
  - `org.freedesktop.Notifications` server (toasts, history, DND, close signals).
  - `org.kde.StatusNotifierWatcher` server + `StatusNotifierItem` client (ARGB32 network pixmaps, PNG/SVG icons) + `com.canonical.dbusmenu` depth-2 client (menus + submenus with `‹ Voltar`), Ayatana left-click menu support, and Hyprland Lua cross-workspace window focusing.
  - `org.mpris.MediaPlayer2.*` playback controls & metadata.
- **4-Byte Click-Outside Popup Backdrop (`wp_viewporter`)**: places a full-monitor `1×1` transparent `wl_shm` surface (`4 bytes`) strictly below every open popup (`Calendar`, `Notifications`, `Media`, `Network`, `TrayMenu`) on `Layer::Overlay` so clicking anywhere outside immediately dismisses the popup alongside `Esc`, `✕`, and workspace switches.
- **Bounded Memory**: auto-shrinks `wl_shm` `SlotPool` above `2 MiB` + `malloc_trim(0)`, single-thread Rayon (`RAYON_NUM_THREADS=1`), and `MALLOC_ARENA_MAX=2`.

## Usage & Control Socket

```bash
soberano-bar-rs                   # run daemon (managed by soberano-bar.service)
soberano-bar-rs --check           # validate config.toml + Matugen palette offline
soberano-bar-rs reload            # live hot-reload config, theme DNA & palette
soberano-bar-rs osd volume 75 0   # trigger floating OSD (volume|mic|brightness)
soberano-bar-rs toggle-calendar   # toggle Calendar popup
soberano-bar-rs toggle-notifications
soberano-bar-rs dnd               # toggle Do-Not-Disturb
soberano-bar-rs status            # live daemon status (tray items, ws, DNA, popup)
```

## Build

```bash
./tools/build.sh --only soberano-bar-rs
./tools/build.sh --portable --only soberano-bar-rs
cargo test --manifest-path tools/soberano-bar-rs/Cargo.toml
```
