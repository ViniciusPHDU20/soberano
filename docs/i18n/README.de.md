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
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Soberano Desktop: Hyprland, soberano-bar-rs-Leiste und Matugen" width="100%">
</p>

Ein eigenständiges, schlankes **Wayland-Desktop-Ökosystem in Rust** für **Arch Linux** und **CachyOS**, aufgebaut auf **Hyprland (Natives Lua)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 GPU-FDs)**, **Matugen (Material Design 3)**, **awww** sowie **28 nativen Soberano-Rust-Binaries (27 Kern + optionales Soberano Steam) + 1 `.so`-Shim** (0 % Python, 0 `jq` zur Laufzeit). Heute liefert Soberano für jede Desktop-Schicht ein eigenes Tool — und ersetzt **13+ Drittanbieter-Pakete** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) mit nachgewiesener Verbrauchsreduktion (`-87 %` bis `-92 %` Shell-PSS bei `0 GPU-FDs`, `-49,4 %` Sitzungs-RAM, `-95,7 %` Polkit-RAM, `-73 %` HUD-PSS, `0 MB` im Leerlauf bei 21 On-Demand-Tools).

---

## Visuelle Galerie & Presets

**Soberano** nutzt eine reaktive Theme-Engine mit Material-Design-3-Integration. Beim Theme-Wechsel passen sich alle Systemkomponenten (soberano-bar-rs-Leiste, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, Dual-Cursor und Interaktions-Soundpack) in Millisekunden harmonisch an.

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
> Wechsel über **`Super + Ctrl + B`** oder **`soberano-theme`** im Terminal (vollbildfähiges natives GTK4-Studio `soberano-theme-rs`, **7 Tabs**: **Themes**, **Bars · 26**, **Menu · 20** (20 Launcher-Layouts & 11 Materialien), **Lock · 23** (23 wirklich eigenständige GPU-Silhouetten + **Beim Login aktivieren**), **+ Tools · 12** (**120 Struktur-Layouts & 9 Materialien** für alle 12 Werkzeuge), **Steam · 8** (1-Klick-Opt-in) und **Store · GitHub**). Jedes Theme setzt Wallpaper, Leisten-Geometrie (26 Presets), synchronisierte Typografie, Matugen-Schema, adaptive GLSL-300-es-Shader, Animationskurven, Dual-Cursor, SVG-Emblem und 10 Opus-DSP-Sounds auf einmal — ganz ohne residentes Python.

### Interaktiver Sound pro Theme

Jedes Bundle enthält 10 eigenständig synthetisierte Klänge — kein pitch-geshiftetes Einzelsample, sondern eigene Instrumente mit charakteristischen Obertönen und Hüllkurven.

| Ereignis | Ausgelöst bei |
| :--- | :--- |
| `theme` | Theme-Wechsel |
| `open` / `close` | Fenster öffnen / schließen |
| `workspace` | Workspace-Wechsel |
| `notify` | soberano-bar-rs-Benachrichtigung |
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

| Soberano Welcome (`soberano-welcome-rs` · Beastie-Tour) | Soberano Welcome — Ordner-Architekturkarte |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · GIO-Icons) | Studio `+ Tools · 12` Vollbild (120 Layouts + 9 Materialien) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Lock · 23` Vollbild (23 eigenständige GPU-Silhouetten) | Soberano Welcome — Heller Modus & Transparenz |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-claro.webp" width="100%"> |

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

| Launcher Start-Tray (`soberano-launcher-rs` · 20 Layouts) | Launcher Split-Inspector (`soberano-launcher-rs` · 11 Materialien) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Launcher GNOME-Raster (`soberano-launcher-rs`) | Nativer `greetd`-Login (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Schnelle Demo-Übersicht

| Funktion | Öffnen | Was sich zeigen lässt |
| :--- | :--- | :--- |
| **48 Themes + 26 Bars + 20 Menüs + Lock + Store** | `Super + Ctrl + B` | 5 Studio-Tabs; **`Menu · 20`** ändert Launcher-Layout & Material live, **`Lock · 23`** wählt ein eigenes Lock-Theme oder aktiviert `soberano-greeter` beim Login |
| **Nativer Launcher (20 Layouts + 11 Materialien)** | `Super + D` / `V` / `C` | Fuzzy-Suche + Frecency, `>`-Aktionen, **visuelle Zwischenablage**, **wissenschaftlicher Rechner** (`DEC`/`HEX`/`BIN`) & `--dmenu` — ersetzt `fuzzel` + `gnome-calculator` |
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
- **Soberano Native Shell (`soberano-bar-rs`) + 48 komplette Themes**: reine Rust-Wayland-Shell (`13,8–22,4 MB PSS`, `0 GTK4 / 0 GPU-FDs`, `-87%` bis `-92%` RAM ggü. `wayle-bin`, Theme-Wechsel in `~328 ms`), 23 integriert + 25 im GitHub Store (SHA-256), 26 Bar-Presets, 48 Arch-Schriften, 48 Dual-Cursor und 480 `.opus`-DSP-Sounds.
- **Natives PipeWire-Audio (`soberano-audiod`) & Lockscreen (`soberano-lock-rs`)**: `soberano-audiod` (`2,1–2,6 MB PSS`, 0 GTK-Libs, 10 GUI-Layouts + 9 Materialien, respektiert Opt-out bei Updates, sauberer `core.sync()`-Shutdown, USB-Suffix-Toleranz `.99`/`.2` & `audio.rate`) ersetzt `pavucontrol`; `soberano-lock-rs` (23 unverwechselbare GPU-Silhouetten + 25 Store-Mappings) ersetzt `hyprlock`.
- **Soberano Files (`soberano-files-rs`) & Welcome-Tour (`soberano-welcome-rs`)**: Nativer GTK4-Dateimanager (`Super + E` & `inode/directory`, Tabs, Dual-Pane `F3`, Quick Look, farbige GIO-Icons, 10 Layouts + 9 Materialien) ersetzt `nemo`; 9-seitige Beastie-Begrüßungstour erklärt die Ordnerarchitektur, Werkzeuge, Transparenz (Solo-Dev, Drittanbieter-Hinweis, künftige Firmenlizenz nur für CNPJ) mit persistentem Autostart-Schalter.
- **Matugen-Palette & GLSL-Shader**: Material Design 3 in Echtzeit (`Super + Alt + B`), Light-Sync (`matugen_light`) und 19 `#version 300 es`-Shader (`Super + Alt + S`).

---

## Warum Rust statt Electron oder JavaScript

JS/GJS/Electron- oder schwere GTK4-GPU-Leisten halten permanente Runtimes im Speicher. Bei Soberano laufen die gesamte Leiste/Shell (`soberano-bar-rs`) und alle **25 eigenen Rust-Crates** (**25 Binaries** + `soberano-theme-style` + `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` — Index in [`tools/README.md`](../../tools/README.md)) als nativer Maschinencode direkt auf Wayland, Hyprland, PipeWire, D-Bus, `/sys` und `/proc` — und senken den gesamten RAM der 6-Prozess-Basis-Sitzung von **`296,3 MB` auf `149,8 MB PSS` (`-49,4%`)** (`25,4 MB PSS` für alle 4 Soberano-Daemons mit `0 GPU-FDs`), während **18 On-Demand-Tools bei `0,0 MB` im Leerlauf** bleiben.

Die Upstream-Leiste `wayle-bin` (Rust/GTK4, `173,8 MB PSS`, `23 GPU-FDs`) wurde durch unsere eigene Wayland-Shell in reinem Rust (`tools/soberano-bar-rs`) auf Basis von `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus ersetzt:
- **Null GTK4, null GPU-FDs**: eliminiert den dauerhaften Vulkan/EGL/GL-Kontext (`23 → 0 GPU-FDs`) und senkt den Leisten-RAM um **`-87,1%` aktiv / `-92,1%` im Leerlauf** (`173,8 MB → 13,8–22,4 MB PSS`), mit automatischem `SlotPool`-Shrink und `malloc_trim(0)`.
- **Volle 48-Theme- & 26-Preset-Parität**: liest `~/.config/wayle/config.toml` und `_external_theme.scss`, rendert alle 23 nativen visuellen DNAs + horizontale/vertikale Leisten, lädt per `inotify` in `<5 ms` live neu und beschleunigt Theme-Wechsel von `>3,5 s` auf **`~328 ms`**.
- **Komplette Shell-Dienste**: eingebauter `org.freedesktop.Notifications`-Server (Toasts + Verlauf + DND), `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu`-Tray mit Tiefe 2 (Untermenüs, Ayatana-Linksklick-Menüs, Hyprland-Workspace-Fokus), MPRIS2, OSD, Tooltips und ein **4-Byte-`wp_viewporter`-Backdrop**, der jedes offene Popup per Außenklick sofort schließt.

### Nachgewiesene Verbrauchsreduktion (Gemessen `2026-12-22`)

Live gemessen via `/proc/<pid>/smaps_rollup` auf `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, mediane Hyprland-IPC **`0,01 ms`** (`0,01–0,06 ms`):
- **Gesamte residente 6-Prozess-Sitzung:** **`149,8 MB PSS`** (`134,4 MB` Privat, `210,7 MB` RSS — **`-49,4%`** ggü. `296,3 MB` in v2.4.5) — `Hyprland` `124,2 MB`, `soberano-bar-rs` `22,4 MB` aktiv (`13,8 MB` im Leerlauf, `0 GPU-FDs`), `awww-daemon` `0,3 MB`, `soberano-soundd-rs` `0,5 MB`, `soberano-audiod` `2,1 MB` und `soberano-polkitd` `0,4 MB` (`1,09 MB` Peak). Alle **18 On-Demand-Tools bleiben bei `0,0 MB` im Leerlauf**.

| Desktop-Funktion | Vorher (Drittanbieter-Stack) | Heute (Soberano Rust-Ökosystem) | Gemessener Gewinn |
| :--- | :--- | :--- | ---: |
| **Desktop-Shell / Leiste** | `wayle` (`wayle-bin` GTK4 · **173,8 MB PSS**, **23 GPU-FDs**) | `soberano-bar-rs` (reines Rust `wl_shm` + Cairo · **13,8–22,4 MB PSS**, **0 GPU-FDs**) | **`-87,1%` bis `-92,1%` PSS · `0` GPU** |
| **Residenter Polkit-Agent** | `hyprpolkitagent` (Qt6/QML · **25,1 MB** TotalPss) | `soberano-polkitd` (GIO headless · **0,4–1,09 MB PSS**, 0 Qt/GTK) | **`-95,7 %` RAM (`23×`)** |
| **Theme-HUDs (3×)** | GTK4 Vulkan/GL mit dauerhaftem GPU-Kontext | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D) | **`-73 %` PSS · `0` GPU** |
| **Launcher + Rechner + Clip** | `fuzzel` + `gnome-calculator` (**11,67 MiB** + libadwaita) | `soberano-launcher-rs` (**884 KB** · 20 Layouts + 11 Materialien) | **`-93 %` Platte · `0 MB` Idle** |
| **Screenshot + Editor + Lupe** | `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 KB** · 11×11-Lupe + Cairo) | **`4→1` Bin · `0 MB` Idle** |
| **PipeWire-Audio** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,1–2,6 MB PSS**, 0 GTK) + On-Demand-GUI | **`0` GTK · `0 MB` GUI** |
| **Übersicht & Alt+Tab** | `quickshell` (**6,20 MiB** + residentes Qt6/QML) | `soberano-overview-rs` + `soberano-switcher` (**848 KB**) | **`0` Qt6 · `0 MB` Idle** |
| **Login & Sperrbildschirm** | `sddm` (**5,35 MiB** + Qt6/Xorg) + `hyprlock` (**0,86 MiB**) | `soberano-lock-rs` + `soberano-greeter` (1 Motor 60 FPS) | **`0` Xorg · `0 MB` nach Login** |

---

## Komponenten-Stack

| Komponente | Binary | Hauptaufgabe |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Wayland-Fenstermanager komplett in nativem Lua (`144Hz`, VRR, Direct Scanout) |
| **Desktop-Shell** | `soberano-bar-rs` | Reine Rust-Wayland-Leiste (`0 GTK4 / 0 GPU-FDs`, `13,8–22,4 MB PSS`), Benachrichtigungen, SNI+DBusMenu-Tray, Popups, OSD & Matugen (ersetzt `wayle-bin`) |
| **Übersicht** | `soberano-overview-rs` | Workspace-Raster mit Live-Vorschauen (GTK4 + layer-shell) |
| **Farb-Engine** | `matugen` (`matugen-bin`) | Material-Design-3-Abstimmung für soberano-bar-rs, Hyprland, Kitty, Fuzzel, Btop & GTK3/4 |
| **Launcher / Rechner / Clip** | `soberano-launcher-rs` | 20 Layouts + 11 Materialien, visuelle Zwischenablage, Rechner & `--dmenu` (ersetzt `fuzzel` + `gnome-calculator`) |
| **Screenshot / Polkit / Sitzung** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Cairo-Editor + 11×11-Lupe, `1,09 MB PSS` Polkit (`-95,7 %`), S4-Overlay |
| **Login & Sperrbildschirm** | `soberano-lock-rs` / `soberano-greeter` | Einheitliche 60-FPS-WGSL-Engine für `ext-session-lock-v1` & `greetd` (ersetzt `hyprlock` + `sddm`) |
| **Wallpaper-Engine** | `awww` (`awww-daemon`) | Flüssige 144-FPS-Übergänge (~2,7 MB RAM) |
| **Terminal & Monitor** | `kitty` + `btop` | Live-Synchronisation via Matugen-Templates |
| **Auto-Updater** | `soberano-update` | Kontinuierlicher Git-Sync + systemd-Timer + `soberano-doctor` |

---

## Projektablauf (Eigenständiges Rust-Ökosystem)

Nur **6 Basisprozesse** bleiben dauerhaft aktiv (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` und `soberano-polkitd` — gesamt **`149,8 MB PSS`**, `-49,4%`). Alle **18 interaktiven Tools** starten bei Bedarf und geben 100 % des RAM frei (`0,0 MB` im Leerlauf):

```mermaid
flowchart LR
  subgraph S["01 - Boot & Resident Session (6 procs · 149.8 MB PSS)"]
    Boot["greetd + soberano-greeter (tuigreet fallback)"] --> Hypr["Hyprland (Native Lua · 124.2 MB PSS)"]
    Hypr --> Bar["soberano-bar-rs (wl_shm + Cairo · 13.8-22.4 MB PSS · 0 GPU)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock · 0.5 MB PSS)"]
    Hypr --> Audiod["soberano-audiod (PipeWire · 2.1 MB PSS)"]
    Hypr --> Polkit["soberano-polkitd (GIO D-Bus · 0.4-1.09 MB PSS)"]
  end

  subgraph T["02 - Themes, 13-Layout Menu, Live Wallpaper & Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["soberano-bar-rs, Launcher, Kitty, Btop, GTK, Cursors"]
    Theme["soberano-theme-rs (6 Tabs: 23 Themes, 26 Bars, 20 Menus, 23 Locks, 25 Store)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (adaptive Matugen Cairo -73% PSS)"]
    WP["wallpaper-picker-rs (awww + Steam Workshop QR + LWE 165 fps)"] --> Overlay["v3-hardlink Overlay + PKGV + 125 Hz Shim + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - 18 On-Demand Rust Tools (0.0 MB Idle)"]
    Ondemand["launcher-rs, shot-rs, session-rs, polkit-rs, lock-rs, audiod-rs, sysup-rs, overview/switcher, keybinds, hardware, dashboard, display"] --> Release["Live inotify theme hot-reload & 0 MB on close"]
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

### Versions-Highlights (`v2.9.0` / `v2.9.1` → `v2.1.4`)
- **`v2.9.0` / `v2.9.1` — Soberano Steam (`soberano-steam-rs`, `0% CEF`, `129–159 MB PSS`):** Nativer Linux-Steam-Client in Rust + GTK4 mit komplettem Steam Store (`199k+` Titel, HD-Trailer über `mpv`, ProtonDB, DLCs), sofortiger Offline-Bibliothek (`appinfo.vdf` + CM WebSocket/Protobuf), 16-Worker-CDN-Downloader (`AES-256` + `pwrite64` + `SHA-1`), **4 Layouts + 8 100%-Matugen-Materialien** im neuen Studio-Tab **`Steam · 8`** (6 Tabs), On-Demand-Steam-Bridge mit `steam_api`-Erkennung + Headless-Auto-Shutdown (`--watch-bridge`, `0 MB` Leerlauf) und einmaligem Opt-in in `~/.config/soberano/features.conf`.

- **`v2.5.0`**: Eigene Wayland-Shell **`soberano-bar-rs`** in reinem Rust (`wl_shm` + Cairo + GIO D-Bus, **`0 GTK4`**, **`0 GPU-FDs`**, **`13,8–22,4 MB PSS`**) ersetzt `wayle-bin` (`173,8 MB PSS`, `23 GPU-FDs`) mit voller 48-Theme- und 26-Bar-Preset-Parität, D-Bus-Benachrichtigungen, SNI+DBusMenu-Tray mit Untermenüs, 4-Byte-`wp_viewporter`-Backdrop für Außenklick-Popups und Theme-Wechsel in **`~328 ms`**; `migrations/0009-wayle-to-soberano-bar.sh` migriert bestehende Installationen sicher, und alle 4 Soberano-Daemons laufen mit `0 GPU-FDs` (Basis-Sitzung **`149,8 MB PSS`**, **`-49,4%`**).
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
| `Super + D` | Nativer Launcher (`soberano-launcher-rs` — 20 Layouts, 11 Materialien) |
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
soberano-doctor                      # vollständiger Nur-Lese-Audit im Terminal (ändert nichts, kein sudo)
soberano-doctor --fix                # heilt Git, ABI/Binaries, Symlinks, systemd, GTK/MIME, Polkit & Daemons
soberano-doctor --preflight          # schneller Vorab-Check vor System-Upgrades (/, HOME, /boot, db.lck, Keyring, Kernel)
soberano-doctor --preflight-dotfiles # leichter Vorab-Check in soberano-update vor git fetch
soberano-doctor --report             # speichert bereinigtes Dossier unter ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md
soberano-doctor --fix --report       # zuerst Selbstheilung, danach bereinigtes Dossier
soberano-doctor --json               # strukturiertes JSON (ohne externe Abhängigkeiten, für Skripte/CI)
soberano-doctor --quiet              # kompakte Ansicht nur mit WARN/FAIL und offenen sudo-Aktionen
```

- **Binaries & Rolling-ABI (`ldd`)**: testet alle 25 Rust-Binaries auf der lokalen CPU, erkennt fehlende `.so`-Bibliotheken nach Rolling-Updates, validiert `libsoberano_lwe_mouse.so` und führt `soberano-lock-rs --check` + `soberano-bar-rs --check` aus.
- **Aktive Wayland-Sitzung**: prüft `hyprctl configerrors`, `#version 300 es`-Shader, `soberano-bar-rs` (`0 GPU-FDs`), `awww-daemon` (`<defunct>`-Zombie-Erkennung), `soberano-soundd-rs`, `soberano-audiod`-IPC/Fail-Safe, `soberano-polkit.service`, Screen-Portal, defekte Unit-Symlinks und `0 GPU FDs` bei Cairo-HUDs.
- **Hygiene, Preflight & Root-Helper**: prüft Speicherplatz in MiB für `/`, `$HOME` und separates `/boot`/`/efi`, verwaiste `pacman`/Git-Locks, Keyring (`pubring.kbx`), `pacman -Dk`, Cache, kritische `.pacnew`-Dateien, Kernel-/Modul-/Initramfs-Abgleich, veraltete Root-Kopien via `cmp -s`, `error`/`deferred_*`-Autonom-Status, S4-Status und alle 12 sicher entfernbaren Alt-Pakete.

---

## Projektstruktur

```text
soberano/
├── assets/screenshots/     # Echte Desktop-, Übersichts- und Tool-Screenshots
├── bench/run.sh            # Reproduzierbarer lokaler Benchmark (PSS/RSS/Privat + IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Übersetzte READMEs (8 Sprachen)
├── scripts/                # 26 native Rust-Binaries, 125-Hz-LWE-Shim, soberano-setup-greeter.sh & Wrapper
├── tools/                  # 25 Rust-Crates (25 Binaries + lib + cdylib, 0 % Python) + tools/README.md
├── migrations/             # Versionierte, idempotente Migrationen (0001–0010)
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
