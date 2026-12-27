# Soberano — Bureau Wayland en Rust

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <b>Français</b>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Bureau Soberano : Hyprland, barre soberano-bar-rs et Matugen" width="100%">
</p>

Un **écosystème de bureau Wayland autonome en Rust** pour **Arch Linux** et **CachyOS**, bâti sur **Hyprland (Lua natif)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 FD GPU)**, **Matugen (Material Design 3)**, **awww** et **28 binaires natifs Soberano en Rust (27 principaux + Soberano Steam optionnel) + 1 shim `.so`** (0 % Python, 0 `jq` à l'exécution). Soberano fournit aujourd'hui son propre outil pour chaque couche du bureau — remplaçant **13+ paquets tiers** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) avec des gains prouvés (`-87 %` à `-92 %` PSS Shell à `0 FD GPU`, `-49,4 %` RAM session, `-95,7 %` RAM Polkit, `-73 %` PSS HUDs, `0 Mo` au repos sur 21 outils à la demande).

---

## Galerie Visuelle & Préréglages

**Soberano** intègre un moteur de thèmes réactif basé sur Material Design 3. À chaque changement de thème, tous les composants du système (barre soberano-bar-rs, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, curseur double et pack sonore d'interaction) s'adaptent harmonieusement en quelques millisecondes.

| Nordic Slate (Focus & Code) | Cyberpunk Glow (Néon Cyberpunk) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Pastel Doux) | Japanese Minimalist (Wabi-Sabi & Zen) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Brume Organique) | Crimson Eclipse (Éclipse Tactique) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Spectre & Audio) | Tokyo Sakura (Printemps Japonais) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Verre Dépoli) | ROG Cyber-HUD (Télémétrie) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Grille Typographique) | Retro Terminal (Mainframe CRT) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Îlots Flottants) | macOS Dock (Dock Inférieur) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Zéro Distraction) | Blueprint Cyanotype (Plan CAD) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Garage & Multivers) | Baphomet Sigil (Autel Hermétique) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Observatoire Horloger) | Radar Sonar (Portée PPI Abyssale) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Rail Plié & φ) | Synthwave Tape (Platine Hi-Fi & VU PipeWire) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Sanctuaire Abyssal) | Soberano Studio Adaptatif (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 bundles natifs + Boutique officielle GitHub (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) avec 25 architectures multi-bords à la demande vérifiées par SHA-256 — 48 polices officielles Arch distinctes, 48 packs de curseurs vectoriels exclusifs (`Hyprcursor` + `Xcursor`) et zéro ressource recyclée ; toutes les captures proviennent de sessions réelles sans maquette.**
> Basculez avec **`Super + Ctrl + B`** ou **`soberano-theme`** (studio natif GTK4 plein écran `soberano-theme-rs`, **7 onglets** : **Thèmes**, **Barres · 26**, **Menu · 20** (20 mises en page & 11 matériaux), **Verrouillage · 23** (23 silhouettes GPU distinctes + **Activer à la connexion**), **+ Outils · 12** (**120 mises en page structurelles & 9 matériaux** sur les 12 outils), **Steam · 8** (opt-in en 1 clic) et **Boutique · GitHub**). Chaque thème applique fond d'écran, géométrie des barres (26 presets), typographie synchronisée, schéma Matugen, shaders GLSL 300 es adaptatifs, animations, curseur double, emblème SVG et 10 sons DSP Opus — d'un seul coup, sans Python résident.

### Son interactif par thème

Chaque bundle embarque 10 sons synthétisés dédiés — de véritables instruments distincts par leurs harmoniques et leur enveloppe, pas un simple échantillon transposé.

| Événement | Déclencheur |
| :--- | :--- |
| `theme` | changement de thème |
| `open` / `close` | ouverture / fermeture de fenêtre |
| `workspace` | changement d'espace de travail |
| `notify` | notification soberano-bar-rs |
| `error` | demande d'attention |
| `volume` / `mute` | touches audio |
| `shot` | capture d'écran |
| `lock` | verrouillage de session |

Le démon natif en Rust (`scripts/soberano-soundd-rs`) fonctionne en mode **event-push** sur `.socket2.sock` d'Hyprland — **0 réveil/s au repos**, latence <1 ms, **0,0 % CPU au repos** et **~0,5–1,5 Mo PSS**. Les sons d'ambiance se taisent en plein écran (jeux/vidéos) ; les actions explicites répondent toujours. Chaîne `pw-play` → `paplay` → `ffplay`, régénération + normalisation EBU R128 (`loudnorm`) en ~0,51 s via `scripts/soberano-sounds-gen-rs`. Contrôle : `Super + Alt + M` ou `soberano-sounds` (`~/.config/soberano/sound.conf`).

---

## Aperçu Natif des Espaces de Travail

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Aperçu des espaces de travail Soberano avec miniatures en direct" width="100%">
</p>

`Super + A` ouvre une grille GTK4 sur `wlr-layer-shell` (`tools/soberano-overview-rs`) affichant des miniatures **en direct** via `ext-image-copy-capture` toutes les ~700 ms — sans `grim` ni moteur web :

- **Glisser-déposer** : déplacez une miniature vers un autre espace de travail ; relâcher hors grille la remet à sa place.
- **Clavier et souris** : flèches, `Enter` (focus), `Esc` (fermer), clic gauche (changer d'espace), clic central (fermer la fenêtre).
- **Palette vivante & sobriété** : couleurs Matugen relues à chaque ouverture ; ~38 Mo privés (79 Mo PSS), arrêt automatique après `SOBERANO_OVERVIEW_IDLE` secondes (120 par défaut) et démarrage à froid en ~330 ms.

## Outils Natifs

Tous les écrans ci-dessous sont des binaires natifs en Rust (GTK4 + `gtk4-layer-shell` ou `wgpu` + `glyphon`), sans Electron, Qt WebEngine ni Python. Les panneaux ouverts (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) suivent les changements de thème et mode clair/sombre en direct via inotify (`gio::FileMonitor`).

| Soberano Welcome (`soberano-welcome-rs` · Tour Beastie) | Soberano Welcome — Carte d'Architecture des Dossiers |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · Icônes GIO) | Studio `+ Outils · 12` Plein Écran (120 Mises en Page + 9 Matériaux) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Verrouillage · 23` Plein Écran (23 Silhouettes GPU Distinctes) | Soberano Welcome — Mode Clair & Transparence |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-claro.webp" width="100%"> |

| Soberano Studio — Biolum Reef (23 natifs · 26 barres) | Soberano Studio — Origami Paper (géométrie 0px) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| Onglet `Barres · 26` avec aperçu Cairo en direct | Onglet `Boutique · GitHub` (25 thèmes SHA-256) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| Gestionnaire Audio PipeWire (`soberano-audiod-rs`) | Écran de Verrouillage `ext-session-lock-v1` (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Centre de Mises à Jour & Mode Autonome (`soberano-sysup-rs`) | Dashboard Adaptatif (`soberano-dashboard-rs` · grille 3×2) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Coffre de Fonds d'Écran (201 images + moteur live) | Steam Workshop intégré (`AppID 431960` + QR Code) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| HUD Raccourcis (`soberano-keybinds-rs`) | Aperçu (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| Lanceur Start-Tray (`soberano-launcher-rs` · 20 vues) | Lanceur Split-Inspector (`soberano-launcher-rs` · 11 matériaux) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Lanceur Grille GNOME (`soberano-launcher-rs`) | Écran de Connexion `greetd` (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Guide Rapide de Démonstration

| Fonction | Ouverture | À montrer |
| :--- | :--- | :--- |
| **48 Thèmes + 26 Barres + 20 Menus + Verrouillage + Boutique** | `Super + Ctrl + B` | 6 onglets Studio ; **`Menu · 20`** change mise en page et matériau du lanceur en direct, **`Lock · 23`** choisit un thème dédié ou active `soberano-greeter` au démarrage |
| **Lanceur Natif (20 Mises en Page + 11 Matériaux)** | `Super + D` / `V` / `C` | Recherche floue + fréquence, actions `>`, **presse-papiers visuel**, **calculatrice scientifique** (`DEC`/`HEX`/`BIN`) & `--dmenu` — remplace `fuzzel` + `gnome-calculator` |
| **Capture, Éditeur Cairo & Loupe 11×11** | `Print` / `Super + Shift + S` / `P` | Capture figée `zwlr-screencopy`, éditeur vectoriel Cairo, épinglage flottant & pipette `11×11` — remplace `grim`/`slurp`/`swappy`/`hyprpicker` |
| **Overlay Session, Polkit & Alt+Tab** | `Super + X` / `Alt + Tab` | Overlay S4/alimentation (`soberano-session-rs`), Alt+Tab visuel (`soberano-switcher`) & Polkit headless `1,09 Mo PSS` (`-95,7 %` RAM vs `hyprpolkitagent`) |
| **Gestionnaire Audio PipeWire** | `Super + Alt + O` | Canaux virtuels (`Jeux`, `Musique`, `Voix`), routage par application, micros virtuels mixés et scènes TOML — remplace `pavucontrol` |
| **Mises à Jour & Mode Autonome** | `Super + Alt + U` ou bouton barre | Profils (`fast`/`aur`/`source`), **Soberano uniquement** sans mot de passe ou **Mode Autonome** (1× mot de passe, `visudo` sans joker, report en jeu/batterie) |
| **Écran de Verrouillage Natif** | `Super + L` | `ext-session-lock-v1` (`wgpu` + `glyphon`), **23 architectures vivantes 60 FPS + audio DSP `.opus` dédié** (12 couches WGSL, parallaxe 3D + halo curseur `wl_pointer`, Wallpaper Engine automatique), flou 32-tap et PAM fail-closed — remplace `hyprlock` |
| **Fonds & Steam Workshop** | `Super + W` | Coffre local + **Steam Workshop** avec connexion QR Code, filtres `SFW`/`18+`/résolution et `165 fps` verrouillés sur écran `165 Hz` |
| **Aperçu en Direct** | `Super + A` | Miniatures temps réel `ext-image-copy-capture` et glisser-déposer |
| **GameMode & Hibernation S4** | `Super + G` / Dashboard | Tearing `immediate`, PipeWire `256` frames, restauration auto de Wallpaper Engine et grille `3×2` avec `Hiberner` / `Veille Hybride` |
| **Raccourcis & Télémétrie** | `Super + K` / Clic CPU-RAM | Recherche instantanée et lecture directe `/proc` + `statvfs` (0 % RAM fermé) |

---

## Points Forts de l'Architecture

- **Installateur TUI (`dialog`) avec détection matérielle** : identifie GPU (NVIDIA/AMD/Intel/VM), microarchitecture CPU exacte (`znver5`, `alderlake`, `skylake`, etc.) et pavé tactile ; calibre `CFLAGS="-march=native -O3 -pipe -fno-plt"` et `MAKEFLAGS` anti-OOM.
- **Centre de Mises à Jour & Mode Autonome (`soberano-sysup-rs`)** : unifie `~/.config/soberano/system.conf` (`fast`/`aur`/`source`), mise à jour Soberano sans `sudo`, planification (`Manual`/`Auto 2h`/`Daily HH:MM`) et **Mode Autonome Headless** optionnel.
- **Soberano Native Shell (`soberano-bar-rs`) + 48 Thèmes Complets** : shell Wayland pur Rust (`13,8–22,4 Mo PSS`, `0 GTK4 / 0 FD GPU`, `-87%` à `-92%` RAM face à `wayle-bin`, changement de thème en `~328 ms`) — 23 natifs + 25 sur la Boutique GitHub (SHA-256), 26 barres, 48 polices Arch, 48 curseurs doubles et 480 sons DSP `.opus`.
- **Audio PipeWire (`soberano-audiod`) & Verrouillage (`soberano-lock-rs`) Natifs** : `soberano-audiod` (`2,1–2,6 Mo PSS`, 0 lib GTK, 10 layouts + 9 matériaux dans la GUI, respecte l'opt-out lors des mises à jour, arrêt propre avec `core.sync()`, tolérance aux suffixes USB `.99`/`.2` et `audio.rate`) remplace `pavucontrol` ; `soberano-lock-rs` (23 silhouettes GPU distinctes + 25 thèmes Boutique) remplace `hyprlock`.
- **Soberano Files (`soberano-files-rs`) & Tour Welcome (`soberano-welcome-rs`)** : Gestionnaire de fichiers natif GTK4 (`Super + E` & `inode/directory`, onglets, double panneau `F3`, aperçu rapide, icônes GIO couleur, 10 layouts + 9 matériaux) remplace `nemo` ; tour interactif en 9 pages illustré par Beastie couvrant l'arborescence, les outils, la transparence (dev solo, tiers, future licence entreprise CNPJ) et case persistante au démarrage.
- **Palette Matugen & Shaders GLSL** : Material Design 3 en temps réel (`Super + Alt + B`), mode clair (`matugen_light`) et 19 shaders `#version 300 es` (`Super + Alt + S`).

---

## Pourquoi Rust plutôt qu'Electron ou JavaScript

Les shells basés sur JS/GJS/Electron, Qt/QML ou de lourdes barres GTK4 GPU gardent des runtimes complets en mémoire en permanence. Dans Soberano, toute la barre/shell (`soberano-bar-rs`) et les **25 crates Rust** de ce dépôt (**26 binaires** + `soberano-theme-style` + `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` — voir [`tools/README.md`](../../tools/README.md)) dialoguent directement avec Wayland, Hyprland, PipeWire, D-Bus, `/sys` et `/proc`, et réduisent la RAM de la session de base à 6 processus de **`296,3 Mo` à `149,8 Mo PSS` (`-49,4%`)** (`25,4 Mo PSS` pour les 4 démons Soberano avec `0 FD GPU`), tandis que **18 outils à la demande restent à `0,0 Mo` au repos**.

La barre upstream `wayle-bin` (Rust/GTK4, `173,8 Mo PSS`, `23 FD GPU`) a été remplacée par notre propre shell Wayland en Rust pur (`tools/soberano-bar-rs`) construit directement sur `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus :
- **Zéro GTK4, zéro FD GPU** : supprime le contexte Vulkan/EGL/GL permanent (`23 → 0 FD GPU`) et réduit la RAM de la barre de **`-87,1%` actif / `-92,1%` au repos** (`173,8 Mo → 13,8–22,4 Mo PSS`), avec réduction automatique du `SlotPool` et `malloc_trim(0)`.
- **Parité complète 48 thèmes & 26 presets** : lit `~/.config/wayle/config.toml` et `_external_theme.scss`, rend les 23 ADN visuels natifs + rails horizontaux/verticaux, recharge à chaud via `inotify` en `<5 ms` et accélère le changement de thème de `>3,5 s` à **`~328 ms`**.
- **Services de shell complets** : serveur `org.freedesktop.Notifications` intégré (toasts + historique + DND), systray `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` profondeur 2 (sous-menus, menus clic gauche Ayatana, focus de fenêtres entre workspaces Hyprland), MPRIS2, OSD, infobulles et un **backdrop `wp_viewporter` de 4 octets** qui ferme instantanément tout popup au clic extérieur.

### Preuve Mesurée de Réduction de Consommation (Mesuré `2026-12-22`)

Mesuré en direct via `/proc/<pid>/smaps_rollup` sur `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, IPC Hyprland médian **`0,01 ms`** (`0,01–0,06 ms`) :
- **Session résidente complète (6 processus) :** **`149,8 Mo PSS`** (`134,4 Mo` Privés, `210,7 Mo` RSS — **`-49,4%`** face aux `296,3 Mo` de la v2.4.5) — `Hyprland` `124,2 Mo`, `soberano-bar-rs` `22,4 Mo` actif (`13,8 Mo` au repos, `0 FD GPU`), `awww-daemon` `0,3 Mo`, `soberano-soundd-rs` `0,5 Mo`, `soberano-audiod` `2,1 Mo` et `soberano-polkitd` `0,4 Mo` (`1,09 Mo` pic). Tous les **18 outils à la demande restent à `0,0 Mo` au repos**.

| Fonction du Bureau | Avant (Pile tierce historique) | Aujourd'hui (Écosystème Rust Soberano) | Gain mesuré |
| :--- | :--- | :--- | ---: |
| **Shell / Barre de Bureau** | `wayle` (`wayle-bin` GTK4 · **173,8 Mo PSS**, **23 FD GPU**) | `soberano-bar-rs` (Rust pur `wl_shm` + Cairo · **13,8–22,4 Mo PSS**, **0 FD GPU**) | **`-87,1%` à `-92,1%` PSS · `0` GPU** |
| **Agent Polkit Résident** | `hyprpolkitagent` (Qt6/QML · **25,1 Mo** TotalPss) | `soberano-polkitd` (GIO headless · **0,4–1,09 Mo PSS**, 0 Qt/GTK) | **`-95,7 %` RAM (`23×`)** |
| **HUDs de Thème (3×)** | GTK4 Vulkan/GL avec contexte GPU permanent | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D) | **`-73 %` PSS · `0` GPU** |
| **Lanceur + Calc + Clip** | `fuzzel` + `gnome-calculator` (**11,67 Mio** + libadwaita) | `soberano-launcher-rs` (**884 Ko** · 20 vues + 11 matériaux) | **`-93 %` disque · `0 Mo` repos** |
| **Capture + Éditeur + Loupe** | `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 Ko** · loupe 11×11 + Cairo) | **`4→1` bin · `0 Mo` repos** |
| **Audio PipeWire** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,1–2,6 Mo PSS**, 0 GTK) + GUI à la demande | **`0` GTK · `0 Mo` GUI** |
| **Aperçu & Alt+Tab** | `quickshell` (**6,20 Mio** + Qt6/QML résident) | `soberano-overview-rs` + `soberano-switcher` (**848 Ko**) | **`0` Qt6 · `0 Mo` repos** |
| **Connexion & Verrouillage** | `sddm` (**5,35 Mio** + Qt6/Xorg) + `hyprlock` (**0,86 Mio**) | `soberano-lock-rs` + `soberano-greeter` (moteur 60 FPS unique) | **`0` Xorg · `0 Mo` post-login** |

---

## Pile de Composants

| Composant | Binaire | Rôle Principal |
| :--- | :--- | :--- |
| **Compositeur** | `Hyprland` (`hyprland.lua`) | Gestionnaire Wayland 100 % Lua natif (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `soberano-bar-rs` | Barre Wayland pur Rust (`0 GTK4 / 0 FD GPU`, `13,8–22,4 Mo PSS`), notifications, systray SNI+DBusMenu, popups, OSD & Matugen (remplace `wayle-bin`) |
| **Aperçu** | `soberano-overview-rs` | Grille d'espaces avec miniatures en direct (GTK4 + layer-shell) |
| **Moteur Couleurs** | `matugen` (`matugen-bin`) | Material Design 3 synchronisant soberano-bar-rs, Hyprland, Kitty, Fuzzel, Btop & GTK3/4 |
| **Lanceur / Calc / Clip** | `soberano-launcher-rs` | 20 mises en page + 11 matériaux, presse-papiers visuel, calculatrice & `--dmenu` (remplace `fuzzel` + `gnome-calculator`) |
| **Capture / Polkit / Session** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Éditeur Cairo + loupe 11×11, Polkit `1,09 Mo PSS` (`-95,7 %`), overlay S4 |
| **Connexion & Verrouillage** | `soberano-lock-rs` / `soberano-greeter` | Moteur 60 FPS WGSL unique pour `ext-session-lock-v1` & `greetd` (remplace `hyprlock` + `sddm`) |
| **Fonds d'Écran** | `awww` (`awww-daemon`) | Transitions fluides à 144 FPS (~2,7 Mo RAM) |
| **Terminal & Moniteur** | `kitty` + `btop` | Synchronisés en temps réel via modèles Matugen |
| **Mise à Jour** | `soberano-update` | Sync Git continue + timer systemd + `soberano-doctor` |

---

## Flux du Projet (Écosystème Rust Autonome)

Seuls **6 processus de base** restent résidents durant toute la session (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` et `soberano-polkitd` — **`149,8 Mo PSS`** au total, soit **`-49,4%`** face à `v2.4.5`, avec les 4 démons Soberano à **`0 FD GPU`**). Tous les **18 outils interactifs** démarrent à la demande et libèrent 100 % de la RAM (`0,0 Mo` au repos) :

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
    Theme["soberano-theme-rs (5 Tabs: 23 Themes, 26 Bars, 20 Menus, 23 Locks, 25 Store)"] --> Matugen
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

### Nouveautés clés (`v2.9.0` / `v2.9.1` → `v2.1.4`)
- **`v2.9.0` / `v2.9.1` — Soberano Steam (`soberano-steam-rs`, `0% CEF`, `129–159 Mo PSS`) :** Client Steam Linux natif en Rust + GTK4 avec Boutique complète (`199k+` jeux, bandes-annonces HD via `mpv`, ProtonDB, DLCs), bibliothèque hors-ligne instantanée (`appinfo.vdf` + CM WebSocket/Protobuf), téléchargeur CDN parallèle 16 workers (`AES-256` + `pwrite64` + `SHA-1`), **4 mises en page + 8 matériaux 100% Matugen** dans le nouvel onglet **`Steam · 8`** du Studio (6 onglets), pont Steam à la demande avec détection `steam_api` + arrêt automatique headless (`--watch-bridge`, `0 Mo` au repos) et opt-in unique persistant dans `~/.config/soberano/features.conf`.

- **`v2.5.0`**: shell Wayland **`soberano-bar-rs`** en Rust pur (`wl_shm` + Cairo + GIO D-Bus, **`0 GTK4`**, **`0 FD GPU`**, **`13,8–22,4 Mo PSS`**) remplaçant `wayle-bin` (`173,8 Mo PSS`, `23 FD GPU`) avec parité 48 thèmes & 26 presets, notifications D-Bus, systray SNI+DBusMenu avec sous-menus, backdrop `wp_viewporter` de 4 octets fermant les popups au clic extérieur et changement de thème en **`~328 ms`** ; `migrations/0009-wayle-to-soberano-bar.sh` migre proprement les installations et les 4 démons Soberano tournent à `0 FD GPU` (session de base **`149,8 Mo PSS`**, **`-49,4%`**).
- **`v2.3.2`** : `soberano-lock-rs` doté de **23 architectures GPU vivantes à 60 FPS** (12 couches WGSL, parallaxe 3D + halo curseur `wl_pointer`, flou Vogel 32-tap, intégration automatique **Wallpaper Engine**), **23 packs DSP `.opus` dédiés** (`lock`/`key`/`error`/`open` via `pw-play -P`) et onglet Studio **`Lock · 23`** (23 miniatures Cairo 1:1 + `Sound: ON/OFF`).
- **`v2.3.1`** : **Mode Autonome Headless** optionnel (`soberano-sysup-helper` + règle `visudo` sans joker + garde jeux/batterie), rechargement à chaud inotify sur tous les panneaux GTK4 et QA bout-en-bout sur VMs KVM propres **Arch Linux (`24/24 PASS`)** et **CachyOS (`26/26 PASS`)**.
- **`v2.3.0`** : `soberano-lock-rs`, `soberano-audiod` (`2,6 Mo PSS`) + `soberano-audiod-rs`, `soberano-sysup-rs`, `soberano-cleanup-legacy.sh` et `eglSwapInterval(0)` verrouillant `165 swaps/s` sur écran `165 Hz`.
- **`v2.2.3` – `v2.1.4`** : **Steam Workshop** intégré avec QR Code et filtres `SFW`/`18+`, hibernation S4 adaptative (Limine/GRUB/systemd-boot/Btrfs/ZRAM/NVIDIA), latence minimale (`immediate = true`, PipeWire `256` frames), `--live-restore` post-GameMode, 20 thèmes Vague 2 (7 clairs + 6 Valve + 7 analogiques/CRT), mises à jour Boutique SHA-256 et suppression complète de `jq` à l'exécution.

---

## Installation

### 1. Installation Rapide (1 commande — Arch Linux & CachyOS)
Fonctionne directement en TTY sous `bash`, `zsh`, `fish` (défaut sur CachyOS) et `sh`. Le bootstrap vérifie le tag et le hash de commit GitHub avant d'exécuter `install.sh` :

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

Diagnostic matériel sans aucune modification (`--dry-run`) :

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> L'installateur respecte les fournisseurs déjà présents via `pacman -T` (`jack2` sur CachyOS, `rustup`, `NVIDIA-MODULE`), évitant tout conflit sous `--noconfirm`.

### 2. Installation Manuelle via Git

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # simulation sûre (dry-run)
./install.sh          # installation complète
```

### 3. QA Automatisé en VM Propre (Arch + CachyOS)

```bash
./tools/qa-vm.sh --static-only        # vérifications statiques locales (sans VM)
./tools/qa-vm.sh --distro arch        # VM jetable Arch Linux pur
./tools/qa-vm.sh --distro cachyos     # VM jetable CachyOS réel
./tools/qa-vm.sh --distro both        # suite complète sur les deux distros
```

---

## Centre de Mises à Jour & Mode Autonome

**Soberano Update** (`Super + Alt + U`, clic gauche sur le bouton de la barre ou Fuzzel) regroupe les mises à jour système et projet dans un panneau GTK4 (`soberano-sysup-rs`) :

- **Profils unifiés (`~/.config/soberano/system.conf`)** : `fast` (binaires portables), `aur` (compilation partielle) ou `source` (`pkgctl`/`makepkg -march=native`).
- **Soberano uniquement (sans `sudo`)** ou **Tout mettre à jour**, planification **Manuel / Auto (2h) / Quotidien HH:MM**.
- **Mode Autonome Headless (opt-in, 1× mot de passe)** : installe `/usr/local/libexec/soberano-sysup-helper`, règle `/etc/sudoers.d/50-soberano-sysup` sans joker (`visudo -cf`) et `soberano-sysup-auto.timer`, diffère en jeu/plein écran/batterie, ne redémarre jamais seul et se révoque en 1 clic.
- **Migration sûre d'écran de connexion/verrouillage (`soberano-setup-greeter.sh`)** : lors d'une mise à jour depuis **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`** ou **`hyprlock`/`swaylock`**, Soberano ne remplace ni ne supprime jamais silencieusement votre écran actuel ; il propose explicitement **(1) Garder l'actuel**, **(2) Remplacer par Soberano Greeter (en gardant l'ancien en secours)** ou **(3) Remplacer ET supprimer l'ancien paquet**, avec validation `--check`, secours permanent `tuigreet` et rollback automatique en cas d'échec.
- **CLI** :
  ```bash
  soberano-update              # met à jour Soberano uniquement (sans sudo)
  soberano-sysup --cli         # menu interactif en TTY
  soberano-sysup --auto-status # vérifie l'état du mode autonome
  ```

---

## Raccourcis Clavier Principaux

| Raccourci | Action |
| :--- | :--- |
| `Super + Enter` | Ouvrir le terminal Kitty |
| `Super + Q` / `Super + Shift + Q` | Fermer la fenêtre / Forcer l'arrêt du processus actif |
| `Super + D` | Lanceur Natif Unifié (`soberano-launcher-rs` — 20 vues, 11 matériaux) |
| `Super + Space` | Basculer Flottant / Tiling |
| `Super + Shift + S` / `Print` / `Super + P` | Capture figée + éditeur Cairo / Pipette `11×11` (`soberano-shot-rs`) |
| `Alt + Tab` / `Super + X` | Switcher visuel `soberano-switcher` / Overlay Session & S4 (`soberano-session-rs`) |
| `Super + A` | Aperçu des espaces de travail (miniatures en direct) |
| `Super + W` / `Super + Shift + W` / `Super + Alt + W` | Fonds & Steam Workshop / Fonds animés / Fond aléatoire |
| `Super + Ctrl + B` | Soberano Studio (23 thèmes, 26 barres, Verrouillage & Boutique) |
| `Super + Alt + M` / `O` / `U` | Sons / Audio PipeWire / Centre de mises à jour |
| `Super + Alt + B` / `S` / `A` | Schéma Matugen / Shaders GLSL / Animations |
| `Super + V` | Historique du presse-papiers (`cliphist` + `fuzzel`) |
| `Super + G` / `Super + F1` | GameMode compétitif |
| `Super + Shift + P` / `F2` / `Shift + E` | Profils d'énergie / Bascule Eco rapide |
| `Super + M` / `Super + K` | Écrans & Hz / HUD Raccourcis |
| `Super + S` / `Super + Ctrl + S` | Afficher / Envoyer dans le Scratchpad |
| `Super + C` / `E` / `B` / `L` | Calculatrice / Fichiers / Navigateur / Verrouiller la session |

Vos surcharges personnelles vivent dans les fichiers ignorés par Git `config/hypr/config/user_binds.lua`, `user_variables.lua` et `user_rules.lua`.

---

## Profils d'Énergie (CPU + GPU)

`scripts/soberano-power-profile.sh` (moteur Rust sans dépendance `scripts/soberano-power-rs`, verrou `flock`, helper `/usr/local/libexec/soberano-power-helper`) adapte gouverneurs et limites par cœur (`cpuinfo_min_freq`/`cpuinfo_max_freq`, sûr sur CPU hybrides Intel P+E) :

```bash
soberano-power-profile.sh --menu | --eco | --balanced | --compute | --toggle-eco | --status | --probe | --dry-run
```

| Pilote | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (plancher fixe) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## Diagnostic Forensique, Auto-Réparation & Support (`soberano-doctor`)

Écrit en Bash pur (zéro Python, zéro `jq`, zéro télémétrie), `soberano-doctor` audite **9 domaines critiques en ~1 seconde**, auto-répare les pannes non-root et génère un dossier Markdown 100% local et anonymisé pour Discord ou GitHub Issues.

```bash
soberano-doctor                      # audit complet en lecture seule (ne modifie rien, aucun sudo)
soberano-doctor --fix                # auto-répare Git, ABI/binaires, liens, systemd, GTK/MIME, Polkit et daemons
soberano-doctor --preflight          # pré-vérification rapide avant mise à jour système (/, HOME, /boot, db.lck, keyring, noyau)
soberano-doctor --preflight-dotfiles # pré-vérification légère exécutée par soberano-update avant git fetch
soberano-doctor --report             # enregistre le dossier anonymisé dans ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md
soberano-doctor --fix --report       # auto-répare d'abord puis génère le dossier anonymisé
soberano-doctor --json               # sortie JSON structurée (zéro dépendance externe, prête pour CI/scripts)
soberano-doctor --quiet              # vue compacte affichant uniquement WARN/FAIL et actions sudo
```

- **Binaires & ABI rolling (`ldd`)** : teste les 26 binaires Rust sur le CPU local, détecte les `.so` manquantes après mise à jour rolling, valide `libsoberano_lwe_mouse.so` ainsi que `soberano-lock-rs --check` et `soberano-bar-rs --check`.
- **Session Wayland active** : vérifie `hyprctl configerrors`, shader `#version 300 es`, `soberano-bar-rs` (`0 FD GPU`), `awww-daemon` (détection des zombies `<defunct>`), `soberano-soundd-rs`, IPC/fail-safe `soberano-audiod`, `soberano-polkit.service`, portail d'écran, liens systemd cassés et `0 GPU FDs` des HUDs Cairo.
- **Hygiène, preflight & helpers root** : contrôle l'espace disque en Mio sur `/`, `$HOME` et `/boot`/`/efi`, les verrous `pacman`/Git orphelins, le trousseau (`pubring.kbx`), `pacman -Dk`, le cache, les `.pacnew` critiques, la cohérence noyau/modules/initramfs, les copies root obsolètes via `cmp -s`, les états autonomes `error`/`deferred_*`, l'état S4 et les 12 anciens paquets supprimables.

---

## Structure du Projet

```text
soberano/
├── assets/screenshots/     # Captures réelles du bureau, de l'aperçu et des outils
├── bench/run.sh            # Benchmark local reproductible (PSS/RSS/Privé + IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Traductions du README (8 langues)
├── scripts/                # 26 binaires natifs Rust, shim LWE 125 Hz, soberano-setup-greeter.sh & wrappers
├── tools/                  # 25 crates Rust (26 binaires + lib + cdylib, 0 % Python) + tools/README.md
├── migrations/             # Migrations versionnées et idempotentes (0001–0010)
├── sounds/themes/          # 23 packs × 10+ événements (.opus 48 kHz mono, loudnorm)
├── wallpapers/             # Collection sélectionnée de fonds dynamiques (.webp)
└── install.sh              # Installateur TUI avec détection matérielle
```

---

## Licence

Le code de ce dépôt est distribué sous licence **MIT** — texte complet dans [`LICENSE`](../../LICENSE). Les images dans `wallpapers/` appartiennent à leurs auteurs respectifs et ne sont pas couvertes par la licence MIT.

---

<p align="center">
  <b>Soberano</b> • Bureau Wayland en Rust pour Arch Linux &amp; CachyOS
</p>
