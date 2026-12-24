# soberano-wallpaper-watcher-rs

Native Rust supervisor for live wallpapers on Hyprland. It reads focus/fullscreen state from the Hyprland IPC sockets (`.socket.sock`/`.socket2.sock`) and external audio playback from PulseAudio/PipeWire (`pactl list sink-inputs` + `pactl list clients`).

- **Fullscreen/maximized**: the picker always launches `linux-wallpaperengine` with `--no-fullscreen-pause`; the watcher owns pause and freezes engines (`SIGSTOP`) on real fullscreen, maximized windows (configurable via `maximized_pause`) and per-application rules (`pause` / `keep` / `mute`, `*` wildcards).
- **Auto-Mute**: mutes wallpaper audio when another app is playing (ignoring the wallpaper's own streams, even when the scene's video stream is labeled `mpv`, and idle chat clients) and pauses the live video when `automute_pause` is enabled. A `keep` rule overrides the pause.
- **Reliable resume**: runtime mute/unmute goes through `wallpaper-picker-rs --live-runtime-mute <0|1>` with a bounded timeout, ordered so pause mutes before `SIGSTOP` and resume sends `SIGCONT` before unmuting. Process state is reconciled against `/proc` every tick.
- **Instant reaction**: a `pactl subscribe` notifier wakes the loop as soon as audio streams change; a 1 s fallback tick remains. Missing newer config fields fall back to safe defaults (`automute_pause`/`maximized_pause` on).

Usage: `soberano-wallpaper-watcher-rs` (daemon), `--once` (evaluate current state and print JSON without side effects), `--version`, `--help`.
