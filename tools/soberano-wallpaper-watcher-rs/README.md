# soberano-wallpaper-watcher-rs

Native Rust daemon that monitors Hyprland workspace/window focus and fullscreen state via `.socket.sock`/`.socket2.sock` and external audio playback via `pactl list sink-inputs`. It dynamically mutes/unmutes live wallpapers through `wallpaper-picker-rs --live-runtime-mute <0|1>`, ignores the wallpaper's own stream and persistent idle chat clients (Discord/Slack/etc.), and pauses/resumes `mpvpaper` with `SIGSTOP`/`SIGCONT` when a real fullscreen window is active.
