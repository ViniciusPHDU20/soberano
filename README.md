# Soberano — Wayland Desktop in Rust

<p align="center">
  <b>English</b> ·
  <a href="docs/i18n/README.pt-BR.md">Português (BR)</a> ·
  <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.ru.md">Русский</a> ·
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> ·
  <a href="docs/i18n/README.ja.md">日本語</a> ·
  <a href="docs/i18n/README.de.md">Deutsch</a> ·
  <a href="docs/i18n/README.fr.md">Français</a>
</p>

<p align="center">
  <img src="assets/screenshots/soberano-desktop.webp" alt="Soberano Desktop: Hyprland, soberano-bar-rs bar, and Matugen" width="100%">
</p>

A lean, self-contained **Wayland desktop ecosystem in Rust** for **Arch Linux** and **CachyOS**, built on **Hyprland (Native Lua)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 GPU FDs)**, **Matugen (Material Design 3)**, **awww**, and **28 native Soberano Rust binaries (27 core + optional Soberano Steam) + 1 `.so` shim** (0% Python, 0 runtime `jq`). Today Soberano provides its own native Rust binary for every desktop layer — retiring **13+ third-party packages** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) with proven consumption reductions (`-87%` to `-92%` Shell PSS with `0 GPU FDs`, `-49.4%` total session RAM, `-95.7%` Polkit RAM, `-73%` HUD PSS, `0 MB` idle across 21 on-demand tools).

---

## Visual Gallery & Presets

**Soberano** is built around a responsive theming engine integrated with Material Design 3. When you switch themes, every component of the ecosystem (soberano-bar-rs bar, Launcher, Dashboard, Lockscreen & Login Greeter, Hyprland, Kitty, Btop, GTK, the dual cursor theme, and the interaction sound pack) adapts in harmony within milliseconds.

| Nordic Slate (Focus & Code) | Cyberpunk Glow (Cyberpunk Neon) |
| :---: | :---: |
| <img src="assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Soft Pastel) | Japanese Minimalist (Wabi-Sabi & Zen) |
| :---: | :---: |
| <img src="assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Organic Mist) | Crimson Eclipse (Tactical Eclipse) |
| :---: | :---: |
| <img src="assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Spectrum & Audio) | Tokyo Sakura (Japanese Spring) |
| :---: | :---: |
| <img src="assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Frosted Glass) | ROG Cyber-HUD (Telemetry) |
| :---: | :---: |
| <img src="assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Typographic Grid) | Retro Terminal (CRT Mainframe) |
| :---: | :---: |
| <img src="assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Floating Islands) | macOS Dock (Bottom Dock) |
| :---: | :---: |
| <img src="assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Zero Distractions) | Blueprint Cyanotype (CAD Sheet) |
| :---: | :---: |
| <img src="assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Garage &amp; Multiverse) | Baphomet Sigil (Hermetic Altar) |
| :---: | :---: |
| <img src="assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Horological Observatory) | Radar Sonar (Abyssal PPI Scope) |
| :---: | :---: |
| <img src="assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Folded Rail &amp; φ) | Synthwave Tape (Hi-Fi Deck &amp; PipeWire VU) |
| :---: | :---: |
| <img src="assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Abyssal Sanctuary) | Adaptive Soberano Studio (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="assets/screenshots/ferramenta-temas.webp" width="100%"> |

| Soberano Steam (`0% CEF` · Cyber HUD) | Soberano Steam (Showcase · Deck OLED) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-steam.webp" width="100%"> | <img src="assets/screenshots/steam-deck-oled.webp" width="100%"> |

> [!TIP]
> **23 built-in bundles + official GitHub Store (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) with 25 on-demand multi-edge architectures verified by SHA-256 — 48 distinct official Arch fonts, 48 exclusive vector cursor packs (`Hyprcursor` + `Xcursor`), and zero recycled assets; every screenshot comes from a live session with no mockups.**
> Switch with **`Super + Ctrl + B`** or **`soberano-theme`** in the terminal (fullscreen-ready native GTK4 studio `soberano-theme-rs`, **7 tabs**: **Themes**, **Bars · 26**, **Menu · 20** for the 20 launcher layouts & 11 materials, **Lock · 23** with 23 genuinely distinct GPU silhouettes & **Enable at Login**, **+ Tools · 12** with **120 structural layouts & 9 materials** across all 12 tools, **Steam · 8** with 1-click menu opt-in, and **Store · GitHub**). Each theme applies its wallpaper, bar geometry (26 presets + custom borders), dedicated typography synced across bar/GTK4/Launcher/HUD/Kitty, dashboard and Matugen scheme, adaptive GLSL 300 es shaders, animation curve, vector cursor (`Hyprcursor` + `Xcursor`), SVG emblem, and a 10-sound DSP Opus pack — all at once, with zero resident Python.

### Interactive Sound per Theme

Each bundle ships its own set of 10 synthesized sounds — not the same sample pitch-shifted, but a completely different instrument. A temple bell, a distorted square wave, and a slow pad differ in harmonic partials and envelope, not just pitch.

| Event | Triggered on |
| :--- | :--- |
| `theme` | bundle switch |
| `open` / `close` | window opened / closed |
| `workspace` | workspace switch |
| `notify` | soberano-bar-rs notification |
| `error` | window requesting attention |
| `volume` / `mute` | audio keys |
| `shot` | screenshot |
| `lock` | session lock |

The native Rust daemon (`scripts/soberano-soundd-rs`) runs in **event-push** mode directly on Hyprland's `.socket2.sock` — **0 wakeups/s at idle**, <1 ms reaction time, **0.0% idle CPU**, and **~0.5–1.5 MB PSS** — with no polling, no per-event `hyprctl`, no resident Python, and no shell `fork/exec`. Ambient events stay silent over fullscreen windows (games or video); explicit actions (volume, mute, screenshot, lock) always respond. Playback tries `pw-play` → `paplay` → `ffplay`, so it survives a `libsndfile` build without Opus support. Tuning: `SOBERANO_SOUND_VOLUME` (0–1, default `0.55`) and `SOBERANO_SOUND_DEBOUNCE` (ms, default `110`). The entire pack is regenerated and loudness-normalized (EBU R128 `loudnorm`) in ~0.51 s by `scripts/soberano-sounds-gen-rs`.

Controls: `Super + Alt + M` opens the menu, or `soberano-sounds` in the terminal — `volume <0-100>`, `on`, `off`, `toggle`, `test`, `reset`. Preferences live in `~/.config/soberano/sound.conf` (volume and `enabled`), persist across reboots without environment variables, and `SOBERANO_SOUND_VOLUME` still takes precedence for one-off tests.

At login, the active bundle plays its signature chime (`theme.opus`) once after the audio server responds — reusing the theme-switch sound with no extra asset. Turning sounds off in the menu disables the boot chime as well; the global volume and mute toggle apply to it just like any other event.

---

## Native Workspace Overview

<p align="center">
  <img src="assets/screenshots/soberano-overview.webp" alt="Soberano workspace overview with live thumbnails" width="100%">
</p>

`Super + A` opens a GTK4 workspace grid on `wlr-layer-shell`, written in Rust and maintained in `tools/soberano-overview-rs`. Each tile represents a workspace; windows appear as **live** thumbnails captured via `ext-image-copy-capture` every ~700 ms — no `grim` in the loop, no intermediate capture server, and no web runtime.

- **Drag and drop**: hold a thumbnail and drop it onto another tile to move the window across workspaces; dropping outside the grid snaps it back.
- **Keyboard and mouse**: arrow keys navigate, `Enter` focuses, `Esc` closes. Left click switches workspaces, middle click closes the window.
- **Live palette**: colors are read from the Matugen cache on every open — switching themes applies immediately with no restart.
- **Real footprint**: ~38 MB private (79 MB PSS with shared GTK4 libraries), 0% CPU when closed, and ~2% while open. After staying closed for `SOBERANO_OVERVIEW_IDLE` seconds (default 120, `0` disables), the daemon exits and releases all memory; the next `Super + A` cold-starts in ~330 ms.
- **Stale-build resilient**: the `soberano-overview.sh` launcher kills stale daemons and rebuilds locally if the published binary cannot run on the client's CPU.

## Native Tools

Every screen below is a native Rust binary (GTK4 + `gtk4-layer-shell` or `wgpu` + `glyphon`), with zero Electron, zero Qt WebEngine, and zero Python. Persistent panels (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) follow theme and light/dark mode switches live via inotify (`gio::FileMonitor`) without needing to close and reopen.

| Soberano Welcome (`soberano-welcome-rs` · Beastie Tour) | Soberano Welcome — Folder Architecture Map |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · GIO Icons) | Studio `+ Tools · 12` Fullscreen (120 Layouts + 9 Materials) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Lock · 23` Fullscreen (23 Distinct GPU Silhouettes) | Native `ext-session-lock-v1` Lockscreen (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Soberano Studio — Biolum Reef (23 native · 26 bars) | Soberano Studio — Origami Paper (0px geometry) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| `Bars · 26` Tab with Live Cairo Previews | `Store · GitHub` Tab (25 SHA-256 Themes) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="assets/screenshots/ferramenta-loja.webp" width="100%"> |

| PipeWire Audio Manager (`soberano-audiod-rs`) | Native `ext-session-lock-v1` Lockscreen (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Update Center & Autonomous Mode (`soberano-sysup-rs`) | Adaptive Dashboard (`soberano-dashboard-rs` · 3×2 grid) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Wallpaper Vault (201 items + live engine) | Built-in Steam Workshop (`AppID 431960` + QR Code) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| HUD de Atalhos / Keybinds (`soberano-keybinds-rs`) | Workspace Overview (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="assets/screenshots/soberano-overview.webp" width="100%"> |

| Launcher Start-Tray (`soberano-launcher-rs` · 20 layouts) | Launcher Split-Inspector (`soberano-launcher-rs` · 11 materials) |
| :---: | :---: |
| <img src="assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Launcher GNOME Grid (`soberano-launcher-rs` · fullscreen) | Native `greetd` Login Greeter (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Quick Demo Guide (for exploring or recording a showcase video)

| Feature | How to open | What to show |
| :--- | :--- | :--- |
| **Soberano Welcome (Beastie 9-Page Presentation)** | `soberano-welcome` / autostart | Multi-page FreeBSD Beastie onboarding tour covering the full `~/dotfiles` folder architecture, Studio, native tools, shortcuts, Doctor, transparent solo-dev/third-party/CNPJ notice, and a persistent startup checkbox (`<1 ms` zero-GTK exit when disabled) |
| **Soberano Files (10 Layouts + GIO Icons)** | `Super + E` | Native Rust + GTK4 file manager replacing `nemo` (`inode/directory`), featuring tabs, dual-pane (`F3`), Quick Look (`Space`), full-color Freedesktop/GIO icon themes, live `gtk-4.0/settings.ini` sync, and 10 layouts + 9 materials |
| **48 Themes + 26 Bars + 20 Menus + 120 Tool Layouts + Lock · 23** | `Super + Ctrl + B` | Fullscreen-capable **7-tab Studio** (`Themes`, `Bars · 26`, `Menu · 20`, `Lock · 23` with 23 distinct GPU silhouettes, `+ Tools · 12` with 10 structural layouts each + 9 materials, `Steam · 8`, and `Store · GitHub`) |
| **Native Launcher (20 Layouts + 11 Materials)** | `Super + D` / `Super + V` / `Super + C` | Fuzzy apps + frecency, `>` Soberano actions, **Visual Clipboard** (thumbnails + color swatches), **Scientific Calculator** (`DEC`/`HEX`/`BIN`), open windows, and `--dmenu` — retires `fuzzel` + `gnome-calculator` |
| **Native Screenshot, Editor & 11×11 Loupe** | `Print` / `Super + Shift + S` / `Super + P` | Frozen `zwlr-screencopy-manager-v1` capture, Cairo vector editor (arrows, boxes, mosaic blur, steps, text), floating pin, and pixel-accurate `11×11` Color Picker — retires `grim`, `slurp`, `swappy`, and `hyprpicker` |
| **PipeWire Audio Manager** | `Super + Alt + O` | Create virtual channels (`Games`, `Music`, `Voice`), route apps by rule/override, build virtual microphones with mixes, and save TOML scenes (`2.6 MB PSS` headless daemon) — retires `pavucontrol` |
| **Update Center & Autonomous Mode** | `Super + Alt + U` or click bar button | Pick a profile (`fast`/`aur`/`source`), run **Soberano Only** without a password, or enable **Autonomous Mode** (1× password, wildcard-free `visudo`, defers during games/battery) |
| **Native Lockscreen & Login Greeter** | `Super + L` / `soberano-setup-greeter` | Single `wgpu` + `glyphon` 60 FPS engine for `ext-session-lock-v1` and `greetd` login, **23 live WGSL architectures + per-theme DSP `.opus` audio**, 32-tap blur, fail-closed PAM, and safe migration with automatic rollback — retires `hyprlock` + `sddm` |
| **Session Overlay, Polkit & Alt+Tab** | `Super + X` / `Alt + Tab` | Native S4/power overlay (`soberano-session-rs`), visual MRU window switcher (`soberano-switcher`), and `1.09 MB PSS` headless Polkit agent (`soberano-polkitd`, `-95.7%` RAM vs `hyprpolkitagent`) |
| **Wallpapers & Steam Workshop** | `Super + W` | Local vault + **Steam Workshop** tab with QR Code login, `SFW`/`18+`/resolution filters, and Wallpaper Engine locked at `165 fps` on a `165 Hz` monitor |
| **Live Overview & Telemetry** | `Super + A` / `Super + K` / `Super + G` | Real-time thumbnails via `ext-image-copy-capture` (retires `quickshell`), instant keybind HUD, GameMode (`immediate` tearing + PipeWire `256` frames), and direct `/proc` + `statvfs` readout (`0 MB` idle) |

---

## Architecture Highlights

- **Hardware-probing TUI installer (`dialog`)**: detects GPU (hybrid/dedicated NVIDIA, AMD, Intel, or VM), exact CPU microarchitecture (`znver5`, `alderlake`, `skylake`, etc.), vector extensions, and chassis (enables touchpad gestures on laptops). Calibrates `CFLAGS="-march=native -O3 -pipe -fno-plt"` and anti-OOM `MAKEFLAGS` in `/etc/makepkg.conf.d/`.
- **Update Center & Autonomous Mode (`soberano-sysup-rs`)**: unifies the profile chosen during install (`fast` binary, `aur` partial, or Gentoo-style `source`), syncs Soberano without `sudo`, provides scheduling (`Manual`, `Auto 2h`, `Daily HH:MM`), and offers an opt-in **Headless Autonomous Mode** that updates official repositories + Soberano without repeated password prompts while deferring during games, fullscreen, or battery power.
- **Soberano Native Shell (`soberano-bar-rs`) + 48 Complete Themes**: pure-Rust Wayland shell (`wl_shm` + Cairo + GIO D-Bus, `0 GTK4`, `0 GPU FDs`, `~13.8–22.4 MB PSS`) replacing `wayle-bin` (`173.8 MB PSS`, `23 GPU FDs`) with full 48-theme and 26-bar-preset parity, `~328 ms` theme switching, notifications, SNI+DBusMenu systray with submenus, 4-byte `wp_viewporter` click-outside popup dismissal, 48 official Arch fonts, 48 dual cursors (`Hyprcursor` + `Xcursor`), and 480 DSP `.opus` sounds.
- **Native Wayland Ecosystem (25 Rust Binaries + 1 Shim)**: replaces **12+ legacy packages** with first-party Rust tools (`soberano-bar-rs` at `13.8–22.4 MB PSS` / `0 GPU FDs`, `soberano-launcher-rs` with 20 layouts & 11 materials, `soberano-shot-rs` + 11×11 Color Picker, `soberano-polkitd` at `0.4–1.09 MB PSS`, `soberano-session-rs`, `soberano-switcher`, `soberano-audiod` at `2.1–2.6 MB PSS`, and `soberano-lock-rs`/`soberano-greeter` at 60 FPS); `migrations/0009-wayle-to-soberano-bar.sh`, `soberano-setup-greeter.sh`, and `soberano-cleanup-legacy.sh` migrate existing setups safely with automatic rollback.
- **Matugen Palette & GLSL Shaders**: real-time Material Design 3 extraction (`Super + Alt + B`) with neutral fallback for monochrome wallpapers, light-theme syncing (`matugen_light`), and 19 `#version 300 es` shaders (`Super + Alt + S`).

---

## Why Rust Instead of Electron or JavaScript

Shells built on JavaScript, GJS, Electron, Qt/QML, or even heavy GTK4 GPU bars keep large runtimes alive in your session 24/7. In Soberano, the entire bar/shell (`soberano-bar-rs`) and all **25 first-party tools** (plus 1 `cdylib` shim) are native Rust binaries talking directly to Wayland, Hyprland, PipeWire, D-Bus, `greetd`, `/sys`, and `/proc` — slashing total resident memory across the entire 6-process base session from **`296.3 MB` down to `149.8 MB PSS` (`-49.4%`)** (`25.4 MB PSS` combined across all 4 Soberano daemons with `0 GPU FDs`) while **18 on-demand tools sit at `0.0 MB` idle**.

### 1. Soberano Native Shell (`soberano-bar-rs` in pure Rust)

Replaced upstream `wayle-bin` (Rust/GTK4, `173.8 MB PSS`, `23 GPU FDs`) with our own pure-Rust Wayland shell (`tools/soberano-bar-rs`) built directly on `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + headless `gio` D-Bus:
- **Zero GTK4, Zero GPU FDs**: completely eliminates the permanent Vulkan/EGL/GL context (`23 → 0 GPU FDs`) and cuts bar RAM by **`-87.1%` active / `-92.1%` idle** (`173.8 MB → 13.8–22.4 MB PSS`), with automatic `SlotPool` shrinking and `malloc_trim(0)`.
- **Full 48-Theme & 26-Preset Parity**: reads `~/.config/wayle/config.toml` and `_external_theme.scss` directly, renders all 23 built-in visual DNAs + horizontal/vertical rails, live-reloads via `inotify` in `<5 ms` with zero restart, and accelerates full theme switches from `>3.5 s` to **`~328 ms`**.
- **Complete Desktop Shell Services**: built-in `org.freedesktop.Notifications` server (toasts + history + DND), `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` depth-2 systray (with submenus, Ayatana left-click menus, and Hyprland cross-workspace window focusing), MPRIS2 media controls, floating OSD, clamped tooltips, and a **4-byte `wp_viewporter` click-outside backdrop** dismissing any open popup instantaneously.

### 2. Native Soberano Utilities (`tools/` in Rust + GTK4)
- **`soberano-overview-rs` (Super + A)**: Workspace overview in GTK4 + `wlr-layer-shell`, featuring live thumbnails via `ext-image-copy-capture`, drag-and-drop between workspaces, and automatic snap-back when dropped outside the grid.
- **`wallpaper-picker-rs` (Super + W)**: Native vault and engine for static wallpapers (`awww`), **built-in Steam Workshop (`AppID 431960`) with Steam Mobile QR Code login**, combinable multi-criteria filters (`SFW` / `18+` / period / monitor resolution / genre / `.exe` exclusion), **Subscribed** tab (account + ACF), direct search/subscribe, and a lean HTTP/2 thumbnail pipeline with viewport eviction, plus animated engines (`linux-wallpaperengine` / `mpvpaper`) with flicker-free instant transitions, shader overlay (`v3-hardlink` with `_rt_FullDepthBuffer`), `PKGV` scanner, canonical Workshop deduplication, `project.json` inspector, and Matugen sync.
- **`libsoberano_lwe_mouse.so` (`soberano-lwe-mouse-shim`, 125 Hz)**: Pure Rust shared library (`cdylib`, minimal `libc`) preloaded via `LD_PRELOAD` into every `linux-wallpaperengine` process to forward Hyprland's global pointer straight from `.socket.sock` for mouse-reactive scenes/particles and enforce `eglSwapInterval(display, 0)` (NVIDIA Wayland EGL pacing, removing the vblank stall that capped 120/144/165/240 Hz panels at ~82.5 fps on a 165 Hz display).
- **`display-picker-rs` (Super + M)**: Graphical monitor, resolution, refresh rate (Hz), and HiDPI scale manager. Uses `gtk4::WindowHandle` backed directly by Hyprland's GPU pipeline, eliminating cursor drag lag (1:1 zero-latency movement).
- **`soberano-cockpit-bar-rs` (Preset 18)**: GTK4 `layer-shell` bottom bar for the Cockpit Split Dual-Surface bundle — clock with calendar, notifications, volume, and network in islands. Spawns and tears down with Preset 18 and inherits the Matugen palette from `~/.config/gtk-4.0/gtk.css` without duplicating color extraction.
- **`soberano-draft-ruler-rs` (Preset 19 — Blueprint Cyanotype)**: Vector GTK4 `layer-shell` + Cairo ruler at the top of the screen (with pointer pass-through and `--watch-geo` streaming) drawing a pixel-calibrated scale and live CAD dimensions for the focused window over `.socket.sock`/`.socket2.sock`.
- **`soberano-theme-rs` (Super + Ctrl + B — Theme Engine, Matugen, Animations, Menu, Lock & Soberano Studio)**: Native Rust + GTK4 engine applying all 23 official themes, external Store packages (`.tar.zst` with SHA-256 verification), 26 Wayle bar presets, 20 launcher layouts + 11 surface materials (`menu`), Matugen schemes (`scheme`), Hyprland animation profiles (`animations`), surgical lockscreen/greeter config (`lock`), and adaptive GLSL ES 300 shaders — zero `jq` at runtime; includes the visual studio `Soberano Studio` with **5 tabs** (`Themes`, `Bars · 26`, **`Menu · 20`** with 20 live Cairo miniatures, `Lock · 23` with `Test now` and **`Enable at Login`**, and `Store`).
- **`soberano-theme-hud-rs` (Per-Theme Cairo Engine)**: Unified `--hud <mode>` / `--watch <mode>` binary driving the vector decks, floating *Hanko* seal, mainframe TTY line, Swiss editorial header, corona wings, and horological, sonar, origami, PipeWire VU, and bioluminescent HUDs.
- **`soberano-soundd-rs` (Sound Daemon + CLI)**: Pure Rust resident daemon (`0.6 MB` private / `2.6 MB` RSS, `0` idle wakeups over `.socket2.sock` + D-Bus) and integrated CLI (`--play`, `--boot`, `--ctl`, `--menu`) with zero heavy Bash or `which` dependencies, including fallback for GitHub Store themes.
- **`soberano-power-rs` (Super + G / F2 / Shift + Q — Power, GameMode & Kill Active)**: Zero-dependency engine for power profiles (`eco`/`balanced`/`compute`), `flock`-guarded Extreme GameMode, hardened root helper (`/usr/local/libexec/soberano-power-helper`), and safe active-window termination (`--kill-active` reading `.socket.sock` in pure Rust without `jq`).
- **`soberano-launcher-rs` (`Super + D` / `Super + V` / `Super + C` — Unified Launcher, Visual Clipboard & Calculator)**: Native Rust + GTK4 launcher featuring **20 structural layouts** (`spotlight`, `gnome-grid`, `start-tray`, `android-drawer`, `split-inspector`, `dock-rail`, `command-bar`, `bento-deck`, `terminal-deck`, `corner-pad`, `right-sheet`, `halo-search`, `stage-hero`, `category-hub`, `dual-shelf`, `dynamic-island`, `arcade-strip`, `radial-orbit`, `tactical-hud`, `bottom-strip`) and **11 surface materials** (`auto`/`glass`/`matte`/`brutalist`/`neon`/`paper`/`oled`/`acrylic`/`wireframe`/`clay`/`phosphor`), fuzzy app search + frecency, `>` Soberano actions, visual clipboard history with thumbnails & color swatches, scientific calculator (`DEC`/`HEX`/`BIN`), open window switcher, and `--dmenu` (`884 KB`, `1–9 ms/key`, `0 MB` idle); retires `fuzzel` and `gnome-calculator`.
- **`soberano-shot-rs` (`Print` / `Super + Shift + S` / `Super + P` — Screenshot, Vector Editor & 11×11 Loupe)**: Frozen `zwlr-screencopy-manager-v1` region/monitor capture, built-in Cairo annotation editor (arrows, boxes, ellipses, brush, highlighter, mosaic blur, numbered steps, text), floating pin overlay, and pixel-accurate `11×11` magnified Color Picker (`HEX`/`RGB`/`HSL`, `752 KB`, `0 MB` idle); retires `grim`, `slurp`, `swappy`, and `hyprpicker`.
- **`soberano-polkitd` + `soberano-polkit-rs` (Split Native Polkit Agent)**: Headless pure-`gio` System D-Bus daemon (`388 KB`, `14` `.so` libs, `0` GTK/Qt/GPU, **`1.09 MB PSS`** idle — **`-95.7%` RAM (`23×` less)** than `hyprpolkitagent` Qt6/QML at `25.1 MB TotalPss`) that spawns `soberano-polkit-rs --dialog` themed across all 48 themes only when privilege elevation is requested.
- **`soberano-session-rs` (`Super + X` / `Ctrl + Alt + Delete` — Session & S4 Overlay)**: Native GTK4 layer-shell power overlay (Lock, Suspend, S4 Hibernate with swap/`resume=` check, Reboot, Shutdown, Logout) with safe confirmation (`480 KB`, `0 MB` idle).
- **`soberano-lock-rs` & `soberano-greeter` (`Super + L` / `greetd` Boot — Unified Lockscreen & Login Screen)**: Single Rust engine (`wgpu` + `glyphon`, `ext-session-lock-v1` + `wlr-layer-shell` `--greeter`) with **23 layouts, materials, 60 FPS GPU-reactive animations, and exclusive per-theme DSP `.opus` audio** (`lock`/`key`/`error`/`open` via `pw-play -P` + 9 GitHub Store material presets: 12 WGSL layers), **3D parallax + cursor spotlight via `wl_pointer`**, 32-tap Vogel blur, automatic **Wallpaper Engine** integration, fail-closed PAM/`greetd` IPC, and safe DM/lockscreen migration via `scripts/soberano-setup-greeter.sh` (automatic rollback + permanent `tuigreet` fallback). Retires `hyprlock` and `sddm`.
- **`soberano-audiod-rs` (Super + Alt + O / `soberano-audio` — Audio Manager)**: Native PipeWire/WirePlumber control plane with virtual channels and virtual microphones (`soberano.channel.*`, `soberano.mic.*` with mixing), per-application mixer (priority rules, persistent override, opt-in last channel), automatic profiles per default sink/source, native link routing, TOML scenes, systemd user JSON-RPC daemon, `watch --json`, and themed GTK4 GUI; replaces `pavucontrol` and powers the cockpit/soberano-bar-rs audio surface.
- **`soberano-keybinds-rs` (Super + K / H / ?)**: Interactive keybind HUD in Rust + GTK4 + `gtk4-layer-shell`, replacing the old PyQt6 + Chromium WebEngine layer with instant search, category tabs, and close on `Esc` or outside click.
- **`soberano-hardware-menu-rs` (CPU/RAM/Disk Popover)**: Rust + GTK4 telemetry popover reading `/proc` and `statvfs` directly with zero subprocess forks, Unix-socket toggle, and live Matugen colors.
- **`soberano-wallpaper-watcher-rs` (Live Wallpaper Auto-Mute)**: Lean Rust daemon watching Hyprland focus/fullscreen via `.socket.sock`/`.socket2.sock` and external audio streams via `pactl` (ignoring the wallpaper itself and idle voice chats), muting/unmuting live wallpaper audio and pausing/resuming `mpvpaper` on true fullscreen with zero `hyprctl` polling.
- **`soberano-dashboard-rs` (Adaptive Dashboard)**: Rust + GTK4 dashboard adapting the bar emblem, internal visual archetype (Cyber HUD, Apple Control Center, Glass Crystal, Zen Editorial, Retro Mainframe, Drafting Sheet, Portal Lab C-137, Occult Sanctum, Horology, Sonar PPI, Origami Bauhaus, Mastering Deck, and Biolum Sanctuary), volume/player sliders, and quick actions to the active theme.
- **`soberano-cursors-gen-rs` (Per-Theme Cursor Compiler)**: Parallel Rust compiler (`librsvg` + Cairo + Deflate ZIP `.hlc`) that generates and applies all 48 dual cursor packs (23 native + 25 Store: vector `Hyprcursor` + multi-DPI `Xcursor`) in milliseconds.
- **`soberano-sysup-rs` (Update Center, Scheduler, Native Builds & Autonomous Mode)**: GTK4 (`layer-shell`) update hub with full visual parity across all 48 themes via `soberano-theme-style` + live `gio::FileMonitor` (opened via left-click on the bar update button, `Super + Alt + U`, or the native Launcher) plus `--cli`, unifying the build profile in `~/.config/soberano/system.conf` (`fast`/`binary`, `aur`/`partial`, `source` via `pkgctl`/`makepkg -march=native`), supporting **Soberano Only** (no `sudo`) or **Update All**, configurable scheduling (`Manual`, `Auto (2h)`, or `Daily HH:MM`), opt-in **Headless Autonomous Mode** (1× password on enable to install `/usr/local/libexec/soberano-sysup-helper` + wildcard-free `visudo` rule + `soberano-sysup-auto.timer`, with gaming/fullscreen/battery guards and 1-click revoke), and safe legacy package retirement (`pavucontrol`/`hyprlock`/`quickshell`).
- **Client-side optimized builds (`target-cpu=native` + `mold`/`lld` + Anti-OOM)**: During `install.sh` (**Full** or **`--minimal`** profile, binary or **`--source`** mode), packages and tools are calibrated to the client's real CPU (`x86_64`, Zen 1–5, Intel, VMs, or `aarch64`) with RAM-aware thread caps.
- **Modular native suite layout**: Source code for all **25 Rust crates** (**25 native binaries** + internal library `soberano-theme-style` + `cdylib` shim `libsoberano_lwe_mouse.so`, totaling **`32.89 MiB`** with LTO + strip, 0% Python, 0 runtime `jq`) lives cleanly in `tools/` with a single `build.sh` and per-crate READMEs — see the full index in [`tools/README.md`](tools/README.md).
- **Reproducible local benchmarks**: Run `./bench/run.sh` (or `./bench/run.sh --markdown`) to measure live Private/PSS/RSS via `/proc/<pid>/smaps_rollup`, CPU%, Hyprland socket IPC latency, and binary sizes on your own hardware.

### Proven Consumption Reduction (Measured `2026-12-22`)

Measured live via `/proc/<pid>/smaps_rollup` on `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, median Hyprland IPC **`0.01 ms`** (`0.01–0.06 ms`):
- **Entire 6-process resident session:** **`149.8 MB PSS`** (`134.4 MB` Private, `210.7 MB` RSS — **`-49.4%` vs `v2.4.5`'s `296.3 MB PSS`**) — `Hyprland` `124.2 MB`, `soberano-bar-rs` `22.4 MB` active (`13.8 MB` idle, `0 GPU FDs`), `awww-daemon` `0.3 MB`, `soberano-soundd-rs` `0.5 MB`, `soberano-audiod` `2.1 MB`, and `soberano-polkitd` `0.4 MB` (`1.09 MB` peak). All **18 on-demand tools stay at `0.0 MB` idle**.

| Desktop Layer | Before (Legacy Third-Party Stack) | Today (Soberano Native Rust Ecosystem) | Measured Gain |
| :--- | :--- | :--- | ---: |
| **Desktop Shell / Bar** | `wayle` (`wayle-bin` GTK4 · **173.8 MB PSS**, **23 GPU FDs**) | `soberano-bar-rs` (pure Rust `wl_shm` + Cairo · **13.8–22.4 MB PSS**, **0 GPU FDs**) | **`-87.1%` to `-92.1%` PSS · `0` GPU** |
| **Resident Polkit Agent** | `hyprpolkitagent` (Qt6/QML/Kirigami · **25.1 MB** TotalPss) | `soberano-polkitd` (GIO headless · **0.4–1.09 MB PSS**, 0 Qt/GTK) + ephemeral GUI | **`-95.7%` RAM (`23×`)** |
| **Theme HUDs (3×)** | GTK4 Vulkan/GL with persistent GPU context | `theme-hud` · `cockpit-bar` · `draft-ruler` (pure 2D Cairo) | **`-73%` PSS · `0` GPU FDs** |
| **Launcher + Calc + Clipboard** | `fuzzel` + `gnome-calculator` (**11.67 MiB** + libadwaita/gtksourceview5) | `soberano-launcher-rs` (**884 KB** · 20 layouts + 11 materials · `1–9 ms`) | **`-93%` disk · `0 MB` idle** |
| **Screenshot + Editor + Picker** | 4 packages: `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 KB** · 1 binary, 11×11 loupe + Cairo) | **`4→1` bin · `0 MB` idle** |
| **PipeWire Audio & Routing** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2.6 MB PSS**, 0 GTK) + on-demand GUI | **`0` GTK libs · `0 MB` GUI** |
| **Overview & Visual Alt+Tab** | `quickshell` (**6.20 MiB** + resident Qt6/QML/Wayland) | `soberano-overview-rs` + `soberano-switcher` (**848 KB**) | **`0` Qt6 · `0 MB` idle** |
| **Login & Lock Screen** | `sddm` (**5.35 MiB** + Qt6/Xorg) + `hyprlock` (**0.86 MiB**) | `soberano-lock-rs` + `soberano-greeter` (single 60 FPS WGSL engine) | **`0` Xorg · `0 MB` post-login** |

---

## Component Stack

| Component | Binary | Primary Role |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Wayland window manager configured 100% in native Lua (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `soberano-bar-rs` | Pure-Rust Wayland Bar (`0 GTK4 / 0 GPU FDs`, `13.8–22.4 MB PSS`), Notifications, SNI+DBusMenu Systray, Popups, OSD, CAVA & Matugen (retires `wayle-bin`) |
| **Launcher / Calc / Clip** | `soberano-launcher-rs` | 20 structural layouts + 11 materials, fuzzy apps, visual clipboard, scientific calc & `--dmenu` (retires `fuzzel` + `gnome-calculator`) |
| **Screenshot & Picker** | `soberano-shot-rs` | Frozen `zwlr-screencopy`, Cairo annotation editor, floating pin & 11×11 loupe (retires `grim`/`slurp`/`swappy`/`hyprpicker`) |
| **Overview & Alt+Tab** | `soberano-overview-rs` | Workspace grid with live thumbnails + visual MRU `soberano-switcher` (retires `quickshell`) |
| **Lock & Login Greeter** | `soberano-lock-rs` / `soberano-greeter` | 60 FPS `wgpu` + 23 WGSL themes for `ext-session-lock-v1` and `greetd` login (retires `hyprlock` + `sddm`) |
| **Polkit & Session** | `soberano-polkitd` + `soberano-session-rs` | `1.09 MB PSS` headless Polkit agent (`-95.7%` vs `hyprpolkitagent`) + native S4/power overlay |
| **PipeWire Audio** | `soberano-audiod` + `soberano-audiod-rs` | `2.6 MB PSS` headless control plane + themed virtual channels/mics GUI (retires `pavucontrol`) |
| **Color & Wallpapers** | `matugen` + `awww` + `wallpaper-picker-rs` | Real-time Material Design 3 palette + static/Steam Workshop QR/LWE `165 fps` engine |
| **Updates & Migration** | `soberano-sysup-rs` + `soberano-setup-greeter.sh` | Unified update/autonomous hub + safe DM/lockscreen migration with automatic rollback |
| **Native Steam Client** | `soberano-steam-rs` *(optional opt-in)* | Native Rust + GTK4 Steam client (`0% CEF`, `129–159 MB PSS` vs `~800 MB`), full Store, 16-worker parallel CDN, 4 layouts + 8 Matugen materials, on-demand Steam bridge auto-shutdown |

---

## Project Flow (Self-Contained Rust Ecosystem)

Only **6 base processes** stay resident throughout the session (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod`, and `soberano-polkitd` — **`149.8 MB PSS` total**, down **`-49.4%`** from `v2.4.5`, with all 4 Soberano daemons running at **`0 GPU FDs`**). All **19 interactive tools** launch on demand as native Rust binaries and return 100% of their RAM (`0.0 MB` idle) on exit:

```mermaid
flowchart LR
  subgraph S["01 - Boot & Resident Session (6 procs · 149.8 MB PSS)"]
    Boot["greetd + soberano-greeter (tuigreet fallback)"] --> Hypr["Hyprland (Native Lua · 124.2 MB PSS)"]
    Hypr --> Bar["soberano-bar-rs (wl_shm + Cairo · 13.8-22.4 MB PSS · 0 GPU)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock · 0.5 MB PSS)"]
    Hypr --> Audiod["soberano-audiod (PipeWire · 2.1 MB PSS)"]
    Hypr --> Polkit["soberano-polkitd (GIO D-Bus · 0.4-1.09 MB PSS)"]
  end

  subgraph T["02 - Themes, 20-Layout Menu, Steam · 8, Live Wallpaper & Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["soberano-bar-rs, Launcher, Steam, Kitty, Btop, GTK, Cursors"]
    Theme["soberano-theme-rs (6 Tabs: 23 Themes, 26 Bars, 20 Menus, 23 Locks, 8 Steam, 25 Store)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (adaptive Matugen Cairo -73% PSS)"]
    WP["wallpaper-picker-rs (awww + Steam Workshop QR + LWE 165 fps)"] --> Overlay["v3-hardlink Overlay + PKGV + 125 Hz Shim + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - 19 On-Demand Rust Tools (0.0 MB Idle)"]
    Ondemand["launcher-rs, shot-rs, session-rs, polkit-rs, lock-rs, audiod-rs, sysup-rs, steam-rs, overview/switcher, keybinds, hardware, dashboard, display"] --> Release["Live inotify theme hot-reload & 0 MB on close"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 literal actions)"]
  end

  subgraph M["04 - Safe Upgrade, DM Migration, Autonomous Mode & QA"]
    BootInstall["curl install | bash -> install.sh"] --> SysUpd["soberano-sysup-rs + migrations/0009 + soberano-setup-greeter.sh"]
    SysUpd --> Builds["binary/partial/source profiles + Game/Battery Guard + Arch/CachyOS VM QA"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + D / P / X / A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

- **`v2.9.0` / `v2.9.1` Highlights — Soberano Steam (`soberano-steam-rs`, 0% CEF), Full Native Store, 16-Worker CDN, 8 Matugen Materials & Zero-Annoyance Opt-In**:
  - **Native Rust + GTK4 Steam Client (`0% Chromium/CEF`, `129–159 MB PSS` vs `~800 MB` official Steam)**: full Steam Store explorer (`199k+` games, BRL pricing, filters, 430 tags, 20-screenshot lightbox, hardware-accelerated HD trailers via `mpv`/`gst-play-1.0`, Steam Reviews, live ProtonDB, live player counts, editions, clickable DLCs, requirements, news and global achievements).
  - **Instant Offline Library + Live Steam CM + 16-Worker Parallel CDN**: reads binary `appinfo.vdf` / `packageinfo.vdf` / `localconfig.vdf` / `librarycache/*.json` in `~36 ms` CPU for all installed & owned games, syncs via Steam CM WebSocket/Protobuf (QR Code auth, Steam Family Sharing, live friends/chat, Steam Cloud), and downloads depots across 16 parallel workers (`AES-256`, `Zstd`/`LZMA`, `pwrite64`, `SHA-1` resume).
  - **4 Layouts + 8 100%-Matugen Materials + Studio `Steam · 8` Tab**: live hot-reload across `Classic`, `Showcase`, `Compact`, `Shelf` and 8 zero-hex materials (`auto`, `deck-oled`, `prism-glass`, `cyber-hud`, `carbon-forge`, `editorial-paper`, `phosphor-crt`, `matte-studio`), single-window focus guard, custom collections & custom hero/cover art.
  - **On-Demand Silent Steam Bridge Auto-Shutdown (`--watch-bridge`) & Smart Opt-In (`features.conf`)**: automatically detects `steam_api64.dll`/`libsteam_api.so`, launches silent Steam only when required, monitors `/proc` (even if you close the Soberano Steam window mid-game via a `~1.5 MB` zero-GTK watcher) and runs `steam -shutdown` cleanly when your game exits (`0 MB` idle). Managed by `soberano-steam-feature.sh` (`SOBERANO_STEAM=enabled|disabled` in `~/.config/soberano/features.conf`): asks/decides **once** and never bothers users who opt out, with 1-click toggle anytime in Soberano Studio (`Steam · 8`).

- **`v2.5.0` Highlights — Native Rust Wayland Shell (`soberano-bar-rs`) Retiring `wayle-bin` (`-49.4%` Total Session RAM, `0 GPU FDs`, `328 ms` Theme Switch)**:
  - **Zero-GTK4 Pure-Rust Shell (`tools/soberano-bar-rs`)**: replaces `wayle-bin` (`173.8 MB PSS`, `23 GPU FDs`) with a native `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + GIO D-Bus shell running at **`13.8 MB` idle / `22.4 MB` active PSS (`-87.1%` to `-92.1%` RAM)** and **`0 GPU FDs`**, cutting total 6-process base session RAM from `296.3 MB` down to **`149.8 MB PSS` (`-49.4%`)**.
  - **Full 48-Theme & 26-Bar-Preset Parity**: parses `~/.config/wayle/config.toml` and `_external_theme.scss`, renders all 23 built-in visual DNAs with asymmetric corner radii and horizontal/vertical rails, adapts all 28+ secondary Cairo HUD modes (`soberano-theme-hud-rs`) to Matugen dynamically, and cuts full theme-switch latency from `>3.5 s` down to **`~328 ms`**.
  - **Complete Interactive Desktop Shell**: built-in `org.freedesktop.Notifications` daemon (toasts, history, DND), `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` depth-2 systray (PNG/ARGB32 icons, nested submenus with `‹ Voltar`, Ayatana left-click menus, Hyprland Lua cross-workspace window focusing), MPRIS2 media popup, Calendar, Network, OSD, `wp_cursor_shape_v1` hand pointers, and a **4-byte `wp_viewporter` full-screen backdrop** that closes any popup on outside click.
  - **Seamless Migration (`migrations/0009-wayle-to-soberano-bar.sh`)**: safely transitions existing systems from `wayle.service` to `soberano-bar.service` and retires `wayle-bin` through `soberano-cleanup-legacy.sh`, validated end-to-end on clean Arch Linux and CachyOS KVM VMs.

- **`v2.3.2` Highlights — Live 60 FPS Lockscreen (23 WGSL Architectures + `wl_pointer` Parallax + `Lock · 23` Tab + Wallpaper Engine)**:
  - `soberano-lock-rs` now renders **23 distinct structures/layouts, materials, and 60 FPS GPU-reactive animations** (one for every native theme + 9 Store material presets `24..=32`), 100% tinted by the active wallpaper's Matugen palette (zero hardcoded hex) with smooth **32-tap Vogel disk blur**.
  - **Full GPU reactivity (0 MB extra video overhead, configurable in `[motion]`)**: **12 dedicated WGSL layers** covering all 23 themes (spores + caustics in `Biolum Reef`, 3D petals in `Tokyo Sakura`, Aurora curtains + 9-band EQ in `Aurora Soundstage`, neon rain + scanner in `Cyberpunk`/`ROG`, CRT phosphor + reels/VU in `Retro`/`Tape`, spiral vortex in `Portal C-137`, embers + rotating sigil in `Baphomet`, solar corona in `Crimson Eclipse`, liquid glass in `Frost`/`macOS`, fireflies/bokeh in `Everforest`/`Velvet`/`Archipelago`, silk mist in `Zen`/`Nordic`/`Origami`, laser horizon + pulsing beacon in `Stealth`, radar with blips in `Sonar`), **3D parallax + cursor spotlight via `wl_pointer`**, `520 ms` entrance transition, expanding halo + charge bar while typing, PAM scanner wave, and crimson shock on wrong password.
  - **Dedicated `Lock · 23` tab in Soberano Studio (`soberano-theme-rs lock`)**: lets you choose a standalone lockscreen theme independent from the desktop (or `Auto · Follow Desktop`), featuring **23 Cairo vector thumbnails mirroring each theme's exact DNA 1:1**, quick toggles (`GPU: ON/OFF`, `60/30 FPS`, `Background: Auto/Image/Color`, **`Sound: ON/OFF`**), a `Test now` button, and surgical edits to `~/.config/soberano-lock/config.toml` that preserve `[auth]`.
  - **Per-theme native DSP audio on the lockscreen (`[audio]`)**: each of the 23 themes plays its own exclusive `.opus` suite — `lock.opus` on lock, **`key.opus` while typing your password** (23 unique tactile timbres synthesized in `soberano-sounds-gen-rs`, `38 ms` debounce), `error.opus` on wrong password, and `open.opus` on unlock — via `pw-play -P` (immune to WirePlumber stream-restore), following the selected lockscreen theme even when different from the desktop.
  - **Automatic Wallpaper Engine integration (`soberano_livewallpaper.state`)**: when a video live wallpaper is active (Steam Workshop / Wallpaper Animator), the lockscreen loops **the exact video** via `ffmpeg` (with automatic static fallback); for 3D/Web scenes, it renders the captured real frame from `~/.cache/soberano_thumbnails/palette_<id>.png` harmonized with the Matugen palette.
  - Removed Color Emoji fonts from the locker's internal font database + weight snapping within the active family, eliminating erroneous `0–9` digit fallback in `cosmic-text` on Arch/CachyOS.

### `v2.3.1` Highlights
- **Opt-in Headless Autonomous Mode (`soberano-sysup-rs` + `soberano-sysup-helper`)**: disabled by default; when enabled in the panel (one single password prompt), installs `/usr/local/libexec/soberano-sysup-helper` (`root:root 0755`), `/etc/sudoers.d/50-soberano-sysup` validated with `visudo -cf` and **zero wildcards** (only `--helper-pacman-syu`, `--helper-trigger-now`, and `--helper-sync-schedule`), and the `soberano-sysup-auto.timer` system unit. Every run checks GameMode/active games/fullscreen in Hyprland, discharging battery, network, and `/var/lib/pacman/db.lck` (deferring politely), updates signed official repos (`pacman -Syu --noconfirm`, never `--overwrite`), drops privileges via `runuser` to sync Soberano, notifies about pending AUR or kernel/NVIDIA upgrades (never auto-reboots), and revokes completely in 1 click.
- **Direct access to Update Center**: left-clicking the Wayle/Cockpit bar update button now opens `soberano-sysup-rs` directly (right-click runs quick sync `soberano-update.sh`), alongside **`Super + Alt + U`** and **`Soberano Update`** in Fuzzel (`~/.local/share/applications/soberano-sysup.desktop`).
- **True live theme hot-reload across all open GTK4 panels**: `soberano-audiod-rs`, `soberano-sysup-rs`, `wallpaper-picker-rs`, and `display-picker-rs` now use directory inotify monitors (`~/.config/gtk-4.0` + `~/.cache`, 2 FDs, zero polling) with trailing-edge debounce (`150 ms`), `STYLE_PROVIDER_PRIORITY_USER + 1`, live light-theme syncing (`matugen_light`), and complete GTK4 widget coverage (`headerbar`, `notebook`, `dropdown`, `popover`, `entry`) without closing and reopening windows.
- **End-to-end QA across both distros**: verified on disposable KVM VMs for **pure Arch Linux (`24/24 PASS`)** and **real CachyOS (`26/26 PASS`)**, including `NOPASSWD: ALL`-revoked autonomous helper verification, non-root status (`STATUS_USER=1`), GameMode deferral, full revocation, and real S4 hibernation.

### `v2.3.0` Highlights
- **Native lockscreen `soberano-lock-rs` (`Super + L`)**: built in Rust on `ext-session-lock-v1` + `wgpu` + `glyphon`, with adaptive rendering across all 48 themes/Matugen, video/25-tap blur, localized clock, dedicated-thread PAM (fail-closed), and a security boundary preventing external Store `lock.toml` files from overriding `[auth]` or `[profile]`; `soberano-dashboard-rs` lock button wired directly to the new binary.
- **Native audio manager `soberano-audiod` / `soberano-audiod-rs` (`Super + Alt + O` / `soberano-audio`)**: split architecture with headless daemon (`soberano-audiod`, 0 GTK/GLib/EGL libs, **2.6 MB PSS**) and themed GTK4 GUI matching all 48 themes (`soberano-theme-style`, zero hardcoded hex); delivers virtual output channels, virtual microphones (`Audio/Source/Virtual` with mix), priority per-app rules with persistent overrides, automatic per-device profiles, TOML scenes, and `watch --json`; `soberano-soundd-rs` now uses `pw-play -P` to shield sound effects from WirePlumber stream-restore.
- **Unified Update, Scheduling & Native Build Center (`soberano-sysup-rs` + `soberano-sysup-run.sh` + `soberano-update.sh`)**: unifies the build profile (`fast`/`binary`, `aur`/`partial`, `source`) in `~/.config/soberano/system.conf`, fixes native build order (`git pull` before `tools/build.sh --force --clean`), integrates **Soberano Only** (no `sudo`) and **Update All**, provides configurable scheduling (`Manual`, `Auto (2h)`, `Daily HH:MM` via systemd drop-ins) + discreet Arch/AUR notifications, and matches all 48 themes via `soberano-theme-style` + `gio::FileMonitor`.
- **Safe legacy package retirement (`soberano-cleanup-legacy.sh`)**: removes `pavucontrol`, `hyprlock`, or `quickshell` only when nothing else depends on them (`Required By = None`) and the matching Rust replacement passes integrity checks (available in `install.sh`, CLI, and a conditional banner inside the Update Center).
- **Full high-refresh pacing in Wallpaper Engine (`165 Hz` / `240 Hz`)**: `soberano-lwe-mouse-shim` now enforces `eglSwapInterval(display, 0)` per EGL surface (tracked via `eglDestroySurface`) and `wallpaper-picker-rs` automatically lifts the effective LWE cap (`effective_lwe_fps`) above the detected `max_refresh_hz` to neutralize LWE's post-frame `usleep` and lock a steady `165 swaps/s` on a `165 Hz` panel.

### `v2.2.3` Highlights
- **Built-in Steam Workshop, QR Code Login & multi-criteria `SFW`/`18+` filters (`wallpaper-picker-rs --workshop`)**: new **Steam Workshop** tab inside the GTK4 picker with **Browse** and **Subscribed** modes (account cloud + `appworkshop_431960.acf` + offline fallback), search by term/URL/ID, sorting (`Trending`, `Top Rated`, `Most Recent`), types (`Scene`, `Video`, `Web`), quick rating switch (**SFW** / **All (+18)** / **18+ (Mature)** / **Questionable**), and collapsible drawer (`GtkRevealer`, `0 px` closed) for **Period (`days=`)**, **Resolution** (auto-detecting the active Hyprland display), **Genre**, and automatic Windows `.exe` app exclusion, plus passwordless official pairing via **Cairo vector QR Code (`IAuthenticationService` + Steam Guard Mobile)** and 1-click subscribe.
- **1-round-trip HTTP/2 pipeline, fast cache & bounded RAM**: reads embedded SSR JSON (`valve-ssr-data`) in one HTTP/2 `--compressed` request (eliminating the second `GetPublishedFileDetails` round-trip), keeps a disk TTL cache (`10 min`, max `4` queries in `workshop_query_cache.json`), prioritizes the first `9` visible cards in an HTTP/2 wave (`curl --parallel --parallel-max 12` + `stdbuf -oL`) at native creator quality, caps disk thumbnail cache (`150` items in `workshop_thumbs_hq`), keeps a 4-page texture-free RAM ring cache, and performs viewport-aware non-upscaling hydration/eviction via `Pixbuf::file_info` (`release_textures()` on tab leave); credentials (`steamLoginSecure` + `sessionid`) flow over `stdin` (`0700`/`0600` in `~/.config/soberano/steam/`, RAII ephemeral cookie jars outside `/proc/<pid>/cmdline`), offer silent Steam startup (`steam -silent`) or `steam://open/downloads`, and watch `workshop/content/431960/` every 2s.

### `v2.2.2` Highlights
- **Full-disk guard, adaptive swapfile & Btrfs replacement (`soberano-power-rs`)**: when setting up S4 hibernation, `--hibernate-setup` allocates full RAM size when `RAM + 12 GiB` is free, automatically sizes a compact swapfile (`>= 60%` of RAM, minimum `4 GiB`) while keeping a strict `8 GiB` free headroom on `/` for smaller SSDs, aborts before prompting `sudo` if the disk cannot fit the safe minimum — guiding users to `Suspend` (`S3` in RAM, `0 GB` disk) — and automatically replaces undersized pre-existing swapfiles (like `archinstall`'s `512 MiB` Btrfs `/swap/swapfile`).
- **End-to-end S4 KVM validation (`qa-vm.sh`)**: in addition to the 23-theme suite, `power-helper`, and shaders, disposable Arch (`13 PASS`) and CachyOS (`15 PASS`) VMs run `--hibernate-setup`, reboot into the kernel with `resume_offset`, perform real QEMU ACPI S4 power-off, and resume via open DRM + Btrfs + GRUB preserving `boot_id` and live RAM state.

### `v2.2.1` Highlights
- **Modern NVIDIA (`595+`/`620+`), Early KMS & `gpu_unlock` S4 hardening**: `soberano-power-rs` now detects `NVreg_UseKernelSuspendNotifiers=1` (preventing conflicts with legacy `nvidia-hibernate`/`nvidia-resume` units on newer drivers) and blocks unsafe S4 hibernation when initramfs loads NVIDIA Early KMS (`10-chwd.conf`) or when `gpu_unlock` is loaded (`PM_POST_SUSPEND` only, incompatible with `PM_POST_HIBERNATION`), preventing black screens on resume and steering users to `Suspend` (S3 in RAM in ~1–2s).

### `v2.2.0` Highlights
- **Minimal Input Latency, Competitive Tearing & PipeWire Audio**: `inputs.lua` locks a `flat` mouse curve (`sensitivity = 0.0`) with crisp keyboard repeat (`repeat_delay = 220`, `repeat_rate = 45`); `windowrules.lua` enables `immediate = true` on game windows for VSync-queue-free scanout whenever `GameMode` turns on `allow_tearing = true`; `soberano-power-rs` fixes the removed Hyprland `misc.vfr` key and forces `clock.force-quantum = 256` during gameplay on top of the `50-soberano-lowlatency.conf` PipeWire profile (`quantum = 512`, `min-quantum = 64`).
- **Bulletproof Wallpaper Engine restoration after GameMode**: leaving `GameMode` (`Super + G`), `soberano-power-rs` detects `soberano_livewallpaper.state`, invokes `wallpaper-picker-rs --live-restore` (`skip_palette_sync` without double-restarting Wayle or re-running Matugen unnecessarily) before raising Wayle, and falls back safely to static `awww` only if the target no longer exists.
- **Multi-hardware Hibernation & Hybrid Sleep (`--hibernate-setup` and Dashboard)**: `soberano-power-rs` adds real diagnostics (`--hibernate-status`), safe triggers (`--hibernate` / `--suspend-then-hibernate`), and an interactive setup supporting `Limine` (preserving custom entries and `limine-enroll-config`), `systemd-boot` (skipping `lockdown` entries), `GRUB`, `ext4`/`xfs`/`btrfs` (`map-swapfile` and `chattr +C`), `ZRAM` (low-priority `pri=10` swapfile with zero runtime impact), and **NVIDIA** GPUs (`PreserveVideoMemoryAllocations=1`, on-disk `/var/tmp`, and `nvidia-hibernate`/`nvidia-resume`). `soberano-dashboard-rs` adds `Hibernate` in an adaptive `3×2` grid with right-click for `Hybrid Sleep` (wakes from RAM in ~1–2s, hibernates to disk at 0W after 30 min).

### `v2.1.9` Highlights
- **Custom emblems across 100% of themes (`Themes`, `Store · GitHub`, and `Dashboard`)**: `soberano-theme-rs` caches the `emblem.svg` of all 25 Store themes as `-symbolic.svg` (auto-recolored by GTK4) and removes the `preferences-desktop-theme-symbolic` fallback (blue Papirus icon), showing exclusive emblems across every Store card, Studio header, and `soberano-dashboard-rs`.
- **Full Matugen/GTK integration in the File Manager (Nemo & Libadwaita/GTK4 parity)**: fixed specificity conflict with `adw-gtk3` in `gtk3-colors.css` (`places-treeview` and `.nemo-window .view`), added per-theme font/radius sync via `soberano-theme.css`, live refresh for open GTK3 windows right after `matugen`, Hyprland `opacity = 1.0 override`, and clean `rubberband` styling eliminating selection trails.

### `v2.1.8` Highlights
- **Native GitHub Store updates (`store upgrade`)**: the `Store · GitHub` tab in `soberano-theme-rs` compares locally installed versions against the remote catalog (`is_version_newer`), displays a `↻ vX.Y.Z` chip with old/new version info, and offers **`⬆ Update`** / **`⬆ Update & Apply`** / **`⬆ Update installed (N)`** with SHA-256 atomic replacement (never deletes local themes when offline or corrupted). From CLI/updater, `soberano-theme-rs store upgrade [--quiet] [--no-apply]` automatically upgrades external packages during `soberano-update`.
- **External theme preservation in `soberano-update`**: keeps active Store themes (`ext:<slug>`) and `matugen-light` state intact when `config/wayle/` receives upstream updates (preventing `WayleBarPresetSelect.sh` overwrites) and restarts `soberano-cockpit-bar-rs`, `soberano-draft-ruler-rs`, and `soberano-theme-hud-rs` across both source builds and `--binary` deliveries.

### `v2.1.7` Highlights
- **Live visual previews for all 26 bars (`Bars · 26`)**: the bar tab in GTK4 studio `soberano-theme-rs` renders a 3-column grid of real-time Cairo mini-desktops (`264×132`) tinted by the active Matugen palette for each of the **26 Wayle presets**, accurately illustrating edge (`Top`, `Bottom`, `Vertical`), islands vs full bar vs notch, translucency, rounding, Hyprland gaps, CAVA spectrum, and companion HUD (*Cockpit Dual*, *CAD Ruler*, or *Cairo HUD*).
- **Universal discreet upgrade button**: all **26 native presets** (including a dedicated button in `soberano-cockpit-bar-rs`) and all **25 Store themes** (`v3.2.1`) include quick update access with subtle styling when synced (`--accent` on hover or when commits are pending).
- **Complete metrics, Store `v3.2.1`, and website audit**: synced live screenshots of `Bars · 26` and the rebuilt Store (`25` themes in `ViniciusPHDU20/soberano-themes`), alongside exact counts of binaries, 48 fonts/cursors, 480 `.opus` sounds, and 201 wallpapers across the project and website.

### `v2.1.6` Highlights
- **Wave 2 `v3.2.0` catalog rebuilt from scratch (`48/48` fonts + `48/48` cursors + `48/48` DSP packs)**: replaced every repetitive clone with **20 radically distinct architectures**, including 7 genuine light/paper/enamel themes via `matugen_light` (`matugen -m light` + `adw-gtk3` + `Papirus-Light`: *Yamanote Shinjuku*, *Ruled Looseleaf*, *Teenage Field*, *E-Ink Broadsheet*, *Celadon Porcelain*, *Alpine Sunlit*, *Acrylic Studio Clean*), 6 dedicated Valve universes (*City 17 Citadel*, *Aperture Overgrown*, *Black Mesa HEV*, *Counter-Strike Tactical*, *Dota Ancients*, *Mann Co. TF2*), and 7 analog/mineral/CRT themes (*Cassette Deck 80s*, *Cyanotype CAD Pro*, *Amber VFD Rack*, *Copper Astrolabe*, *Phosphor P39 Matrix*, *Terracotta Clay*, *Arctic Hydrophone*).
- **Non-obstructive Cairo HUDs (`Layer::Bottom`)**: stamps, oscilloscopes, HEV/radar gauges, and desktop seals without `exclusive_zone` now run strictly on `Layer::Bottom` (auto-hiding under fullscreen), guaranteeing open windows are never obscured by floating widgets; `Layer::Top` is reserved strictly for slim continuous reserved bars (`26–42px`).

### `v2.1.5` Highlights
- **20 new exclusive multi-edge Store themes (`soberano-themes` · 25 Store / 48 total)**: includes 8 Valve-inspired architectures (*City 17 Combine*, *Aperture Sector 7*, *Black Mesa HEV*, *CS2 Tactical*, *Dota Ancients*, *Mann Co. Badlands*, *Quarantine Parish*, *Zenith Xen*) and 12 original architectures (*Ink Notebook*, *Cassette 80s*, *Master CAD Schematic*, *Vortex Observatory*, *Brutalist Bauhaus*, *Akira Neo-Tokyo*, *Valkyrie Basalt*, *Amber Oscilloscope*, *Botanical Herbarium*, *Magma Foundry*, *Arctic Hydrophone*, and *Velvet Vinyl Lounge*) — each with an exclusive Cairo HUD in `soberano-theme-hud-rs`, dedicated dual cursor, custom 10-sound `.opus` DSP pack (250 Store sounds total), SVG emblem, and 48/48 distinct official Arch fonts.
- **Wayle bar icons 100% aligned to `--accent`**: fixed module mapping for `volume`, `netstat`, `network`, `cpu`, `ram`, `storage`, `weather`, and `notifications` across `_icons_depth.scss`, `_nordic.scss`, `_everforest.scss`, and `config/wayle/config.toml` (`border-accent`), removing Wayle 0.7.1's default orange (`--red`) fallback on sound and network.
- **Strict `ext:<slug>` resolution**: `soberano-theme-rs` resolves `ext:` prefixes directly to installed external themes without shadowing by native theme aliases.

### `v2.1.4` Highlights
- **Zero `jq` in keybinds and runtime**: active window/process kill (`Super + Shift + Q` → `soberano-power-rs --kill-active`), Matugen scheme switcher (`MatugenSchemeSelect.sh` → `soberano-theme-rs scheme`), animation picker (`HyprAnimationsSelector.sh` → `soberano-theme-rs animations`), and audio boot/control/menu (`soberano-sound*.sh` → `soberano-soundd-rs`) migrated to pure Rust reading `.socket.sock` and TOML/conf directly with no external forks.
- **Frictionless Live Wallpaper (`linux-wallpaperengine`)**: flicker-free background swap, compatible shader overlay (`v3-hardlink`) fixing mouse trails/particles, `PKGV` capability inspection/filtering (patching `_rt_FullDepthBuffer`), canonical Steam Workshop deduplication, and `libsoberano_lwe_mouse.so` at `125 Hz` with `eglSwapInterval(0)` for full 165 Hz pacing.
- **Update & diagnostics integrity**: `soberano-update` and `soberano-doctor` preserve local native builds (`LOCAL_BINARIES`, including `libsoberano_lwe_mouse.so`) via `ETXTBSY`-safe atomic swaps and verify the shim + clean portability on Arch and CachyOS VMs prior to release.

---

## How to Install

### 1. Quick Install (1 command — Arch Linux & CachyOS)
Works straight from the TTY in `bash`, `zsh`, `fish` (CachyOS default shell), and `sh`. The bootstrap verifies the published tag and commit hash on GitHub before handing off to `install.sh` (interactive `dialog` TUI):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

To inspect the hardware diagnostic report without modifying packages or files (`--dry-run`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> The installer respects existing virtual package providers via `pacman -T` (`jack2` on CachyOS, `rustup`, `NVIDIA-MODULE`), preventing package conflicts under `--noconfirm`.

### 2. Manual Install via Git
If you prefer cloning the repository manually (`sudo pacman -S --needed git base-devel`):

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # safe simulation (dry-run)
./install.sh          # full installation
```

### 3. Automated Clean VM QA (Arch + CachyOS)
The repository includes a disposable KVM harness (`tools/qa-vm.sh`) validating static invariants, clean installation, live `greetd` → `start-hyprland` → soberano-bar-rs sessions, all 23 themes (0 GLSL errors), and Matugen adaptation on both **pure Arch Linux** and **real CachyOS** (`cachyos-v3` + `jack2` + `fish`):

```bash
./tools/qa-vm.sh --static-only        # local static checks (no VM)
./tools/qa-vm.sh --distro arch        # disposable pure Arch Linux VM
./tools/qa-vm.sh --distro cachyos     # disposable real CachyOS VM
./tools/qa-vm.sh --distro both        # full suite on both distros
```

---

## Update Center & Autonomous Mode

**Soberano Update** (`Super + Alt + U`, left-click the bar update button, or `Soberano Update` in the Launcher) brings system and project updates together in one native GTK4 panel (`soberano-sysup-rs`):

- **Unified profiles (`~/.config/soberano/system.conf`)**: honors what you chose at install — `fast` (portable binaries), `aur` (AUR + 25 natively compiled Rust binaries), or `source` (official packages via `pkgctl`/`makepkg -march=native`).
- **Soberano Only (no `sudo`) vs Update All**: sync just the Soberano project without a password, or run the full cycle (Arch/CachyOS + AUR + Soberano).
- **Configurable schedule**: **Manual**, **Auto (2h)** (`soberano-autoupdate.timer`), or **Daily at `HH:MM`** via systemd drop-ins — always passwordless for the Soberano repo, with discreet notifications for pending Arch/AUR packages.
- **Headless Autonomous Mode (opt-in, 1× password)**: off by default; if you want the scheduler to handle official system updates too without repeated password prompts, click **Enable (1× password)** in the panel. It installs `/usr/local/libexec/soberano-sysup-helper` (`root:root 0755`), a wildcard-free `/etc/sudoers.d/50-soberano-sysup` rule validated via `visudo -cf`, and `soberano-sysup-auto.timer`. Each headless cycle automatically defers during games/GameMode/fullscreen or battery power, never uses `--overwrite`, never auto-reboots, and can be revoked in 1 click (**Revoke**).
- **Manual CLI**: at any time, you can run:
  ```bash
  soberano-update              # updates only the Soberano project (no sudo)
  soberano-sysup --cli         # full interactive TTY menu
  soberano-sysup --auto-status # checks autonomous mode state
  ```

### Update Guarantees & Safe Login/Lockscreen Migration

- **Safe Display Manager & Lockscreen Migration (`soberano-setup-greeter.sh`)**: if you upgrade a machine running **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`**, or **`hyprlock`/`swaylock`**, Soberano **never silently replaces or deletes your current screen**. In interactive updates (or by running `soberano-setup-greeter --interactive-migrate`), it explicitly asks whether you want to: **(1) Keep your current login screen**, **(2) Replace it with Soberano Greeter (keeping the old DM installed as backup)**, or **(3) Replace AND remove the old DM/lockscreen package** (skipping packages with reverse dependencies and always keeping `greetd-tuigreet`). Before disabling your previous DM, it installs `/usr/local/bin/soberano-greeter`, verifies `--check`, wraps launch with a permanent `tuigreet` fallback, and automatically **rolls back to your previous DM** if `greetd.service` fails to enable or validate.
- **Versioned migrations** (`migrations/NNNN-*.sh`): run once per machine in order, even when there are no new commits. The marker is recorded only on success; any failure pauses the queue to retry on the next run. Executed by `soberano-migrate` (`--list`, `--dry-run`, `--retry ID`).
- **Client customizations**: before any stash/checkout, the updater saves a snapshot and patch in `~/.local/state/soberano/backups/<date>/`. All Git-ignored user overrides (`user_*.lua` — binds, variables, rules, autostart) are always included. If `stash pop` conflicts, the alert points straight to the backup.
- **Hyprland config gate**: after reload, `hyprctl configerrors` is checked. Rejected configs emit a critical notification with the previous commit, backup path, and exact rollback command.
- **Self-updating cycle**: if `soberano-update.sh` itself changes on pull, it re-executes the new script (`--resume`) and completes the run with the freshly fetched logic without waiting for the next timer.

---

## Key Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Super + Enter` | Open Kitty Terminal |
| `Super + Q` | Close Focused Window |
| `Super + Shift + Q` | Force Kill Active Process (`KillActiveProcess`) |
| `Super + D` | Unified Native Launcher (`soberano-launcher-rs` — 20 layouts, 11 materials, `>` actions) |
| `Super + Space` | Toggle Floating / Tiling Window |
| `Super + Shift + S` / `Print` | **Native Frozen Screenshot + Cairo Vector Editor** (`soberano-shot-rs`) |
| `Super + Print` | Fullscreen Screenshot (`soberano-shot-rs`) |
| `Super + Shift + Print` | Instant Region Copy to Clipboard (`soberano-shot-rs`) |
| `Super + P` | Native `11×11` Magnified Color Picker (`soberano-shot-rs --pick`, `HEX`/`RGB`/`HSL`) |
| `Super + A` | Workspace Overview (live thumbnails, drag between workspaces) |
| `Super + Tab` | Next Occupied Workspace (with open apps) |
| `Alt + Tab` | Visual MRU Window Switcher (`soberano-switcher`) |
| `Super + W` | GTK4 Wallpaper Gallery & Built-in Steam Workshop (QR Login + LWE `165 fps`) |
| `Super + Shift + W` | Animated Wallpaper Picker (Steam Wallpaper Engine + Matugen) |
| `Super + Alt + W` | Random Wallpaper with Transition + Matugen |
| `Super + Ctrl + B` | Soberano Studio (`soberano-theme-rs` — 5 tabs: Themes, 26 Bars, 20 Menus, 23 Locks, Store) |
| `Super + Alt + M` | System Sound Controls (volume, mute, off, test) |
| `Super + Alt + O` | Soberano Audio Manager (`soberano-audio` — channels, virtual mics, apps & PipeWire scenes) |
| `Super + Alt + U` | Soberano Update Center (`soberano-sysup-rs` — system, project, profiles & autonomous mode) |
| `Super + Alt + B` | Material You Color Scheme Picker |
| `Super + Alt + S` | Toggle Screen GLSL Shaders (Cyberpunk, CRT, etc.) |
| `Super + Alt + A` | Hyprland Animation Profile Picker |
| `Super + V` | Visual Clipboard History (`soberano-launcher-rs --clipboard`, thumbnails + color swatches) |
| `Super + G` / `Super + F1` | Competitive GameMode (Locked GPU Clocks + Performance CPU + Zero Overhead) |
| `Super + Shift + P` / `Super + F2` | Power Profile Menu (Quiet Eco, Balanced, Compute, Game) |
| `Super + Shift + E` | Quick Eco Mode Toggle (Lower Clocks & TDP) |
| `Super + M` | Display, Resolution & Refresh Rate Manager (Native Rust) |
| `Super + H` / `Super + K` / `Super + ?` | Visual System Keybinds HUD (Soberano) |
| `Super + S` | Toggle Special Scratchpad (Hidden Workspace) |
| `Super + Ctrl + S` | Move Window to Special Scratchpad |
| `Super + C` | Native Scientific Calculator (`soberano-launcher-rs --calc`, `DEC`/`HEX`/`BIN`) |
| `Super + E` | Open File Manager |
| `Super + B` | Open Web Browser |
| `Super + L` | Native 60 FPS Lockscreen (`soberano-lock-rs`) |
| `Super + X` | Native Session, Power & S4 Hibernation Overlay (`soberano-session-rs`) |

### Customizing Keybinds

- **`config/hypr/config/binds.lua`**: main shortcut definitions (`hl.bind(...)`) and modifier key `mainMod` (`"SUPER"`). Edit and save (or run `hyprctl reload` if auto-reload doesn't trigger):
  ```lua
  hl.bind(mainMod .. " + Q", hl.dsp.window.close())
  hl.bind(mainMod .. " + SHIFT + S", hl.dsp.exec_cmd(scriptsDir .. "/ScreenShot.sh --region"))
  ```
- **Update-proof overrides (`config/hypr/config/user_binds.lua`, `user_variables.lua`, `user_rules.lua`)**: optional Git-ignored files loaded by `hyprland.lua` after defaults. Ideal for personal bindings or apps with zero conflict risk during `soberano-update`.
- **`config/hypr/config/variables.lua`**: sets default applications launched by shortcuts (`TERMINAL`, `FILE_MANAGER`, `BROWSER`, `EDITOR`, `CALCULATOR`, `LAUNCHER`) and `NUM_WPM`.
- **`config/hypr/config/inputs.lua`**: keyboard layout (`kb_layout`), mouse profile (`accel_profile`), and touchpad gestures (`hl.gesture`).
- **`tools/soberano-keybinds-rs`**: the visual HUD (`Super + H` / `Super + K`) is a native Rust + GTK4 (`gtk4-layer-shell`) binary; when editing `binds.lua`, update the catalog in `tools/soberano-keybinds-rs/src/main.rs` (and the table above) too.

---

## Power Profiles (CPU + GPU)

The `scripts/soberano-power-profile.sh` engine resolves profiles from your real hardware rather than a hardcoded model list.

```bash
soberano-power-profile.sh --menu          # launcher --dmenu (Super + F2 / Super + Shift + P)
soberano-power-profile.sh --eco           # per-core clock floor + cool GPU
soberano-power-profile.sh --balanced      # dynamic clocks + auto GPU
soberano-power-profile.sh --compute       # per-core ceiling + unlocked GPU
soberano-power-profile.sh --toggle-eco    # Super + Shift + E
soberano-power-profile.sh --status
soberano-power-profile.sh --probe         # hardware dump (driver, EPP, GPU power limit)
soberano-power-profile.sh --dry-run       # prints every sysfs write without touching anything
```

**Per-driver governor policy** — `powersave` does not mean the same thing across every CPU driver:

| Driver | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (static floor) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

Under `acpi-cpufreq`, `powersave` locks the *static minimum frequency* — using it for "balanced" would pin the machine at its lowest clock. The engine selects `schedutil` in those cases.

**Per-core ceilings** — every core receives its own `cpuinfo_max_freq` or `cpuinfo_min_freq` read directly from the kernel (`/sys/devices/system/cpu/cpu*/cpufreq/`), never cloning `cpu0`'s value. On hybrid CPUs (Intel P+E), writing the P-core ceiling to E-cores fails with `EINVAL` and leaves E-cores stuck at the previous clamp until reboot.

Both power profiles and **GameMode** live inside the same zero-dependency native Rust binary (`scripts/soberano-power-rs`), using native `flock` against double-triggers and a root-owned helper (`/usr/local/libexec/soberano-power-helper` + wildcard-free `/etc/sudoers.d/50-soberano-power`) to apply kernel/CPU/GPU tuning from keybinds without ever hanging on a password prompt. Disabling GameMode restores the exact profile that was active underneath — eco stays eco.

---

## Diagnostics, Self-Healing & Support (`soberano-doctor`)

Built in pure Bash (zero Python, zero `jq`, zero network/telemetry), `soberano-doctor` audits **9 critical domains in ~1 second**, self-heals non-root issues automatically, and generates a secret-redacted local Markdown dossier whenever you need support on Discord or GitHub Issues.

```bash
soberano-doctor                      # read-only full audit in terminal (never edits files or prompts sudo)
soberano-doctor --fix                # self-heals Git, ABI/binaries, symlinks, systemd units, GTK/MIME, Polkit & daemons
soberano-doctor --preflight          # fast read-only gate before OS upgrades (/, HOME, /boot, db.lck, keyring, kernel)
soberano-doctor --preflight-dotfiles # lightweight gate used automatically by soberano-update before git fetch
soberano-doctor --report             # saves a 100% local, sanitized dossier to ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md
soberano-doctor --fix --report       # self-heals first, then writes the sanitized local dossier
soberano-doctor --json               # structured JSON output (zero external deps, CI/script-friendly)
soberano-doctor --quiet              # compact view showing only WARN/FAIL items and pending sudo actions
```

**What it audits & protects:**
- **Binaries & rolling ABI (`ldd`)**: probes all 25 Rust binaries on the host CPU, catches missing `.so` libraries after Arch/CachyOS rolling updates (auto-rebuilds with `tools/build.sh --if-broken` on `--fix`), verifies `libsoberano_lwe_mouse.so`, and runs `soberano-lock-rs --check` + `soberano-bar-rs --check`.
- **Live Wayland session**: checks `hyprctl configerrors`, active `#version 300 es` shader, `soberano-bar-rs` (`0 GPU FDs`), `awww-daemon` (`<defunct>` zombie detector), `soberano-soundd-rs`, `soberano-audiod` IPC & degraded fail-safe status, `soberano-polkit.service` (auto-retires conflicting `hyprpolkitagent`), `xdg-desktop-portal-hyprland`, `0 GPU FDs` on Cairo HUDs, dangling user unit symlinks, and stale live-wallpaper state (scoping `reset-failed` strictly to Soberano units).
- **System hygiene, preflight & root helpers**: enforces MiB-accurate free-space floors on `/`, `$HOME`, and separate `/boot`/`/efi`, catches stale `pacman`/Git locks, validates `/etc/pacman.d/gnupg` (`pubring.kbx`/`pubring.gpg`), runs `pacman -Dk`, flags oversized `/var/cache/pacman/pkg`, lists critical `.pacnew` files, detects running kernel vs `/usr/lib/modules` & initramfs drift, flags outdated root copies via `cmp -s` (`soberano-power-helper`, `soberano-sysup-helper`, `soberano-greeter`), surfaces `error`/`deferred_*` autonomous updater states, checks S4 hibernation readiness, and lists safely removable legacy packages. Runs automatically in `--preflight` mode before `soberano-sysup-run` and `--preflight-dotfiles` before `soberano-update`.
- **Zero-leak local dossier (`--report`)**: records live PSS/RSS memory via `/proc/<pid>/smaps_rollup`, hardware/S4 probes, autonomous status, and core service journals while automatically redacting `$HOME`, GitHub/Steam tokens, JWTs, and passwords.

---

## Project Structure

```text
soberano/
├── assets/
│   └── screenshots/        # Live desktop, overview, and native tool captures
├── bench/
│   └── run.sh              # Reproducible local benchmark (PSS/RSS/Private + IPC latency)
├── config/
│   ├── hypr/               # Modular native Lua configuration (hyprland.lua)
│   ├── wayle/              # Shell config (schema 0.7.0, read by soberano-bar-rs) + custom icons (Beastie)
│   ├── matugen/            # Material Design 3 templates
│   ├── kitty/              # GPU-accelerated terminal
│   ├── btop/               # Dynamically themed resource monitor
│   ├── systemd/user/       # Continuous auto-update timer units
│   ├── fastfetch/
│   └── fish/
├── docs/
│   ├── THEME-CRAFT-STANDARD.md
│   └── i18n/               # Localized README translations (pt-BR, es, ru, zh-CN, ja, de, fr)
├── scripts/
│   ├── soberano-update.sh        # Continuous Git sync engine
│   ├── soberano-doctor.sh        # Forensic 9-domain audit, preflight gates (--preflight), self-healing (--fix) & sanitized local dossier (--report/--json)
│   ├── soberano-migrate.sh       # Versioned migration runner (--list, --dry-run, --retry)
│   ├── soberano-overview.sh      # Native overview launcher (auto-recovers binary)
│   ├── soberano-setup-greeter.sh # Safe DM/lockscreen migration (keep/replace/remove + automatic rollback)
│   ├── soberano-cleanup-legacy.sh # Safe legacy retirement (pavucontrol, hyprlock, swaylock, quickshell, etc.)
│   ├── soberano-bar-rs           # Native Wayland shell/bar (0 GTK4, 0 GPU FDs, 13.8–22.4 MB PSS = -87% vs wayle)
│   ├── soberano-launcher-rs      # Unified launcher (20 layouts + 11 materials, clipboard, calc, --dmenu)
│   ├── soberano-shot-rs          # Native frozen screenshot + Cairo vector editor + 11×11 Color Picker
│   ├── soberano-polkitd          # Headless GIO Polkit daemon (0.4–1.09 MB PSS, 0 GTK/Qt/GPU = -95.7% RAM)
│   ├── soberano-polkit-rs        # Ephemeral themed GTK4 Polkit auth dialog
│   ├── soberano-session-rs       # Native session, power & S4 hibernation overlay
│   ├── soberano-lock-rs          # Unified 60 FPS wgpu lockscreen + greetd login greeter (--greeter)
│   ├── soberano-audiod           # Headless PipeWire daemon/CLI (2.1–2.6 MB PSS, 0 GTK libs)
│   ├── soberano-audiod-rs        # Soberano Audio Manager GTK4 GUI + CLI
│   ├── soberano-sysup-rs         # Unified update, schedule, and native build hub
│   ├── soberano-theme-rs         # Native engine + 5-tab GTK4 Studio (Themes, Bars, Menu, Lock, Store)
│   ├── libsoberano_lwe_mouse.so  # Rust LD_PRELOAD shim (125 Hz + eglSwapInterval(0))
│   └── ...                       # 25 native Rust binaries total + compatibility shims
├── tools/                  # 25 Rust crates (25 binaries + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Versioned, idempotent, per-machine stateful migrations (0001–0010)
├── sounds/
│   └── themes/             # 23 packs × 10+ events (.opus 48 kHz mono, loudnorm)
├── wallpapers/             # Curated dynamic wallpaper vault (.webp)
└── install.sh              # Gentoo-style TUI installer with hardware autoprobing
```

---

## License

The code in this repository is licensed under the **MIT License** — use, modify, and redistribute it, including commercially, while preserving the copyright notice. Full text in [`LICENSE`](LICENSE).

Images under `wallpapers/` belong to their respective third-party creators and are not covered by the MIT license.

---

<p align="center">
  <b>Soberano</b> • Wayland Desktop in Rust for Arch Linux &amp; CachyOS
</p>
