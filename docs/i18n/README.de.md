# Soberano — Wayland-Desktop in Rust

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <b>Deutsch</b> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Soberano Desktop: Hyprland, Wayle-Leiste und Matugen" width="100%">
</p>

Ein eigenständiges, schlankes **Wayland-Desktop-Ökosystem in Rust** für **Arch Linux** und **CachyOS**, aufgebaut auf **Hyprland (Natives Lua)**, **Wayle Shell (`wayle-bin` in Rust/GTK4)**, **Matugen (Material Design 3)**, **awww** sowie **24 nativen Soberano-Rust-Binaries + 1 `.so`-Shim** (24 Crates, 0 % Python, 0 `jq` zur Laufzeit). Heute liefert Soberano für fast jede Desktop-Schicht ein eigenes Tool — und ersetzt **11+ Drittanbieter-Pakete** (`fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) mit nachgewiesener Verbrauchsreduktion (`-95,7 %` Polkit-RAM, `-73 %` HUD-PSS, `0 MB` im Leerlauf bei 18 On-Demand-Tools).

---

## Visuelle Galerie & Presets

**Soberano** nutzt eine reaktive Theme-Engine mit Material-Design-3-Integration. Beim Theme-Wechsel passen sich alle Systemkomponenten (Wayle-Leiste, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, Dual-Cursor und Interaktions-Soundpack) in Millisekunden harmonisch an.

| Nordic Slate (Fokus & Code) | Cyberpunk Glow (Cyberpunk-Neon) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Sanftes Pastell) | Japanese Minimalist (Wabi-Sabi & Zen) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Organischer Nebel) | Crimson Eclipse (Taktische Finsternis) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Spektrum & Audio) | Tokyo Sakura (Japanischer Frühling) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Milchglas) | ROG Cyber-HUD (Telemetrie) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Typografie-Raster) | Retro Terminal (CRT-Mainframe) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Schwebende Inseln) | macOS Dock (Unteres Dock) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Null Ablenkung) | Blueprint Cyanotype (CAD-Zeichnung) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Garage & Multiversum) | Baphomet Sigil (Hermetischer Altar) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Horologisches Observatorium) | Radar Sonar (Abgründiges PPI-Radar) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Falt-Schiene & φ) | Synthwave Tape (Hi-Fi-Deck & PipeWire VU) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Tiefsee-Heiligtum) | Adaptives Soberano Studio (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 integrierte Bundles + offizieller GitHub Store (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) mit 25 SHA-256-verifizierten Multi-Edge-Architekturen — 48 verschiedene offizielle Arch-Schriften, 48 exklusive Vektor-Cursor-Pakete (`Hyprcursor` + `Xcursor`) und null recycelte Assets; alle Screenshots stammen aus echten Sitzungen ohne Mockups.**
> Wechsel über **`Super + Ctrl + B`** oder **`soberano-theme`** im Terminal (natives GTK4-Studio `soberano-theme-rs`, 5 Tabs: **Themes**, **Bars · 26**, **Menu · 8** (8 Launcher-Layouts & 7 Materialien), **Lock · 23** (mit **Beim Login aktivieren**) und **Store · GitHub**). Jedes Theme setzt Wallpaper, Wayle-Geometrie (26 Presets), synchronisierte Typografie, Matugen-Schema, adaptive GLSL-300-es-Shader, Animationskurven, Dual-Cursor, SVG-Emblem und 10 Opus-DSP-Sounds auf einmal — ganz ohne residentes Python.

### Interaktiver Sound pro Theme

Jedes Bundle enthält 10 eigenständig synthetisierte Klänge — kein pitch-geshiftetes Einzelsample, sondern eigene Instrumente mit charakteristischen Obertönen und Hüllkurven.

| Ereignis | Ausgelöst bei |
| :--- | :--- |
| `theme` | Theme-Wechsel |
| `open` / `close` | Fenster öffnen / schließen |
| `workspace` | Workspace-Wechsel |
| `notify` | Wayle-Benachrichtigung |
| `error` | Aufmerksamkeitsanforderung |
| `volume` / `mute` | Audiotasten |
| `shot` | Screenshot |
| `lock` | Sitzungssperre |

Der native Rust-Daemon (`scripts/soberano-soundd-rs`) arbeitet im **Event-Push**-Modus direkt auf Hyprlands `.socket2.sock` — **0 Wakeups/s im Leerlauf**, <1 ms Reaktion, **0,0 % Leerlauf-CPU** und **~0,5–1,5 MB PSS**. Umgebungsereignisse verstummen über Vollbild-Spielen/Videos; explizite Aktionen reagieren immer. Wiedergabe über `pw-play` → `paplay` → `ffplay`; Neusynthese und EBU-R128-`loudnorm`-Normalisierung in ~0,51 s via `scripts/soberano-sounds-gen-rs`. Steuerung via `Super + Alt + M` oder `soberano-sounds` (`~/.config/soberano/sound.conf`).

---

## Native Workspace-Übersicht

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Soberano Workspace-Übersicht mit Live-Vorschauen" width="100%">
</p>

`Super + A` öffnet ein GTK4-Workspace-Raster auf `wlr-layer-shell` (`tools/soberano-overview-rs`) mit **Live-Vorschauen** über `ext-image-copy-capture` alle ~700 ms — ohne `grim` und ohne Web-Runtime:

- **Drag & Drop**: Fenster per Ziehen auf eine andere Arbeitsfläche verschieben; außerhalb loslassen stellt die Ausgangsposition wieder her.
- **Tastatur & Maus**: Pfeiltasten, `Enter` (Fokus), `Esc` (Schließen), Linksklick (Wechseln), Mittelklick (Fenster schließen).
- **Live-Palette & geringer Bedarf**: Liest Matugen-Farben bei jedem Öffnen; ~38 MB privat (79 MB PSS), beendet sich nach `SOBERANO_OVERVIEW_IDLE` Sekunden (Standard 120) vollständig und startet kalt in ~330 ms.

## Native Werkzeuge

Alle folgenden Oberflächen sind native Rust-Binaries (GTK4 + `gtk4-layer-shell` oder `wgpu` + `glyphon`), frei von Electron, Qt WebEngine und Python. Geöffnete Panels (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) folgen Theme- und Hell/Dunkel-Wechseln live per inotify (`gio::FileMonitor`).

| Soberano Studio — Biolum Reef (23 nativ · 26 Bars) | Soberano Studio — Origami Paper (0px-Geometrie) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| Tab `Bars · 26` mit Live-Cairo-Vorschau | Tab `Store · GitHub` (25 SHA-256-Themes) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| PipeWire-Audiomanager (`soberano-audiod-rs`) | Nativer `ext-session-lock-v1`-Lockscreen (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Update-Center & Autonomer Modus (`soberano-sysup-rs`) | Adaptives Dashboard (`soberano-dashboard-rs` · 3×2) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Wallpaper-Tresor (201 Bilder + Live-Engine) | Integrierter Steam Workshop (`AppID 431960` + QR-Code) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| Tastenkürzel-HUD (`soberano-keybinds-rs`) | Übersicht (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| Launcher Start-Tray (`soberano-launcher-rs` · 8 Layouts) | Launcher Split-Inspector (`soberano-launcher-rs` · 7 Materialien) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Launcher GNOME-Raster (`soberano-launcher-rs`) | Nativer `greetd`-Login (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Schnelle Demo-Übersicht

| Funktion | Öffnen | Was sich zeigen lässt |
| :--- | :--- | :--- |
| **48 Themes + 26 Bars + 8 Menüs + Lock + Store** | `Super + Ctrl + B` | 5 Studio-Tabs; **`Menu · 8`** ändert Launcher-Layout & Material live, **`Lock · 23`** wählt ein eigenes Lock-Theme oder aktiviert `soberano-greeter` beim Login |
| **Nativer Launcher (8 Layouts + 7 Materialien)** | `Super + D` / `V` / `C` | Fuzzy-Suche + Frecency, `>`-Aktionen, **visuelle Zwischenablage**, **wissenschaftlicher Rechner** (`DEC`/`HEX`/`BIN`) & `--dmenu` — ersetzt `fuzzel` + `gnome-calculator` |
| **Screenshot, Cairo-Editor & 11×11-Lupe** | `Print` / `Super + Shift + S` / `P` | Eingefrorener `zwlr-screencopy`-Capture, Cairo-Vektoreditor, Pin-Overlay & `11×11`-Farbwähler — ersetzt `grim`/`slurp`/`swappy`/`hyprpicker` |
| **Sitzungs-Overlay, Polkit & Alt+Tab** | `Super + X` / `Alt + Tab` | S4-/Energie-Overlay (`soberano-session-rs`), visuelles Alt+Tab (`soberano-switcher`) & `1,09 MB PSS` Headless-Polkit (`-95,7 %` RAM vs. `hyprpolkitagent`) |
| **PipeWire-Audiomanager** | `Super + Alt + O` | Virtuelle Kanäle (`Spiele`, `Musik`, `Sprache`), App-Routing, virtuelle Mikrofone mit Mix und TOML-Szenen — ersetzt `pavucontrol` |
| **Update-Center & Autonom** | `Super + Alt + U` oder Leisten-Button | Profile (`fast`/`aur`/`source`), **Nur Soberano** ohne Passwort oder **Autonomer Modus** (1× Passwort, `visudo` ohne Wildcards, pausiert bei Spielen/Akku) |
| **Nativer Lockscreen** | `Super + L` | `ext-session-lock-v1` (`wgpu` + `glyphon`), **23 lebendige 60-FPS-GPU-Architekturen + eigenes DSP-`.opus`-Audio** (12 WGSL-Ebenen, 3D-Parallaxe + `wl_pointer`-Licht, automatische Wallpaper-Engine-Integration), 32-Tap-Blur & fail-closed PAM — ersetzt `hyprlock` |
| **Wallpapers & Steam Workshop** | `Super + W` | Lokaler Tresor + **Steam Workshop** mit QR-Login, `SFW`/`18+`/Auflösungsfiltern und stabilen `165 fps` auf `165 Hz` |
| **Live-Übersicht** | `Super + A` | Echtzeit-Vorschauen via `ext-image-copy-capture` und Drag & Drop |
| **GameMode & S4-Ruhezustand** | `Super + G` / Dashboard | `immediate`-Tearing, PipeWire `256` Frames, automatische Wallpaper-Engine-Wiederherstellung & `3×2`-Stromraster mit `Ruhezustand` / `Hybrid-Standby` |
| **Shortcuts & Telemetrie** | `Super + K` / CPU-RAM-Klick | Sofortsuche und direktes `/proc`- & `statvfs`-Auslesen mit 0 % RAM im geschlossenen Zustand |

---

## Architektur-Highlights

- **Hardware-erkennender TUI-Installer (`dialog`)**: erkennt GPU (NVIDIA/AMD/Intel/VM), reale CPU-Mikroarchitektur (`znver5`, `alderlake`, `skylake` usw.) sowie Laptop-Gesten und konfiguriert `CFLAGS="-march=native -O3 -pipe -fno-plt"` plus Anti-OOM-`MAKEFLAGS`.
- **Update-Center & Autonomer Modus (`soberano-sysup-rs`)**: vereint `~/.config/soberano/system.conf` (`fast`/`aur`/`source`), passwortloses Soberano-Sync, Zeitplan (`Manual`/`Auto 2h`/`Daily HH:MM`) und optionalen **Headless-Autonom-Modus**.
- **Wayle Shell + 48 komplette Themes**: 23 integriert + 25 im GitHub Store (SHA-256), 26 Bar-Presets, 48 Arch-Schriften, 48 Dual-Cursor und 480 `.opus`-DSP-Sounds.
- **Natives PipeWire-Audio & Lockscreen**: `soberano-audiod` (`2,6 MB PSS`, 0 GTK-Libs) + GUI ersetzen `pavucontrol`; `soberano-lock-rs` ersetzt `hyprlock`; `soberano-cleanup-legacy.sh` entfernt Alt-Pakete erst nach erfolgreicher Prüfung.
- **Matugen-Palette & GLSL-Shader**: Material Design 3 in Echtzeit (`Super + Alt + B`), Light-Sync (`matugen_light`) und 19 `#version 300 es`-Shader (`Super + Alt + S`).

---

## Warum Rust statt Electron oder JavaScript

JS/GJS/Electron-Shells halten permanent eine VM im Speicher. Bei Soberano laufen sowohl die Upstream-Leiste [`wayle-rs/wayle`](https://github.com/wayle-rs/wayle) als auch alle **24 eigenen Rust-Crates** (**24 Binaries** + `soberano-theme-style` + `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` — Index in [`tools/README.md`](../../tools/README.md)) als nativer Maschinencode direkt auf Wayland, Hyprland, PipeWire, D-Bus, `/sys` und `/proc` — mit null `jq` zur Laufzeit. Lokale Benchmarks lassen sich mit `./bench/run.sh` reproduzieren.

### Nachgewiesene Verbrauchsreduktion (Gemessen `2026-12-22 03:08`, `./bench/run.sh`, IPC `0,01 ms`)

Gesamte residente Basis-Sitzung (6 Prozesse): **`296,3 MB PSS`** (`244,4 MB` Privat, `399,5 MB` RSS) — alle 3 Soberano-Rust-Daemons (`soundd` `0,4 MB`, `audiod` `2,6 MB`, `polkitd` `1,09 MB`) zusammen nur **`4,1 MB PSS`**; **18 On-Demand-Tools bei `0,0 MB` im Leerlauf**.

| Desktop-Funktion | Vorher (Drittanbieter-Stack) | Heute (Soberano Rust-Ökosystem) | Gemessener Gewinn |
| :--- | :--- | :--- | ---: |
| **Residenter Polkit-Agent** | `hyprpolkitagent` (Qt6/QML · **25,1 MB** TotalPss) | `soberano-polkitd` (GIO headless · **1,09 MB PSS**, 0 Qt/GTK) | **`-95,7 %` RAM (`23×`)** |
| **Theme-HUDs (3×)** | GTK4 Vulkan/GL mit dauerhaftem GPU-Kontext | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D) | **`-73 %` PSS · `0` GPU** |
| **Launcher + Rechner + Clip** | `fuzzel` + `gnome-calculator` (**11,67 MiB** + libadwaita) | `soberano-launcher-rs` (**836 KB** · 8 Layouts + 7 Materialien) | **`-93 %` Platte · `0 MB` Idle** |
| **Screenshot + Editor + Lupe** | `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 KB** · 11×11-Lupe + Cairo) | **`4→1` Bin · `0 MB` Idle** |
| **PipeWire-Audio** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,6 MB PSS**, 0 GTK) + On-Demand-GUI | **`0` GTK · `0 MB` GUI** |
| **Übersicht & Alt+Tab** | `quickshell` (**6,20 MiB** + residentes Qt6/QML) | `soberano-overview-rs` + `soberano-switcher` (**848 KB**) | **`0` Qt6 · `0 MB` Idle** |
| **Login & Sperrbildschirm** | `sddm` (**5,35 MiB** + Qt6/Xorg) + `hyprlock` (**0,86 MiB**) | `soberano-lock-rs` + `soberano-greeter` (1 Motor 60 FPS) | **`0` Xorg · `0 MB` nach Login** |

---

## Komponenten-Stack

| Komponente | Binary | Hauptaufgabe |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Wayland-Fenstermanager komplett in nativem Lua (`144Hz`, VRR, Direct Scanout) |
| **Desktop-Shell** | `wayle` (`wayle-bin`) | Leiste, Benachrichtigungen, OSD, CAVA, Audio, Netzwerk, Wetter & Matugen |
| **Übersicht** | `soberano-overview-rs` | Workspace-Raster mit Live-Vorschauen (GTK4 + layer-shell) |
| **Farb-Engine** | `matugen` (`matugen-bin`) | Material-Design-3-Abstimmung für Wayle, Hyprland, Kitty, Fuzzel, Btop & GTK3/4 |
| **Launcher / Rechner / Clip** | `soberano-launcher-rs` | 8 Layouts + 7 Materialien, visuelle Zwischenablage, Rechner & `--dmenu` (ersetzt `fuzzel` + `gnome-calculator`) |
| **Screenshot / Polkit / Sitzung** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Cairo-Editor + 11×11-Lupe, `1,09 MB PSS` Polkit (`-95,7 %`), S4-Overlay |
| **Login & Sperrbildschirm** | `soberano-lock-rs` / `soberano-greeter` | Einheitliche 60-FPS-WGSL-Engine für `ext-session-lock-v1` & `greetd` (ersetzt `hyprlock` + `sddm`) |
| **Wallpaper-Engine** | `awww` (`awww-daemon`) | Flüssige 144-FPS-Übergänge (~2,7 MB RAM) |
| **Terminal & Monitor** | `kitty` + `btop` | Live-Synchronisation via Matugen-Templates |
| **Auto-Updater** | `soberano-update` | Kontinuierlicher Git-Sync + systemd-Timer + `soberano-doctor` |

---

## Projektablauf (Eigenständiges Rust-Ökosystem)

Nur **6 Basisprozesse** bleiben dauerhaft aktiv (`Hyprland`, `wayle`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` und `soberano-polkitd` — gesamt **`296,3 MB PSS`**). Alle **18 interaktiven Tools** starten bei Bedarf und geben 100 % des RAM frei (`0,0 MB` im Leerlauf):

```mermaid
flowchart LR
  subgraph S["01 - Boot & Resident Session (6 procs · 296.3 MB PSS)"]
    Boot["greetd + soberano-greeter (tuigreet fallback)"] --> Hypr["Hyprland (Native Lua · 118.2 MB PSS)"]
    Hypr --> Wayle["wayle (Bar, OSD, Notifications · 173.8 MB PSS)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock · 0.4 MB PSS)"]
    Hypr --> Audiod["soberano-audiod (PipeWire · 2.6 MB PSS)"]
    Hypr --> Polkit["soberano-polkitd (GIO D-Bus · 1.09 MB PSS)"]
  end

  subgraph T["02 - Themes, 8-Layout Menu, Live Wallpaper & Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["Wayle SCSS, Launcher, Kitty, Btop, GTK, Cursors"]
    Theme["soberano-theme-rs (5 Tabs: 23 Themes, 26 Bars, 8 Menus, 23 Locks, 25 Store)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (Cairo -73% PSS)"]
    WP["wallpaper-picker-rs (awww + Steam Workshop QR + LWE 165 fps)"] --> Overlay["v3-hardlink Overlay + PKGV + 125 Hz Shim + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - 18 On-Demand Rust Tools (0.0 MB Idle)"]
    Ondemand["launcher-rs, shot-rs, session-rs, polkit-rs, lock-rs, audiod-rs, sysup-rs, overview/switcher, keybinds, hardware, dashboard, display"] --> Release["Live inotify theme hot-reload & 0 MB on close"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 literal actions)"]
  end

  subgraph M["04 - Safe Upgrade, DM Migration, Autonomous Mode & QA"]
    BootInstall["curl install | bash -> install.sh"] --> SysUpd["soberano-sysup-rs + soberano-setup-greeter.sh (keep / replace / remove + rollback)"]
    SysUpd --> Builds["binary/partial/source profiles + Game/Battery Guard + Arch/CachyOS VM QA"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + D / P / X / A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

### Versions-Highlights (`v2.3.2` → `v2.1.4`)
- **`v2.3.2`**: `soberano-lock-rs` mit **23 lebendigen 60-FPS-GPU-Architekturen** (12 WGSL-Ebenen, 3D-Parallaxe + `wl_pointer`-Spotlight, 32-Tap-Vogel-Blur, automatische **Wallpaper-Engine**-Integration), **23 exklusiven DSP-`.opus`-Sets** (`lock`/`key`/`error`/`open` via `pw-play -P`) und eigenem Studio-Tab **`Lock · 23`** (23 1:1-Cairo-Vorschauen + `Sound: ON/OFF`).
- **`v2.3.1`**: Optionaler **Headless-Autonom-Modus** (`soberano-sysup-helper` + wildcard-freie `visudo`-Regel + Spiel/Akku-Schutz), echtes Live-Hot-Reload über inotify in allen GTK4-Panels sowie E2E-QA in sauberen KVM-VMs für **Arch Linux (`24/24 PASS`)** und **CachyOS (`26/26 PASS`)**.
- **`v2.3.0`**: Natives `soberano-lock-rs`, `soberano-audiod` (`2,6 MB PSS`) + `soberano-audiod-rs`, `soberano-sysup-rs`, `soberano-cleanup-legacy.sh` und `eglSwapInterval(0)` für echte `165 swaps/s` auf `165 Hz`.
- **`v2.2.3` – `v2.1.4`**: Integrierter **Steam Workshop** mit QR-Login und `SFW`/`18+`-Filtern, adaptiver S4-Ruhezustand (Limine/GRUB/systemd-boot/Btrfs/ZRAM/NVIDIA), minimaler Input-Lag (`immediate = true`, PipeWire `256` Frames), `--live-restore` nach GameMode, 20 Wave-2-Themes (7 helle + 6 Valve + 7 Analog/CRT), SHA-256-Store-Updates und null `jq` zur Laufzeit.

---

## Installation

### 1. Schnellinstallation (1 Befehl — Arch Linux & CachyOS)
Läuft direkt im TTY unter `bash`, `zsh`, `fish` (Standard in CachyOS) und `sh`. Der Bootstrap prüft GitHub-Tag und gepinnten Commit-Hash, bevor `install.sh` startet:

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

Nur Hardware-Diagnose ohne Änderungen (`--dry-run`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> Der Installer berücksichtigt vorhandene Paket-Provider via `pacman -T` (`jack2` unter CachyOS, `rustup`, `NVIDIA-MODULE`) und vermeidet Konflikte bei `--noconfirm`.

### 2. Manuelle Installation über Git

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # sichere Simulation (dry-run)
./install.sh          # vollständige Installation
```

### 3. Automatisiertes QA in sauberer VM (Arch + CachyOS)

```bash
./tools/qa-vm.sh --static-only        # lokale statische Prüfungen (ohne VM)
./tools/qa-vm.sh --distro arch        # Wegwerf-VM Arch Linux
./tools/qa-vm.sh --distro cachyos     # Wegwerf-VM CachyOS
./tools/qa-vm.sh --distro both        # komplette Suite auf beiden Distros
```

---

## Update-Center & Autonomer Modus

**Soberano Update** (`Super + Alt + U`, Linksklick auf den Update-Button oder im Fuzzel) bündelt System- und Projektupdates in einem GTK4-Panel (`soberano-sysup-rs`):

- **Einheitliche Profile (`~/.config/soberano/system.conf`)**: `fast` (portable Binaries), `aur` (teilweise nativ) oder `source` (`pkgctl`/`makepkg -march=native`).
- **Nur Soberano (ohne `sudo`)** oder **Alles aktualisieren**, Zeitplan **Manuell / Auto (2h) / Täglich HH:MM**.
- **Headless-Autonom-Modus (Opt-in, 1× Passwort)**: installiert `/usr/local/libexec/soberano-sysup-helper`, wildcard-freies `/etc/sudoers.d/50-soberano-sysup` (`visudo -cf`) und `soberano-sysup-auto.timer`, verschiebt bei Spielen/Vollbild/Akku, startet nie eigenständig neu und lässt sich per 1 Klick widerrufen.
- **Sichere Login-/Lockscreen-Migration (`soberano-setup-greeter.sh`)**: Beim Upgrade von **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`** oder **`hyprlock`/`swaylock`** ersetzt oder löscht Soberano nie stillschweigend den vorhandenen Bildschirm, sondern fragt explizit nach **(1) Aktuellen behalten**, **(2) Durch Soberano Greeter ersetzen (alten als Reserve behalten)** oder **(3) Ersetzen UND altes Paket entfernen** — inklusive `--check`-Validierung, dauerhaftem `tuigreet`-Fallback und automatischem Rollback bei Fehlern.
- **CLI**:
  ```bash
  soberano-update              # aktualisiert nur Soberano (ohne sudo)
  soberano-sysup --cli         # interaktives TTY-Menü
  soberano-sysup --auto-status # Status des autonomen Modus prüfen
  ```

---

## Wichtige Tastenkürzel

| Tastenkürzel | Aktion |
| :--- | :--- |
| `Super + Enter` | Kitty-Terminal öffnen |
| `Super + Q` / `Super + Shift + Q` | Fenster schließen / Prozess erzwingen beenden |
| `Super + D` | Nativer Launcher (`soberano-launcher-rs` — 8 Layouts, 7 Materialien) |
| `Super + Space` | Floating / Tiling umschalten |
| `Super + Shift + S` / `Print` / `Super + P` | Eingefrorener Screenshot + Cairo-Editor / `11×11`-Farbwähler (`soberano-shot-rs`) |
| `Alt + Tab` / `Super + X` | Visuelles `soberano-switcher` / Sitzungs- & S4-Overlay (`soberano-session-rs`) |
| `Super + A` | Workspace-Übersicht (Live-Vorschauen) |
| `Super + W` / `Super + Shift + W` / `Super + Alt + W` | Wallpapers & Steam Workshop / Live-Wallpapers / Zufalls-Wallpaper |
| `Super + Ctrl + B` | Soberano Studio (23 Themes, 26 Bars, Lock & Store) |
| `Super + Alt + M` / `O` / `U` | Sounds / PipeWire-Audio / Update-Center |
| `Super + Alt + B` / `S` / `A` | Matugen-Schema / GLSL-Shader / Animationen |
| `Super + V` | Zwischenablage-Verlauf (`cliphist` + `fuzzel`) |
| `Super + G` / `Super + F1` | Kompetitiver GameMode |
| `Super + Shift + P` / `F2` / `Shift + E` | Energieprofile / Schneller Eco-Modus |
| `Super + M` / `Super + K` | Monitor- & Hz-Manager / Tastenkürzel-HUD |
| `Super + S` / `Super + Ctrl + S` | Scratchpad anzeigen / Fenster verschieben |
| `Super + C` / `E` / `B` / `L` | Rechner / Dateimanager / Browser / Sitzung sperren |

Eigene Anpassungen liegen update-sicher in den Git-ignorierten Dateien `config/hypr/config/user_binds.lua`, `user_variables.lua` und `user_rules.lua`.

---

## Energieprofile (CPU + GPU)

`scripts/soberano-power-profile.sh` (basiert auf dem abhängigkeitsfreien Rust-Binary `scripts/soberano-power-rs`, `flock` und `/usr/local/libexec/soberano-power-helper`) wählt treiberspezifische Governor-Regeln und kernindividuelle Grenzen (`cpuinfo_min_freq`/`cpuinfo_max_freq`, sicher auf Intel-P+E-Hybrid-CPUs):

```bash
soberano-power-profile.sh --menu | --eco | --balanced | --compute | --toggle-eco | --status | --probe | --dry-run
```

| Treiber | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (Untergrenze) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## Forensische Diagnose, Selbstheilung & Support (`soberano-doctor`)

In reinem Bash geschrieben (kein Python, kein `jq`, null Telemetrie), prüft `soberano-doctor` **9 kritische Domänen in ~1 Sekunde**, heilt Nicht-Root-Fehler automatisch und erstellt ein 100% lokales, bereinigtes Markdown-Dossier für Discord oder GitHub Issues.

```bash
soberano-doctor                 # vollständiger Nur-Lese-Audit im Terminal (ändert nichts, kein sudo)
soberano-doctor --fix           # heilt Git, ABI/Binaries, Symlinks, systemd, GTK/MIME, Polkit & Daemons
soberano-doctor --report        # speichert bereinigtes Dossier unter ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md
soberano-doctor --fix --report  # zuerst Selbstheilung, danach bereinigtes Dossier
soberano-doctor --json          # strukturiertes JSON (ohne externe Abhängigkeiten, für Skripte/CI)
soberano-doctor --quiet         # kompakte Ansicht nur mit WARN/FAIL und offenen sudo-Aktionen
```

- **Binaries & Rolling-ABI (`ldd`)**: testet alle 24 Rust-Binaries auf der lokalen CPU, erkennt fehlende `.so`-Bibliotheken nach Rolling-Updates, validiert `libsoberano_lwe_mouse.so` und `soberano-lock-rs --check`.
- **Aktive Wayland-Sitzung**: prüft `hyprctl configerrors`, `#version 300 es`-Shader, `wayle`, `awww-daemon` (`<defunct>`-Zombie-Erkennung), `soberano-soundd-rs`, `soberano-audiod`-IPC, `soberano-polkit.service`, Screen-Portal und `0 GPU FDs` bei Cairo-HUDs.
- **Hygiene & Root-Helper**: meldet knappen Speicherplatz, verwaiste `pacman`/Git-Locks, veraltete Root-Kopien via `cmp -s`, Autonom-Fehler, S4-Status und alle 12 sicher entfernbaren Alt-Pakete.

---

## Projektstruktur

```text
soberano/
├── assets/screenshots/     # Echte Desktop-, Übersichts- und Tool-Screenshots
├── bench/run.sh            # Reproduzierbarer lokaler Benchmark (PSS/RSS/Privat + IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Übersetzte READMEs (8 Sprachen)
├── scripts/                # 24 native Rust-Binaries, 125-Hz-LWE-Shim, soberano-setup-greeter.sh & Wrapper
├── tools/                  # 24 Rust-Crates (24 Binaries + lib + cdylib, 0 % Python) + tools/README.md
├── migrations/             # Versionierte, idempotente Migrationen (0001–0006)
├── sounds/themes/          # 23 Packs × 10+ Ereignisse (.opus 48 kHz mono, loudnorm)
├── wallpapers/             # Kuratierte Wallpaper-Bibliothek (.webp)
└── install.sh              # Interaktiver TUI-Installer mit Hardware-Erkennung
```

---

## Lizenz

Der Quellcode steht unter der **MIT-Lizenz** — vollständiger Text in [`LICENSE`](../../LICENSE). Die Bilder in `wallpapers/` stammen von Dritten und fallen nicht unter die MIT-Lizenz.

---

<p align="center">
  <b>Soberano</b> • Wayland-Desktop in Rust für Arch Linux &amp; CachyOS
</p>
