# Soberano — Escritorio Wayland en Rust

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <b>Español</b> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Escritorio Soberano: Hyprland, barra Wayle y Matugen" width="100%">
</p>

Arquitectura ligera, modular y de altísimo rendimiento para **Arch Linux** y **CachyOS**, construida desde cero sobre **Hyprland (Lua Nativo)**, **Wayle Shell (`wayle-bin` en Rust/GTK4)**, **Matugen (Material Design 3)**, **Fuzzel** y **awww**. La vista general de espacios de trabajo también es nativa: GTK4 + `wlr-layer-shell`, escrita en Rust dentro de este repositorio.

---

## Galería Visual y Presets

**Soberano** cuenta con un motor de temas responsivo integrado con Material Design 3. Al cambiar de tema, todos los componentes del sistema (barra Wayle, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, el cursor dual y el paquete de sonidos de interacción) se adaptan en armonía en cuestión de milisegundos.

| Nordic Slate (Enfoque y Código) | Cyberpunk Glow (Neón Cyberpunk) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Pastel Suave) | Japanese Minimalist (Wabi-Sabi y Zen) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Niebla Orgánica) | Crimson Eclipse (Eclipse Táctico) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Espectro y Audio) | Tokyo Sakura (Primavera Japonesa) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Vidrio Esmerilado) | ROG Cyber-HUD (Telemetría) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Cuadrícula Tipográfica) | Retro Terminal (Mainframe CRT) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Islas Flotantes) | macOS Dock (Dock Inferior) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Cero Distracciones) | Blueprint Cyanotype (Plano CAD) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Garaje y Multiverso) | Baphomet Sigil (Altar Hermético) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Observatorio Horológico) | Radar Sonar (Alcance PPI Abisal) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Riel Plegado y φ) | Synthwave Tape (Deck Hi-Fi y VU PipeWire) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Santuario Abisal) | Soberano Studio Adaptativo (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 paquetes nativos + Tienda oficial en GitHub (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) con 25 arquitecturas multi-borde bajo demanda verificadas por SHA-256 — 48 fuentes oficiales distintas de Arch, 48 paquetes de cursores vectoriales exclusivos (`Hyprcursor` + `Xcursor`) y cero recursos reciclados; todas las capturas provienen de sesiones reales, sin maquetas.**
> Cambia con **`Super + Ctrl + B`** o **`soberano-theme`** en la terminal (estudio nativo GTK4 `soberano-theme-rs`, pestañas **Temas**, **Barras · 26**, **Bloqueo · 23** y **Tienda · GitHub**). Cada tema aplica fondo de pantalla, geometría de barra Wayle (26 presets + bordes propios), tipografía sincronizada en barra/GTK4/HUD/Fuzzel/Kitty, dashboard y esquema Matugen, shaders GLSL 300 es adaptativos, curva de animación, cursor vectorial (`Hyprcursor` + `Xcursor`), emblema SVG y un paquete de 10 sonidos DSP en Opus — todo de una sola vez, sin Python residente.

### Sonido interactivo por tema

Cada paquete incluye su propio conjunto de 10 sonidos sintetizados — no es la misma muestra transpuesta, sino otro instrumento. Una campana de templo, una onda cuadrada distorsionada y un pad lento se diferencian por sus parciales armónicos y su envolvente, no solo por el tono.

| Evento | Se dispara al |
| :--- | :--- |
| `theme` | cambiar de paquete |
| `open` / `close` | abrir / cerrar ventana |
| `workspace` | cambiar de espacio de trabajo |
| `notify` | notificación de Wayle |
| `error` | ventana solicitando atención |
| `volume` / `mute` | teclas de audio |
| `shot` | captura de pantalla |
| `lock` | bloqueo de sesión |

El demonio nativo en Rust (`scripts/soberano-soundd-rs`) opera en modo **event-push** directamente sobre `.socket2.sock` de Hyprland — **0 despertares/s en reposo**, reacción <1 ms, **0,0% CPU en reposo** y **~0,5–1,5 MB PSS** — sin sondeo, sin `hyprctl` por evento, sin Python residente y sin `fork/exec` de shell. Los eventos ambientales guardan silencio sobre ventanas en pantalla completa (juegos o video); las acciones explícitas (volumen, silencio, captura, bloqueo) siempre responden. La reproducción intenta `pw-play` → `paplay` → `ffplay`, por lo que sobrevive a un `libsndfile` sin Opus. Ajustes: `SOBERANO_SOUND_VOLUME` (0–1, por defecto `0.55`) y `SOBERANO_SOUND_DEBOUNCE` (ms, por defecto `110`). El paquete completo se regenera y normaliza (EBU R128 `loudnorm`) en ~0,51 s mediante `scripts/soberano-sounds-gen-rs`.

Control: `Super + Alt + M` abre el menú, o `soberano-sounds` en terminal — `volume <0-100>`, `on`, `off`, `toggle`, `test`, `reset`. Las preferencias se guardan en `~/.config/soberano/sound.conf` (volumen y `enabled`), persisten tras reiniciar sin variables de entorno; `SOBERANO_SOUND_VOLUME` sigue teniendo prioridad para pruebas puntuales.

Al iniciar sesión, el paquete activo reproduce su firma sonora (`theme.opus`) una sola vez tras responder el servidor de audio — el mismo sonido del cambio de tema, sin archivos extra. Desactivar los sonidos en el menú también silencia el aviso de inicio.

---

## Vista General de Espacios de Trabajo (Nativa)

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Vista general de espacios de trabajo de Soberano con miniaturas en vivo" width="100%">
</p>

`Super + A` abre una cuadrícula de espacios de trabajo en GTK4 sobre `wlr-layer-shell`, escrita en Rust y mantenida en `tools/soberano-overview-rs`. Cada recuadro es un espacio de trabajo; las ventanas se muestran en miniatura **en vivo**, capturadas por `ext-image-copy-capture` cada ~700 ms — sin `grim`, sin servidor intermedio y sin motor web.

- **Arrastrar y soltar**: mantén la miniatura y suéltala en otro espacio de trabajo para mover la ventana; soltar fuera de la cuadrícula la devuelve a su origen.
- **Teclado y ratón**: las flechas navegan, `Enter` enfoca, `Esc` cierra. Clic izquierdo cambia de espacio, clic central cierra la ventana.
- **Paleta viva**: los colores se leen de la caché de Matugen en cada apertura — cambiar de tema surte efecto al instante sin reiniciar nada.
- **Costo real**: ~38 MB privados (79 MB PSS con bibliotecas GTK4 compartidas), 0% CPU cerrado y ~2% abierto. Tras `SOBERANO_OVERVIEW_IDLE` segundos cerrado (por defecto 120, `0` lo desactiva), el demonio termina y devuelve toda la memoria; el siguiente `Super + A` arranca en frío en ~330 ms.
- **A prueba de compilaciones obsoletas**: el lanzador `soberano-overview.sh` detiene demonios desactualizados y recompila localmente si el binario publicado no corre en la CPU del cliente.

## Herramientas Nativas

Todas las pantallas siguientes son binarios nativos en Rust (GTK4 + `gtk4-layer-shell` o `wgpu` + `glyphon`), sin Electron, sin Qt WebEngine y sin Python. Los paneles persistentes (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) siguen los cambios de tema y modo claro/oscuro en vivo mediante inotify (`gio::FileMonitor`) sin tener que cerrar y reabrir.

| Soberano Studio — Biolum Reef (23 nativos · 26 barras) | Soberano Studio — Origami Paper (geometría 0px) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| Pestaña `Barras · 26` con vista previa Cairo | Pestaña `Tienda · GitHub` (25 temas SHA-256) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| Gestor de Audio PipeWire (`soberano-audiod-rs`) | Pantalla de Bloqueo `ext-session-lock-v1` (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Central de Actualizaciones y Modo Autónomo (`soberano-sysup-rs`) | Dashboard Adaptativo (`soberano-dashboard-rs` · cuadrícula 3×2) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Bóveda de Fondos (201 elementos + motor en vivo) | Steam Workshop integrada (`AppID 431960` + Código QR) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| HUD de Atajos (`soberano-keybinds-rs`) | Vista General de Espacios (`soberano-overview-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

### Guía Rápida de Demostración (para explorar o grabar video)

| Función | Cómo abrir | Qué mostrar |
| :--- | :--- | :--- |
| **48 Temas + 26 Barras + Bloqueo + Tienda** | `Super + Ctrl + B` | Cambia entre temas oscuros, claros (`Yamanote Shinjuku`, `E-Ink Broadsheet`) y de videojuegos; barra, fuente, cursor, shader GLSL, sonidos y paneles abiertos cambian juntos — y la pestaña **`Bloqueo · 23`** permite elegir un tema independiente para la pantalla de bloqueo |
| **Gestor de Audio PipeWire** | `Super + Alt + O` | Crea canales virtuales (`Juegos`, `Música`, `Voz`), enruta apps por regla/anulación, crea micrófonos virtuales con mezcla y guarda escenas TOML — reemplaza `pavucontrol` |
| **Central de Updates y Autónomo** | `Super + Alt + U` o clic en barra | Elige perfil (`fast`/`aur`/`source`), actualiza **Solo Soberano** sin contraseña o activa el **Modo Autónomo** (1× contraseña, `visudo` sin comodines, pospone en juegos/batería) |
| **Pantalla de Bloqueo Nativa** | `Super + L` | Bloqueo real con `ext-session-lock-v1` (`wgpu` + `glyphon`), **23 arquitecturas vivas a 60 FPS con audio DSP `.opus` por tema** (12 capas WGSL, paralaje 3D + luz al cursor `wl_pointer`, barra de carga al teclear, Wallpaper Engine automático), desenfoque 32-tap y PAM fail-closed — reemplaza `hyprlock` |
| **Fondos y Steam Workshop** | `Super + W` | Bóveda local + pestaña **Steam Workshop** con acceso vía Código QR, filtros `SFW`/`18+`/resolución y Wallpaper Engine clavado a `165 fps` en monitor `165 Hz` |
| **Vista General en Vivo** | `Super + A` | Miniaturas en tiempo real vía `ext-image-copy-capture` y arrastre de ventanas entre espacios de trabajo |
| **GameMode e Hibernación S4** | `Super + G` / Dashboard | Tearing `immediate`, PipeWire `256` frames, restauración automática de Wallpaper Engine y cuadrícula `3×2` con `Hibernar` / `Suspensión Híbrida` |
| **Atajos y Telemetría** | `Super + K` / Clic CPU-RAM | Búsqueda instantánea de atajos y lectura directa de `/proc` y `statvfs` con 0% RAM al cerrar |

---

## Aspectos Destacados de la Arquitectura

- **Instalador TUI (`dialog`) con autodetección de hardware**: identifica GPU (NVIDIA híbrida/dedicada, AMD, Intel o VM), microarquitectura real de CPU (`znver5`, `alderlake`, `skylake`, etc.), extensiones vectoriales y chasis (activa gestos de touchpad en portátiles). Calibra `CFLAGS="-march=native -O3 -pipe -fno-plt"` y `MAKEFLAGS` anti-OOM en `/etc/makepkg.conf.d/`.
- **Central de Updates y Modo Autónomo (`soberano-sysup-rs`)**: unifica el perfil elegido en la instalación (`fast` binario, `aur` parcial o `source` estilo Gentoo), sincroniza Soberano sin `sudo`, ofrece programación (`Manual`, `Auto 2h`, `Diario HH:MM`) y un **Modo Autónomo Headless** opcional que actualiza repositorios oficiales + Soberano sin pedir contraseña continuamente, posponiendo durante juegos, pantalla completa o batería.
- **Wayle Shell + 48 Temas Completos**: 23 paquetes nativos + 25 paquetes en la Tienda GitHub verificados por SHA-256, 26 presets de barra con vista previa Cairo, 48 fuentes oficiales de Arch, 48 cursores duales (`Hyprcursor` + `Xcursor`) y 480 sonidos DSP en `.opus`.
- **Audio PipeWire y Lockscreen Nativos**: `soberano-audiod` (demonio headless, `2,6 MB PSS`, 0 libs GTK) + GUI temática reemplazan `pavucontrol`; `soberano-lock-rs` (`ext-session-lock-v1`, `wgpu`, PAM fail-closed) reemplaza `hyprlock`; `soberano-cleanup-legacy.sh` elimina los paquetes antiguos solo tras validar los reemplazos.
- **Paleta Matugen y Shaders GLSL**: extracción Material Design 3 en tiempo real (`Super + Alt + B`) con respaldo neutro para fondos monocromáticos, sincronización de temas claros (`matugen_light`) y 19 shaders `#version 300 es` (`Super + Alt + S`).

---

## Por qué Rust en lugar de Electron o JavaScript

Los shells basados en JavaScript, GJS o Electron (como AGS, Noctalia o paneles web) mantienen una máquina virtual completa activa en la sesión en todo momento. En Soberano, la barra (Wayle) y las 19 herramientas propias son binarios nativos en Rust comunicándose directamente con Wayland, Hyprland, PipeWire, D-Bus, `/sys` y `/proc`.

### 1. Wayle Shell (`wayle` en Rust)

Wayle es un proyecto upstream — [`wayle-rs/wayle`](https://github.com/wayle-rs/wayle) — adoptado aquí como barra del escritorio; las utilidades de la siguiente sección son de este repositorio.
- **Sin pausas del recolector de basura**: código nativo sin V8/SpiderMonkey evita micro-cortes en monitores de 144Hz–360Hz.
- **Memoria contenida**: la barra completa (notificaciones, OSD, CAVA, clima, audio y red en un solo proceso) se mantiene alrededor de **~56 MB privados (~154 MB PSS)**, frente a 300–800 MB en shells JS/Electron.
- **Protocolos directos**: comunicación directa con `wlr-layer-shell`, `xdg-shell`, PipeWire y D-Bus.

### 2. Utilidades Nativas de Soberano (`tools/` en Rust + GTK4)
- **`soberano-overview-rs` (Super + A)**: Vista general en GTK4 + `wlr-layer-shell`, con miniaturas en vivo vía `ext-image-copy-capture`, arrastre entre espacios de trabajo y retorno automático al soltar fuera de la cuadrícula.
- **`wallpaper-picker-rs` (Super + W)**: Bóveda y motor nativo para fondos estáticos (`awww`), **Steam Workshop (`AppID 431960`) integrada con inicio por Código QR de Steam Mobile**, filtros combinables (`SFW` / `18+` / periodo / resolución / género / exclusión de `.exe`), pestaña **Suscritos** (cuenta + ACF), búsqueda/suscripción directa y pipeline ligero de miniaturas HTTP/2 con liberación por viewport, además de motores animados (`linux-wallpaperengine` / `mpvpaper`) con transición sin parpadeos, overlay de shaders (`v3-hardlink` con `_rt_FullDepthBuffer`), escáner `PKGV`, deduplicación canónica de Workshop, inspector `project.json` y Matugen.
- **`libsoberano_lwe_mouse.so` (`soberano-lwe-mouse-shim`, 125 Hz)**: Biblioteca compartida (`cdylib`) en Rust puro cargada con `LD_PRELOAD` en todo `linux-wallpaperengine` para sincronizar el puntero global de Hyprland vía `.socket.sock` y forzar `eglSwapInterval(display, 0)` (evitando el bloqueo de vblank en NVIDIA Wayland que limitaba monitores 120–240 Hz a ~82,5 fps en paneles de 165 Hz).
- **`display-picker-rs` (Super + M)**: Gestor gráfico de monitores, resoluciones, tasa de refresco (Hz) y escala HiDPI con `gtk4::WindowHandle` acelerado por GPU para arrastre 1:1 sin latencia.
- **`soberano-cockpit-bar-rs` (Preset 18)**: Barra inferior GTK4 `layer-shell` para Cockpit Split Dual-Surface heredando la paleta Matugen desde `~/.config/gtk-4.0/gtk.css`.
- **`soberano-draft-ruler-rs` (Preset 19 — Blueprint Cyanotype)**: Regla vectorial GTK4 `layer-shell` + Cairo superior con escala calibrada en píxeles y cotas CAD vivas de la ventana enfocada vía `.socket.sock`/`.socket2.sock`.
- **`soberano-theme-rs` (Super + Ctrl + B — Motor de Temas, Matugen, Animaciones, Bloqueo y Soberano Studio)**: Motor nativo Rust + GTK4 para los 23 temas oficiales, 25 paquetes de la Tienda (`.tar.zst` SHA-256), 26 barras Wayle, esquemas Matugen (`scheme`), animaciones (`animations`), bloqueo (`lock`) y shaders GLSL ES 300 — cero `jq`; incluye el estudio visual con **4 pestañas** (`Temas`, `Barras · 26`, `Bloqueo · 23` y `Tienda`).
- **`soberano-theme-hud-rs` (Motor Cairo por Tema)**: Binario unificado `--hud <modo>` / `--watch <modo>` para decks vectoriales, sello *Hanko*, línea TTY, cabecera suiza, alas corona y HUDs horológico, sonar, origami, VU PipeWire y bioluminiscente.
- **`soberano-soundd-rs` (Demonio + CLI de Sonido)**: Demonio residente en Rust puro (`0,6 MB` privados / `2,6 MB` RSS, `0` despertares en reposo vía `.socket2.sock` + D-Bus) y CLI integrada (`--play`, `--boot`, `--ctl`, `--menu`).
- **`soberano-power-rs` (Super + G / F2 / Shift + Q — Energía, GameMode y Kill Activo)**: Motor sin dependencias para perfiles (`eco`/`balanced`/`compute`), GameMode con `flock`, helper root endurecido (`/usr/local/libexec/soberano-power-helper`) y cierre forzado de ventana activa (`--kill-active` sin `jq`).
- **`soberano-lock-rs` (Super + L / Ctrl + Alt + L — Pantalla de Bloqueo Nativa)**: Pantalla de bloqueo Rust sobre `ext-session-lock-v1` (wgpu + glyphon) con **23 diseños, materiales, animaciones reactivas a 60 FPS en GPU y audio DSP `.opus` exclusivo por tema** (`lock`/`key`/`error`/`open` vía `pw-play -P` siguiendo el tema de bloqueo, + 9 presets de material de la Tienda: 12 capas WGSL), **paralaje 3D + luz al cursor `wl_pointer`**, halo y barra de carga al teclear, onda PAM y choque carmesí en error — 100% coloreado por Matugen, **desenfoque 32-tap Vogel**, integración automática con **Wallpaper Engine** (`soberano_livewallpaper.state`), selector independiente en `soberano-theme-rs lock`, reloj localizado, Caps Lock en vivo y PAM fail-closed. Reemplaza `hyprlock`.
- **`soberano-audiod-rs` (Super + Alt + O / `soberano-audio` — Gestor de Audio)**: Plano de control nativo PipeWire/WirePlumber con canales y micrófonos virtuales, mezclador por aplicación, perfiles automáticos, escenas TOML, demonio JSON-RPC y GUI GTK4 temática; reemplaza `pavucontrol`.
- **`soberano-keybinds-rs` (Super + K / H / ?)**: HUD interactivo de atajos en Rust + GTK4 + `gtk4-layer-shell` con búsqueda instantánea y pestañas.
- **`soberano-hardware-menu-rs` (Popover CPU/RAM/Disco)**: Popover de telemetría leyendo `/proc` y `statvfs` directamente sin subprocesos.
- **`soberano-wallpaper-watcher-rs` (Auto-Silencio Live Wallpaper)**: Demonio ligero en Rust que monitoriza foco/pantalla completa y audio externo para silenciar/pausar fondos animados sin sondeo de `hyprctl`.
- **`soberano-dashboard-rs` (Dashboard Adaptativo)**: Panel interno Rust + GTK4 que adapta emblema, arquetipo visual, volumen/reproductor y accesos al tema activo.
- **`soberano-cursors-gen-rs` (Compilador de Cursores por Tema)**: Compilador paralelo en Rust (`librsvg` + Cairo + `.hlc`) que genera y aplica los 48 paquetes duales (`Hyprcursor` + `Xcursor`) en milisegundos.
- **`soberano-sysup-rs` (Central de Actualizaciones, Programador, Compilación Nativa y Modo Autónomo)**: Central GTK4 (`layer-shell`, paridad total con los 48 temas + `gio::FileMonitor`) y `--cli` unificando `~/.config/soberano/system.conf` (`fast`/`aur`/`source`), **Solo Soberano** (sin `sudo`), **Actualizar Todo**, programación (`Manual`, `Auto 2h`, `Diario HH:MM`), **Modo Autónomo Headless** opcional (`visudo` sin comodines + protección en juegos/batería + revocación en 1 clic) y retiro seguro de legados.
- **Compilación optimizada en el cliente (`target-cpu=native` + `mold`/`lld` + Anti-OOM)**: Durante `install.sh`, los paquetes y herramientas se ajustan a la CPU real con límite seguro de hilos por RAM.
- **Organización modular de la suite nativa**: El código fuente de las **20 crates en Rust** (**19 binarios** + `soberano-theme-style` + `soberano-lwe-mouse-shim`) vive unificado en `tools/`, con un único `build.sh` y índice completo en [`tools/README.md`](../../tools/README.md). Cero `jq` en tiempo de ejecución.
- **Benchmarks locales reproducibles**: Ejecuta `./bench/run.sh` (o `./bench/run.sh --markdown`) para medir Privado/PSS/RSS reales, CPU%, latencia IPC y tamaños de binarios en tu máquina.

| Métrica | Tecnologías Obsoletas (Noctalia / AGS / Electron) | Arquitectura Soberano (Wayle + Rust Nativo) |
| :--- | :--- | :--- |
| **Lenguaje y Runtime** | JavaScript / GJS / Motor V8 | **Rust (Código Nativo LLVM)** |
| **Uso de Memoria RAM** | 350 MB – 850 MB | **~56 MB privados / ~154 MB PSS** (reducción >55%) |
| **Latencia de Entrada** | Alta (pausas GC y JSON) | **Cero (Determinístico / Frame Pacing 144Hz+)** |
| **Arrastre de Ventana y UI** | Retraso visible del puntero | **Acelerado por GPU (`WindowHandle`)** |
| **Optimización de Hardware** | Genérica (bytecode interpretado) | **Nativa (`-C target-cpu=native`, AVX-512)** |
| **Estabilidad** | Fallos de runtime/`node_modules` | **Memory Safe, sin punteros nulos, binarios estáticos** |

---

## Pila de Componentes

| Componente | Binario | Función Principal |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Gestor de ventanas Wayland configurado 100% en Lua nativo (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `wayle` (`wayle-bin`) | Barra, Centro de Notificaciones, OSD, CAVA, Audio, Red, Clima e Integración Matugen |
| **Vista General** | `soberano-overview-rs` | Cuadrícula de espacios con miniaturas en vivo, arrastre y navegación por teclado (GTK4 + layer-shell) |
| **Motor de Colores** | `matugen` (`matugen-bin`) | Armonización Material Design 3 sincronizando Wayle, Hyprland, Kitty, Fuzzel, Btop y GTK3/4 |
| **Lanzador de Apps** | `fuzzel` | Lanzador Wayland ultraligero en C estilizado por Matugen |
| **Motor de Fondos** | `awww` (`awww-daemon`) | Transiciones fluidas a 144 FPS controladas por Wayle (~2.7 MB RAM) |
| **Terminal y Monitor** | `kitty` + `btop` | Sincronizados en tiempo real mediante plantillas Matugen |
| **Auto-Actualizador** | `soberano-update` | Sincronización continua vía Git + temporizador systemd + `soberano-doctor` (`--fix`/`--report`) |

---

## Flujo del Proyecto (Arquitectura v2.3.2)

Solo **5 procesos** permanecen residentes durante toda la sesión (`Hyprland`, `wayle`, `soberano-soundd-rs`, `soberano-wallpaper-watcher-rs` y `soberano-audiod`). Todo lo demás arranca bajo demanda en binarios nativos Rust y devuelve el 100% de la RAM al cerrarse:

```mermaid
flowchart LR
  subgraph S["01 - Arranque y Sesion Residente"]
    Boot["greetd + start-hyprland"] --> Hypr["Hyprland (Lua Nativo)"]
    Hypr --> Wayle["wayle (Barra, OSD, Notificaciones)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock + D-Bus)"]
    Hypr --> Watch["soberano-wallpaper-watcher-rs (Auto-Silencio)"]
    Hypr --> Audiod["soberano-audiod (Plano PipeWire · 2,6 MB PSS)"]
  end

  subgraph T["02 - Temas, Live Wallpaper y Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["Wayle SCSS, Kitty, Fuzzel, Btop, GTK, Cursores"]
    Theme["soberano-theme-rs (23 Temas, 26 Barras, Tienda 25 SHA-256)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (Cairo)"]
    WP["wallpaper-picker-rs (awww + Steam Workshop QR + LWE 165 fps)"] --> Overlay["Overlay v3-hardlink + PKGV + Shim 125 Hz + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - Utilidades Bajo Demanda (0% RAM en reposo)"]
    Ondemand["lock-rs, audiod-rs, sysup-rs, overview-rs, keybinds-rs, hardware-menu-rs, dashboard-rs, display-picker-rs"] --> Release["Recarga de tema en vivo (inotify) y 0 MB al cerrar"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 acciones literales)"]
  end

  subgraph M["04 - Instalacion Fijada, Autonomo y QA"]
    BootInstall["curl install | bash (TAG + COMMIT_PIN) -> install.sh"] --> SysUpd["soberano-sysup-rs + soberano-sysup-helper (visudo opt-in)"]
    SysUpd --> Builds["Perfiles binary/partial/source + Guardia Juegos/Bateria + QA Arch/CachyOS"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

- **Novedades de `v2.3.2` — Pantalla de Bloqueo Viva a 60 FPS (23 Arquitecturas WGSL + Paralaje `wl_pointer` + Pestaña `Bloqueo · 23` + Wallpaper Engine)**:
  - `soberano-lock-rs` renderiza **23 estructuras/diseños, materiales y animaciones reactivas en GPU a 60 FPS** (una por cada tema nativo + 9 presets de material `24..=32` para la Tienda GitHub), 100% adaptados a Matugen (cero hex fijos) y con desenfoque suave **32-tap Vogel disk**.
  - **Reactividad total en GPU (`[motion]`)**: **12 capas WGSL dedicadas** cubriendo los 23 temas (esporas + cáusticas, pétalas 3D, cortinas Aurora + EQ 9 bandas, lluvia neón, fósforo CRT + VU/carretes, vórtice espiral, brasas + sello rotativo, corona solar, vidrio líquido, luciérnagas, niebla seda, horizonte láser y radar con blips), **paralaje 3D + foco al cursor `wl_pointer`**, transición de entrada de `520 ms`, halo + barra de carga al teclear, barrido PAM y choque carmesí al fallar.
  - **Pestaña `Bloqueo · 23` en Soberano Studio (`soberano-theme-rs lock`)**: elige un tema independiente para el bloqueo (o `Auto · Seguir Escritorio`), con **23 miniaturas vectoriales Cairo 1:1**, controles (`GPU: ON/OFF`, `60/30 FPS`, `Fondo: Auto/Imagen/Color`, **`Sonido: ON/OFF`**), botón `Probar ahora` y edición quirúrgica preservando `[auth]`.
  - **Audio DSP nativo por tema (`[audio]`)**: `lock.opus`, **`key.opus` al escribir la contraseña** (23 timbres táctiles únicos con debounce `38 ms`), `error.opus` y `open.opus` vía `pw-play -P`.
  - **Integración automática con Wallpaper Engine (`soberano_livewallpaper.state`)**: reproduce el video activo en bucle con `ffmpeg` o el fotograma real capturado para escenas 3D/Web armonizado con Matugen.

### Novedades de `v2.3.1`
- **Modo Autónomo Headless opcional (`soberano-sysup-rs` + `soberano-sysup-helper`)**: desactivado por defecto; con 1 contraseña instala helper root, regla `visudo` sin comodines (3 acciones literales) y `soberano-sysup-auto.timer`, posponiendo en juegos/pantalla completa/batería, sin `--overwrite`, sin reinicios automáticos y revocable en 1 clic.
- **Acceso directo a Updates y hot-reload real en paneles GTK4**: clic izquierdo en barra abre `soberano-sysup-rs`, y todos los paneles persistentes (`soberano-audiod-rs`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) recargan tema y modo claro/oscuro en vivo vía inotify. Validado en VMs limpias **Arch Linux (`24/24 PASS`)** y **CachyOS (`26/26 PASS`)**.

### Novedades de `v2.3.0` → `v2.1.4`
- **`v2.3.0`**: `soberano-lock-rs` (`ext-session-lock-v1`), `soberano-audiod` (`2,6 MB PSS`) + `soberano-audiod-rs`, `soberano-sysup-rs`, retiro seguro `soberano-cleanup-legacy.sh` y `eglSwapInterval(0)` clavando `165 swaps/s` en paneles `165 Hz`.
- **`v2.2.3`**: Pestaña **Steam Workshop** con Código QR, filtros `SFW`/`18+`/resolución, caché HTTP/2 1-round-trip y liberación de texturas por viewport.
- **`v2.2.2` – `v2.2.0`**: Hibernación S4 multi-hardware (Limine, GRUB, systemd-boot, Btrfs, ZRAM, swapfile adaptativo, protección disco lleno y blindagem NVIDIA `595+`/`620+`), latencia mínima de entrada (`immediate = true`, PipeWire `256` frames) y restauración blindada `--live-restore` tras GameMode.
- **`v2.1.9` – `v2.1.4`**: Emblemas SVG propios en los 48 temas, integración GTK3/Nemo, `store upgrade` con SHA-256, 26 vistas previas Cairo de barras, 20 arquitecturas Onda 2 (7 temas claros + 6 universos Valve + 7 analógicos/CRT), HUDs en `Layer::Bottom` y eliminación completa de `jq` en tiempo de ejecución.

---

## Cómo Instalar

### 1. Instalación Rápida (1 comando — Arch Linux y CachyOS)
Funciona directamente desde el TTY en `bash`, `zsh`, `fish` (shell predeterminado en CachyOS) y `sh`. El bootstrap verifica la etiqueta y el commit publicado en GitHub antes de lanzar `install.sh` (TUI interactiva `dialog`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

Para revisar el diagnóstico de hardware sin modificar paquetes ni archivos (`--dry-run`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> El instalador respeta los proveedores ya instalados mediante `pacman -T` (`jack2` en CachyOS, `rustup`, `NVIDIA-MODULE`), evitando conflictos bajo `--noconfirm`.

### 2. Instalación Manual vía Git
Si prefieres clonar manualmente (`sudo pacman -S --needed git base-devel`):

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # simulación segura (dry-run)
./install.sh          # instalación definitiva
```

### 3. QA Automatizado en VM Limpia (Arch + CachyOS)
El repositorio incluye un arnés KVM desechable (`tools/qa-vm.sh`) que valida invariantes estáticas, instalación limpia, sesión real `greetd` → `start-hyprland` → Wayle, los 23 temas (0 errores GLSL) y Matugen en **Arch Linux puro** y **CachyOS real**:

```bash
./tools/qa-vm.sh --static-only        # validaciones estáticas locales (sin VM)
./tools/qa-vm.sh --distro arch        # VM desechable Arch Linux puro
./tools/qa-vm.sh --distro cachyos     # VM desechable CachyOS real
./tools/qa-vm.sh --distro both        # suite completa en ambas distros
```

---

## Central de Actualizaciones y Modo Autónomo

**Soberano Update** (`Super + Alt + U`, clic izquierdo en el botón de updates de la barra o `Soberano Update` en Fuzzel) reúne las actualizaciones del sistema y del proyecto en un panel GTK4 (`soberano-sysup-rs`):

- **Perfiles unificados (`~/.config/soberano/system.conf`)**: respeta el perfil elegido (`fast` binarios portables, `aur` compilación parcial o `source` estilo Gentoo con `makepkg -march=native`).
- **Solo Soberano (sin `sudo`) vs Actualizar Todo**: sincroniza solo Soberano sin contraseña o ejecuta el ciclo completo (Arch/CachyOS + AUR + Soberano).
- **Programación configurable**: **Manual**, **Auto (2h)** (`soberano-autoupdate.timer`) o **Diario a `HH:MM`**, siempre sin contraseña para Soberano y con aviso discreto de updates Arch/AUR.
- **Modo Autónomo Headless (opcional, 1× contraseña)**: instala `/usr/local/libexec/soberano-sysup-helper`, regla `/etc/sudoers.d/50-soberano-sysup` sin comodines (`visudo -cf`) y `soberano-sysup-auto.timer`, posponiendo en juegos/pantalla completa/batería, sin reinicios automáticos y revocable en 1 clic.
- **Terminal manual**:
  ```bash
  soberano-update              # actualiza solo el proyecto Soberano (sin sudo)
  soberano-sysup --cli         # menú interactivo completo en TTY
  soberano-sysup --auto-status # consulta el estado del modo autónomo
  ```

### Garantías de actualización

- **Migraciones versionadas** (`migrations/NNNN-*.sh`): se ejecutan una vez por equipo en orden mediante `soberano-migrate` (`--list`, `--dry-run`, `--retry ID`).
- **Ediciones locales protegidas**: copia de seguridad en `~/.local/state/soberano/backups/<fecha>/` incluyendo todos los `user_*.lua` ignorados por Git.
- **Verificación de Hyprland**: tras recargar, valida `hyprctl configerrors` y notifica rollback si hubiera error.
- **Auto-actualización del updater**: si `soberano-update.sh` cambia en el pull, se relanza con `--resume` en el mismo ciclo.

---

## Atajos de Teclado Principales

| Atajo | Acción |
| :--- | :--- |
| `Super + Enter` | Abrir Terminal Kitty |
| `Super + Q` | Cerrar Ventana Enfocada |
| `Super + Shift + Q` | Forzar Cierre del Proceso Activo (`KillActiveProcess`) |
| `Super + D` | Lanzador de Aplicaciones (Fuzzel) |
| `Super + Espacio` | Alternar Ventana Flotante / Tiling |
| `Super + Shift + S` / `Print` | **Captura de Región con Swappy** *(Ideal para teclados 60% y edición con flechas/desenfoque)* |
| `Super + Print` | Captura de Pantalla Completa con Swappy |
| `Super + Shift + Print` | Copia Instantánea de Área al Portapapeles |
| `Super + A` | Vista General de Espacios (miniaturas en vivo y arrastre) |
| `Super + Tab` | Siguiente Espacio Ocupado |
| `Alt + Tab` | Alternar entre Ventanas Abiertas |
| `Super + W` | Galería de Fondos GTK4 y Steam Workshop |
| `Super + Shift + W` | Selector de Fondos Animados (Wallpaper Engine + Matugen) |
| `Super + Alt + W` | Fondo Aleatorio con Transición + Matugen |
| `Super + Ctrl + B` | Soberano Studio (`soberano-theme-rs` — 23 temas, 26 barras, Bloqueo y Tienda) |
| `Super + Alt + M` | Control de Sonidos del Sistema |
| `Super + Alt + O` | Gestor de Audio PipeWire (`soberano-audio`) |
| `Super + Alt + U` | Central de Actualizaciones (`soberano-sysup-rs`) |
| `Super + Alt + B` | Selector de Esquemas Material You |
| `Super + Alt + S` | Alternar Shaders GLSL de Pantalla |
| `Super + Alt + A` | Selector de Perfiles de Animación |
| `Super + V` | Historial del Portapapeles (`cliphist` + `fuzzel`) |
| `Super + G` / `Super + F1` | GameMode Competitivo |
| `Super + Shift + P` / `Super + F2` | Menú de Perfiles de Energía (Eco, Balanceado, Cómputo, Game) |
| `Super + Shift + E` | Alternar Modo Eco Rápido |
| `Super + M` | Gestor de Monitores, Resolución y Hz |
| `Super + H` / `Super + K` / `Super + ?` | HUD Visual de Atajos |
| `Super + S` / `Super + Ctrl + S` | Mostrar / Enviar Ventana al Scratchpad |
| `Super + C` / `E` / `B` | Calculadora / Gestor de Archivos / Navegador |
| `Super + L` | Bloquear Sesión (`soberano-lock-rs`) |

### Personalizar Atajos

- **`config/hypr/config/binds.lua`**: atajos principales (`hl.bind(...)`) y modificador `mainMod`.
- **Overrides a prueba de actualizaciones (`user_binds.lua`, `user_variables.lua`, `user_rules.lua`)**: ignorados por Git y cargados tras los predeterminados.
- **`config/hypr/config/variables.lua`** e **`inputs.lua`**: apps predeterminadas, distribución de teclado (`kb_layout`), ratón y gestos.
- **`tools/soberano-keybinds-rs`**: catálogo del HUD visual en `tools/soberano-keybinds-rs/src/main.rs`.

---

## Perfiles de Energía (CPU + GPU)

El motor `scripts/soberano-power-profile.sh` (delegado a `scripts/soberano-power-rs`, cero dependencias) resuelve el perfil según el hardware real, ajustando gobernadores por driver (`amd-pstate-epp`/`intel_pstate` vs `acpi-cpufreq` con `schedutil`) y límites por núcleo (`cpuinfo_min_freq`/`cpuinfo_max_freq`, seguro en CPUs híbridas Intel P+E), con bloqueo `flock` y helper root `/usr/local/libexec/soberano-power-helper` validado por `visudo`.

```bash
soberano-power-profile.sh --menu          # fuzzel (Super + F2 / Super + Shift + P)
soberano-power-profile.sh --eco           # mínimo por núcleo + GPU fresca
soberano-power-profile.sh --balanced      # frecuencias dinámicas + GPU auto
soberano-power-profile.sh --compute       # máximo por núcleo + GPU desbloqueada
soberano-power-profile.sh --toggle-eco    # Super + Shift + E
soberano-power-profile.sh --status
soberano-power-profile.sh --probe         # volcado de hardware (driver, EPP, PL GPU)
soberano-power-profile.sh --dry-run       # muestra cada escritura sysfs sin aplicar
```

| Driver | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (piso estático) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## Estructura del Proyecto

```text
soberano/
├── assets/screenshots/     # Capturas reales del escritorio, overview y herramientas
├── bench/run.sh            # Benchmark local reproducible (PSS/RSS/Privado + latencia IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Traducciones oficiales del README (8 idiomas)
├── scripts/                # 19 binarios nativos Rust, shim LWE 125 Hz y shims de compatibilidad
├── tools/                  # 20 crates Rust (19 binarios + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Migraciones versionadas e idempotentes (0001–0006)
├── sounds/themes/          # 23 paquetes × 10+ eventos (.opus 48 kHz mono, loudnorm)
├── wallpapers/             # Colección curada de fondos dinámicos (.webp)
└── install.sh              # Instalador TUI con autodetección de hardware
```

---

## Licencia

El código de este repositorio está bajo licencia **MIT** — úsalo, modifícalo y redistribúyelo, incluso comercialmente, conservando el aviso de derechos de autor. Texto completo en [`LICENSE`](../../LICENSE).

Las imágenes en `wallpapers/` pertenecen a sus respectivos autores y no están cubiertas por la licencia MIT.

---

<p align="center">
  <b>Soberano</b> • Escritorio Wayland en Rust para Arch Linux &amp; CachyOS
</p>
