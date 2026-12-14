# soberano-wallpaper-watcher-rs

Native Rust daemon that monitors Hyprland workspace/window focus and fullscreen state via `.socket.sock`/`.socket2.sock` to dynamically mute/unmute live wallpapers directly via `wallpaper-picker-rs --live-runtime-mute <0|1>`, with zero Python runtime or `hyprctl` subprocess forks.
