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
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Escritorio Soberano: Hyprland, barra soberano-bar-rs y Matugen" width="100%">
</p>

Un **ecosistema Wayland propio en Rust** ligero, modular y de altísimo rendimiento para **Arch Linux** y **CachyOS**, construido sobre **Hyprland (Lua Nativo)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 GPU FDs)**, **Matugen (Material Design 3)**, **awww** y **28 binarios nativos de Soberano en Rust (27 base + Soberano Steam opcional) + 1 shim `.so`** (0% Python, 0 `jq` en tiempo de ejecución). Hoy Soberano ofrece herramienta propia para cada capa del escritorio — retirando **13+ paquetes de terceros** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) con reducción de consumo demostrada (`-87%` a `-92%` PSS en Shell con `0 GPU FDs`, `-49,4%` RAM de sesión, `-95,7%` RAM en Polkit, `-73%` PSS en HUDs, `0 MB` en reposo en 21 herramientas bajo demanda).

---

## Galería Visual y Presets

**Soberano** cuenta con un motor de temas responsivo integrado con Material Design 3. Al cambiar de tema, todos los componentes del sistema (barra soberano-bar-rs, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, el cursor dual y el paquete de sonidos de interacción) se adaptan en armonía en cuestión de milisegundos.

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
> Cambia con **`Super + Ctrl + B`** o **`soberano-theme`** en la terminal (estudio nativo GTK4 a pantalla completa `soberano-theme-rs`, **7 pestañas**: **Temas**, **Barras · 26**, **Menu · 20** (20 diseños y 11 materiales), **Bloqueo · 23** (23 siluetas GPU distintas + **Activar en Login**), **+ Herramientas · 12** (**120 diseños estructurales y 9 materiales** para las 12 herramientas), **Steam · 8** (opt-in en 1 clic) y **Tienda · GitHub**). Cada tema aplica fondo de pantalla, geometría de barra (26 presets + bordes propios), tipografía sincronizada en barra/GTK4/Launcher/HUD/Kitty, dashboard y esquema Matugen, shaders GLSL 300 es adaptativos, curva de animación, cursor vectorial (`Hyprcursor` + `Xcursor`), emblema SVG y un paquete de 10 sonidos DSP en Opus — todo de una sola vez, sin Python residente.

### Sonido interactivo por tema

Cada paquete incluye su propio conjunto de 10 sonidos sintetizados — no es la misma muestra transpuesta, sino otro instrumento. Una campana de templo, una onda cuadrada distorsionada y un pad lento se diferencian por sus parciales armónicos y su envolvente, no solo por el tono.

| Evento | Se dispara al |
| :--- | :--- |
| `theme` | cambiar de paquete |
| `open` / `close` | abrir / cerrar ventana |
| `workspace` | cambiar de espacio de trabajo |
| `notify` | notificación de soberano-bar-rs |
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

| Soberano Welcome (`soberano-welcome-rs` · Tour Beastie) | Soberano Welcome — Mapa de Arquitectura de Carpetas |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · Iconos GIO) | Studio `+ Herramientas · 12` Pantalla Completa (120 Layouts + 9 Materiales) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Bloqueo · 23` Pantalla Completa (23 Siluetas GPU Distintas) | Soberano Welcome — Modo Claro y Transparencia |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-claro.webp" width="100%"> |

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

| HUD de Atajos (`soberano-keybinds-rs`) | Vista General (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| Lanzador Bandeja Start (`soberano-launcher-rs` · 20 diseños) | Lanzador Split-Inspector (`soberano-launcher-rs` · 11 materiales) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Lanzador Cuadrícula GNOME (`soberano-launcher-rs`) | Pantalla de Inicio de Sesión `greetd` (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Guía Rápida de Demostración (para explorar o grabar video)

| Función | Cómo abrir | Qué mostrar |
| :--- | :--- | :--- |
| **48 Temas + 26 Barras + 20 Menús + Bloqueo + Tienda** | `Super + Ctrl + B` | 6 pestañas en Studio; **`Menu · 20`** cambia el diseño y material del lanzador en vivo, y **`Bloqueo · 23`** elige tema propio o activa `soberano-greeter` en el login |
| **Lanzador Nativo (20 Diseños + 11 Materiales)** | `Super + D` / `V` / `C` | Búsqueda fuzzy + frecency, acciones `>`, **Portapapeles visual**, **Calculadora científica** (`DEC`/`HEX`/`BIN`), ventanas y `--dmenu` — retira `fuzzel` + `gnome-calculator` |
| **Captura, Editor Cairo y Lupa 11×11** | `Print` / `Super + Shift + S` / `P` | Captura congelada `zwlr-screencopy`, editor vectorial Cairo, pin flotante y cuentagotas `11×11` — retira `grim`, `slurp`, `swappy` y `hyprpicker` |
| **Overlay de Sesión, Polkit y Alt+Tab** | `Super + X` / `Alt + Tab` | Overlay S4/energía (`soberano-session-rs`), Alt+Tab visual (`soberano-switcher`) y agente Polkit headless de `1,09 MB PSS` (`-95,7%` RAM vs `hyprpolkitagent`) |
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
- **Soberano Native Shell (`soberano-bar-rs`) + 48 Temas Completos**: shell Wayland en Rust puro (`13,8–22,4 MB PSS`, `0 GTK4 / 0 GPU FDs`, `-87%` a `-92%` RAM frente a `wayle-bin`, cambio de tema en `~328 ms`) con 23 paquetes nativos + 25 paquetes en la Tienda GitHub verificados por SHA-256, 26 presets de barra con vista previa Cairo, 48 fuentes oficiales de Arch, 48 cursores duales (`Hyprcursor` + `Xcursor`) y 480 sonidos DSP en `.opus`.
- **Audio PipeWire (`soberano-audiod`) y Lockscreen (`soberano-lock-rs`) Nativos**: `soberano-audiod` (`2,1–2,6 MB PSS`, 0 libs GTK, 10 layouts + 9 materiales en la GUI, respeta opt-out en actualizaciones, apagado seguro con `core.sync()`, tolerancia a sufijos USB `.99`/`.2` y `audio.rate`) reemplaza `pavucontrol`; `soberano-lock-rs` (23 siluetas GPU distintas + 25 mapeos de Tienda) reemplaza `hyprlock`.
- **Soberano Files (`soberano-files-rs`) y Tour Welcome (`soberano-welcome-rs`)**: Gestor de archivos nativo GTK4 (`Super + E` e `inode/directory`, pestañas, panel doble `F3`, vista rápida, iconos GIO a color, 10 layouts + 9 materiales) reemplaza `nemo`; tour interactivo de 9 páginas con Beastie explicando arquitectura de carpetas, herramientas, transparencia (dev individual, terceros y futura licencia empresarial solo CNPJ) y casilla persistente de inicio automático.
- **Paleta Matugen y Shaders GLSL**: extracción Material Design 3 en tiempo real (`Super + Alt + B`) con respaldo neutro para fondos monocromáticos, sincronización de temas claros (`matugen_light`) y 19 shaders `#version 300 es` (`Super + Alt + S`).

---

## Por qué Rust en lugar de Electron o JavaScript

Los shells basados en JavaScript, GJS, Electron, Qt/QML o incluso barras GTK4 con GPU mantienen runtimes completos activos en la sesión todo el momento. En Soberano, toda la barra/shell (`soberano-bar-rs`) y los **26 binarios nativos propios** (+ 1 shim `cdylib`, 25 crates) hablan directamente con Wayland, Hyprland, PipeWire, D-Bus, `greetd`, `/sys` y `/proc` — reduciendo toda la sesión base de 6 procesos de **`296,3 MB` a `149,8 MB PSS` (`-49,4%`)** (`25,4 MB PSS` sumando los 4 demonios Soberano con `0 GPU FDs`), mientras **18 herramientas bajo demanda permanecen en `0,0 MB` en reposo**.

### 1. Soberano Native Shell (`soberano-bar-rs` en Rust puro)

Reemplazó al upstream `wayle-bin` (Rust/GTK4, `173,8 MB PSS`, `23 GPU FDs`) por nuestro propio shell Wayland en Rust puro (`tools/soberano-bar-rs`), construido directamente sobre `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus headless:
- **Cero GTK4, cero GPU FDs**: elimina por completo el contexto permanente Vulkan/EGL/GL (`23 → 0 GPU FDs`) y recorta la RAM de la barra en **`-87,1%` activo / `-92,1%` en reposo** (`173,8 MB → 13,8–22,4 MB PSS`), con reducción automática de `SlotPool` y `malloc_trim(0)`.
- **Paridad completa de 48 temas y 26 presets**: lee `~/.config/wayle/config.toml` y `_external_theme.scss` directamente, renderiza los 23 ADN visuales nativos + raíles horizontales/verticales, recarga en vivo vía `inotify` en `<5 ms` sin reiniciar y acelera el cambio completo de tema de `>3,5 s` a **`~328 ms`**.
- **Servicios completos de shell**: servidor `org.freedesktop.Notifications` integrado (toasts + historial + DND), bandeja `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` con profundidad 2 (submenús, menús de clic izquierdo Ayatana y foco de ventanas entre workspaces en Hyprland), controles MPRIS2, OSD flotante, tooltips limitados y un **backdrop de clic-fuera de 4 bytes vía `wp_viewporter`** que cierra al instante cualquier popup abierto.

### 2. Utilidades Nativas de Soberano (`tools/` en Rust + GTK4)
- **`soberano-overview-rs` (Super + A)**: Vista general en GTK4 + `wlr-layer-shell`, con miniaturas en vivo vía `ext-image-copy-capture`, arrastre entre espacios de trabajo y retorno automático al soltar fuera de la cuadrícula.
- **`wallpaper-picker-rs` (Super + W)**: Bóveda y motor nativo para fondos estáticos (`awww`), **Steam Workshop (`AppID 431960`) integrada con inicio por Código QR de Steam Mobile**, filtros combinables (`SFW` / `18+` / periodo / resolución / género / exclusión de `.exe`), pestaña **Suscritos** (cuenta + ACF), búsqueda/suscripción directa y pipeline ligero de miniaturas HTTP/2 con liberación por viewport, además de motores animados (`linux-wallpaperengine` / `mpvpaper`) con transición sin parpadeos, overlay de shaders (`v3-hardlink` con `_rt_FullDepthBuffer`), escáner `PKGV`, deduplicación canónica de Workshop, inspector `project.json` y Matugen.
- **`libsoberano_lwe_mouse.so` (`soberano-lwe-mouse-shim`, 125 Hz)**: Biblioteca compartida (`cdylib`) en Rust puro cargada con `LD_PRELOAD` en todo `linux-wallpaperengine` para sincronizar el puntero global de Hyprland vía `.socket.sock` y forzar `eglSwapInterval(display, 0)` (evitando el bloqueo de vblank en NVIDIA Wayland que limitaba monitores 120–240 Hz a ~82,5 fps en paneles de 165 Hz).
- **`display-picker-rs` (Super + M)**: Gestor gráfico de monitores, resoluciones, tasa de refresco (Hz) y escala HiDPI con `gtk4::WindowHandle` acelerado por GPU para arrastre 1:1 sin latencia.
- **`soberano-cockpit-bar-rs` (Preset 18)**: Barra inferior GTK4 `layer-shell` para Cockpit Split Dual-Surface heredando la paleta Matugen desde `~/.config/gtk-4.0/gtk.css`.
- **`soberano-draft-ruler-rs` (Preset 19 — Blueprint Cyanotype)**: Regla vectorial GTK4 `layer-shell` + Cairo superior con escala calibrada en píxeles y cotas CAD vivas de la ventana enfocada vía `.socket.sock`/`.socket2.sock`.
- **`soberano-theme-rs` (Super + Ctrl + B — Motor de Temas, Matugen, Animaciones, Menú, Bloqueo y Soberano Studio)**: Motor nativo Rust + GTK4 para los 23 temas oficiales, 25 paquetes de la Tienda (`.tar.zst` SHA-256), 26 presets de barra, 20 layouts + 11 materiales del lanzador (`menu`), esquemas Matugen (`scheme`), animaciones (`animations`), bloqueo (`lock`) y shaders GLSL ES 300 — cero `jq`; incluye **Soberano Studio** con **6 pestañas** (`Temas`, `Barras · 26`, **`Menu · 20`** con 20 miniaturas Cairo en vivo, `Bloqueo · 23` con `Probar ahora` y **`Activar en Login`**, y `Tienda`).
- **`soberano-theme-hud-rs` (Motor Cairo por Tema)**: Binario unificado `--hud <modo>` / `--watch <modo>` para decks vectoriales, sello *Hanko*, línea TTY, cabecera suiza, alas corona y HUDs horológico, sonar, origami, VU PipeWire y bioluminiscente.
- **`soberano-soundd-rs` (Demonio + CLI de Sonido)**: Demonio residente en Rust puro (`0,6 MB` privados / `2,6 MB` RSS, `0` despertares en reposo vía `.socket2.sock` + D-Bus) y CLI integrada (`--play`, `--boot`, `--ctl`, `--menu`).
- **`soberano-power-rs` (Super + G / F2 / Shift + Q — Energía, GameMode y Kill Activo)**: Motor sin dependencias para perfiles (`eco`/`balanced`/`compute`), GameMode con `flock`, helper root endurecido (`/usr/local/libexec/soberano-power-helper`) y cierre forzado de ventana activa (`--kill-active` sin `jq`).
- **`soberano-lock-rs` (Super + L / Ctrl + Alt + L — Pantalla de Bloqueo Nativa)**: Pantalla de bloqueo Rust sobre `ext-session-lock-v1` (wgpu + glyphon) con **23 diseños, materiales, animaciones reactivas a 60 FPS en GPU y audio DSP `.opus` exclusivo por tema** (`lock`/`key`/`error`/`open` vía `pw-play -P` siguiendo el tema de bloqueo, + 9 presets de material de la Tienda: 12 capas WGSL), **paralaje 3D + luz al cursor `wl_pointer`**, halo y barra de carga al teclear, onda PAM y choque carmesí en error — 100% coloreado por Matugen, **desenfoque 32-tap Vogel**, integración automática con **Wallpaper Engine** (`soberano_livewallpaper.state`), selector independiente en `soberano-theme-rs lock`, reloj localizado, Caps Lock en vivo y PAM fail-closed. Reemplaza `hyprlock`.
- **`soberano-audiod-rs` (Super + Alt + O / `soberano-audio` — Gestor de Audio)**: Plano de control nativo PipeWire/WirePlumber con canales y micrófonos virtuales (`soberano.channel.*`, `soberano.mic.*` con mezcla), mezclador por aplicación (reglas con prioridad, override persistente y último canal opt-in), perfiles automáticos por sink/source predeterminado, escenas TOML, demonio JSON-RPC y GUI GTK4 temática; reemplaza `pavucontrol` y alimenta la superficie de audio del cockpit/soberano-bar-rs.
- **`soberano-keybinds-rs` (Super + K / H / ?)**: HUD interactivo de atajos en Rust + GTK4 + `gtk4-layer-shell` con búsqueda instantánea y pestañas.
- **`soberano-hardware-menu-rs` (Popover CPU/RAM/Disco)**: Popover de telemetría leyendo `/proc` y `statvfs` directamente sin subprocesos.
- **`soberano-wallpaper-watcher-rs` (Auto-Silencio Live Wallpaper)**: Demonio ligero en Rust que monitoriza foco/pantalla completa y audio externo para silenciar/pausar fondos animados sin sondeo de `hyprctl`.
- **`soberano-dashboard-rs` (Dashboard Adaptativo)**: Panel interno Rust + GTK4 que adapta emblema, arquetipo visual, volumen/reproductor y accesos al tema activo.
- **`soberano-cursors-gen-rs` (Compilador de Cursores por Tema)**: Compilador paralelo en Rust (`librsvg` + Cairo + `.hlc`) que genera y aplica los 48 paquetes duales (`Hyprcursor` + `Xcursor`) en milisegundos.
- **`soberano-sysup-rs` (Central de Actualizaciones, Programador, Compilación Nativa y Modo Autónomo)**: Central GTK4 (`layer-shell`, paridad total con los 48 temas + `gio::FileMonitor`) y `--cli` unificando `~/.config/soberano/system.conf` (`fast`/`aur`/`source`), **Solo Soberano** (sin `sudo`), **Actualizar Todo**, programación (`Manual`, `Auto 2h`, `Diario HH:MM`), **Modo Autónomo Headless** opcional (`visudo` sin comodines + protección en juegos/batería + revocación en 1 clic) y retiro seguro de legados.
- **Compilación optimizada en el cliente (`target-cpu=native` + `mold`/`lld` + Anti-OOM)**: Durante `install.sh`, los paquetes y herramientas se ajustan a la CPU real con límite seguro de hilos por RAM.
- **Organización modular de la suite nativa**: El código fuente de las **25 crates en Rust** (**26 binarios** + biblioteca interna `soberano-theme-style` + `cdylib` shim `libsoberano_lwe_mouse.so`, sumando **`32,89 MiB`** con LTO + strip, 0% Python, cero `jq` en runtime) vive unificado en `tools/`, con un único `build.sh` y índice completo en [`tools/README.md`](../../tools/README.md). Cero `jq` en tiempo de ejecución.
- **Benchmarks locales reproducibles**: Ejecuta `./bench/run.sh` (o `./bench/run.sh --markdown`) para medir Privado/PSS/RSS reales, CPU%, latencia IPC y tamaños de binarios en tu máquina.

### Prueba Real de Reducción de Consumo (Medido `2026-12-22`)

Medido en vivo vía `/proc/<pid>/smaps_rollup` en `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, IPC mediano de Hyprland **`0,01 ms`** (`0,01–0,06 ms`):
- **Sesión residente completa (6 procesos):** **`149,8 MB PSS`** (`134,4 MB` Privado, `210,7 MB` RSS — **`-49,4%`** frente a `296,3 MB` de v2.4.5) — `Hyprland` `124,2 MB`, `soberano-bar-rs` `22,4 MB` activo (`13,8 MB` en reposo, `0 GPU FDs`), `awww-daemon` `0,3 MB`, `soberano-soundd-rs` `0,5 MB`, `soberano-audiod` `2,1 MB` y `soberano-polkitd` `0,4 MB` (`1,09 MB` pico). Las **18 herramientas bajo demanda siguen en `0,0 MB` en reposo**.

| Función | Antes (Legado de terceros) | Hoy (Ecosistema Rust Soberano) | Ganancia medida |
| :--- | :--- | :--- | ---: |
| **Shell / Barra de Escritorio** | `wayle` (`wayle-bin` GTK4 · **173,8 MB PSS**, **23 GPU FDs**) | `soberano-bar-rs` (Rust puro `wl_shm` + Cairo · **13,8–22,4 MB PSS**, **0 GPU FDs**) | **`-87,1%` a `-92,1%` PSS · `0` GPU** |
| **Agente Polkit** | `hyprpolkitagent` (Qt6/QML · **25,1 MB** TotalPss) | `soberano-polkitd` (GIO headless · **0,4–1,09 MB PSS**, 0 Qt/GTK) | **`-95,7%` RAM (`23×`)** |
| **HUDs de Tema (3×)** | GTK4 Vulkan/GL con contexto GPU permanente | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D) | **`-73%` PSS · `0` GPU** |
| **Lanzador + Calc + Clip** | `fuzzel` + `gnome-calculator` (**11,67 MiB** + libadwaita) | `soberano-launcher-rs` (**884 KB** · 20 diseños + 11 materiales) | **`-93%` disco · `0 MB` idle** |
| **Captura + Editor + Lupa** | `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 KB** · lupa 11×11 + Cairo) | **`4→1` bin · `0 MB` idle** |
| **Audio PipeWire** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,1–2,6 MB PSS**, 0 GTK) + GUI bajo demanda | **`0` GTK · `0 MB` GUI** |
| **Overview y Alt+Tab** | `quickshell` (**6,20 MiB** + Qt6/QML residente) | `soberano-overview-rs` + `soberano-switcher` (**848 KB**) | **`0` Qt6 · `0 MB` idle** |
| **Login y Bloqueo** | `sddm` (**5,35 MiB** + Qt6/Xorg) + `hyprlock` (**0,86 MiB**) | `soberano-lock-rs` + `soberano-greeter` (motor único 60 FPS) | **`0` Xorg · `0 MB` pos-login** |

---

## Pila de Componentes

| Componente | Binario | Función Principal |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Gestor de ventanas Wayland configurado 100% en Lua nativo (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `soberano-bar-rs` | Shell/Barra Wayland en Rust puro (`0 GTK4 / 0 GPU FDs`, `13,8–22,4 MB PSS`), Notificaciones, Bandeja SNI+DBusMenu, Popups, OSD y Matugen (retira `wayle-bin`) |
| **Vista General** | `soberano-overview-rs` | Cuadrícula de espacios con miniaturas en vivo, arrastre y navegación por teclado (GTK4 + layer-shell) |
| **Motor de Colores** | `matugen` (`matugen-bin`) | Armonización Material Design 3 sincronizando soberano-bar-rs, Hyprland, Kitty, Fuzzel, Btop y GTK3/4 |
| **Lanzador / Calc / Clip** | `soberano-launcher-rs` | 20 diseños + 11 materiales, portapapeles visual, calculadora y `--dmenu` (retira `fuzzel` + `gnome-calculator`) |
| **Captura / Polkit / Sesión** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Editor Cairo + lupa 11×11, Polkit `1,09 MB PSS` (`-95,7%`) y overlay S4 |
| **Login y Bloqueo** | `soberano-lock-rs` / `soberano-greeter` | Motor 60 FPS WGSL para `ext-session-lock-v1` y `greetd` (retira `hyprlock` + `sddm`) |
| **Motor de Fondos** | `awww` (`awww-daemon`) | Transiciones fluidas a 144 FPS controladas por soberano-bar-rs (~2.7 MB RAM) |
| **Terminal y Monitor** | `kitty` + `btop` | Sincronizados en tiempo real mediante plantillas Matugen |
| **Auto-Actualizador** | `soberano-update` | Sincronización continua vía Git + temporizador systemd + `soberano-doctor` (`--fix`/`--report`) |

---

## Flujo del Proyecto (Ecosistema Rust Propio)

Solo **6 procesos base** permanecen residentes durante toda la sesión (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` y `soberano-polkitd` — **`149,8 MB PSS`** totales, **`-49,4%`** frente a `v2.4.5`, con los 4 demonios Soberano en **`0 GPU FDs`**). Las **18 herramientas interactivas** arrancan bajo demanda y devuelven el 100% de la RAM (`0,0 MB` en reposo):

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

- **Novedades de `v2.3.2` — Pantalla de Bloqueo Viva a 60 FPS (23 Arquitecturas WGSL + Paralaje `wl_pointer` + Pestaña `Bloqueo · 23` + Wallpaper Engine)**:
  - `soberano-lock-rs` renderiza **23 estructuras/diseños, materiales y animaciones reactivas en GPU a 60 FPS** (una por cada tema nativo + 9 presets de material `24..=32` para la Tienda GitHub), 100% adaptados a Matugen (cero hex fijos) y con desenfoque suave **32-tap Vogel disk**.
  - **Reactividad total en GPU (`[motion]`)**: **12 capas WGSL dedicadas** cubriendo los 23 temas (esporas + cáusticas, pétalas 3D, cortinas Aurora + EQ 9 bandas, lluvia neón, fósforo CRT + VU/carretes, vórtice espiral, brasas + sello rotativo, corona solar, vidrio líquido, luciérnagas, niebla seda, horizonte láser y radar con blips), **paralaje 3D + foco al cursor `wl_pointer`**, transición de entrada de `520 ms`, halo + barra de carga al teclear, barrido PAM y choque carmesí al fallar.
  - **Pestaña `Bloqueo · 23` en Soberano Studio (`soberano-theme-rs lock`)**: elige un tema independiente para el bloqueo (o `Auto · Seguir Escritorio`), con **23 miniaturas vectoriales Cairo 1:1**, controles (`GPU: ON/OFF`, `60/30 FPS`, `Fondo: Auto/Imagen/Color`, **`Sonido: ON/OFF`**), botón `Probar ahora` y edición quirúrgica preservando `[auth]`.
  - **Audio DSP nativo por tema (`[audio]`)**: `lock.opus`, **`key.opus` al escribir la contraseña** (23 timbres táctiles únicos con debounce `38 ms`), `error.opus` y `open.opus` vía `pw-play -P`.
  - **Integración automática con Wallpaper Engine (`soberano_livewallpaper.state`)**: reproduce el video activo en bucle con `ffmpeg` o el fotograma real capturado para escenas 3D/Web armonizado con Matugen.

### Novedades de `v2.9.0` / `v2.9.1` — Soberano Steam (`0% CEF`, Rust + GTK4)
- **Cliente Steam nativo (`soberano-steam-rs`, `129–159 MB PSS` vs `~800 MB`)**: Tienda Steam completa (`199k+` juegos, tráilers HD vía `mpv`, ProtonDB, DLCs), biblioteca offline instantánea (`appinfo.vdf` + CM WebSocket/Protobuf), descargador CDN paralelo de 16 workers (`AES-256` + `pwrite64` + `SHA-1`), **4 diseños + 8 materiales 100% Matugen** sincronizados con la nueva pestaña **`Steam · 8`** del Studio (6 pestañas), puente Steam bajo demanda con detección `steam_api` + auto-apagado headless (`--watch-bridge`) vía `/proc` (`0 MB` en reposo) y opt-in inteligente persistente en `~/.config/soberano/features.conf`.

### Novedades de `v2.5.0`
- **Soberano Native Shell (`soberano-bar-rs`) en Rust puro**: reemplaza `wayle-bin` (`173,8 MB PSS`, `23 GPU FDs`) con `wl_shm` + Cairo + GIO D-Bus (`0 GTK4`, `0 GPU FDs`, **`13,8–22,4 MB PSS`**), paridad total de 48 temas y 26 presets, cambio de tema en **`~328 ms`**, notificaciones D-Bus, bandeja SNI+DBusMenu con submenús y backdrop `wp_viewporter` de 4 bytes que cierra popups al hacer clic fuera.
- **Migración y sesión optimizada**: `migrations/0009-wayle-to-soberano-bar.sh` transiciona `wayle.service` → `soberano-bar.service` y retira `wayle-bin` con `soberano-cleanup-legacy.sh`; la sesión base de 6 procesos baja de `296,3 MB` a **`149,8 MB PSS` (`-49,4%`)** y los 4 demonios Soberano corren con `0 GPU FDs`.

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
El repositorio incluye un arnés KVM desechable (`tools/qa-vm.sh`) que valida invariantes estáticas, instalación limpia, sesión real `greetd` → `start-hyprland` → soberano-bar-rs, los 23 temas (0 errores GLSL) y Matugen en **Arch Linux puro** y **CachyOS real**:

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

### Garantías de actualización y Migración Segura de Login/Bloqueo

- **Migración segura de gestor de inicio de sesión y bloqueo (`soberano-setup-greeter.sh`)**: si actualizas desde **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`** o **`hyprlock`/`swaylock`**, Soberano nunca reemplaza ni elimina silenciosamente tu pantalla actual. Pregunta explícitamente si deseas **(1) Mantener la actual**, **(2) Reemplazar por Soberano Greeter (manteniendo la anterior como reserva)** o **(3) Reemplazar Y eliminar el paquete anterior** — validando `--check`, manteniendo respaldo permanente `tuigreet` y haciendo **rollback automático** si `greetd` falla.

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
| `Super + D` | Lanzador Nativo Unificado (`soberano-launcher-rs` — 20 diseños, 11 materiales) |
| `Super + Espacio` | Alternar Ventana Flotante / Tiling |
| `Super + Shift + S` / `Print` | **Captura Congelada + Editor Vectorial Cairo** (`soberano-shot-rs`) |
| `Super + Print` / `Super + Shift + Print` | Captura Completa / Copia Directa al Portapapeles (`soberano-shot-rs`) |
| `Super + P` | Cuentagotas con Lupa `11×11` (`soberano-shot-rs --pick`) |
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
| `Super + V` | Portapapeles Visual (`soberano-launcher-rs --clipboard`) |
| `Super + G` / `Super + F1` | GameMode Competitivo |
| `Super + Shift + P` / `Super + F2` | Menú de Perfiles de Energía (Eco, Balanceado, Cómputo, Game) |
| `Super + Shift + E` | Alternar Modo Eco Rápido |
| `Super + M` | Gestor de Monitores, Resolución y Hz |
| `Super + H` / `Super + K` / `Super + ?` | HUD Visual de Atajos |
| `Super + S` / `Super + Ctrl + S` | Mostrar / Enviar Ventana al Scratchpad |
| `Super + C` / `E` / `B` | Calculadora / Gestor de Archivos / Navegador |
| `Super + L` / `Super + X` | Bloquear Sesión (`soberano-lock-rs`) / Overlay de Sesión y S4 (`soberano-session-rs`) |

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

## Diagnóstico Forense, Autorreparación y Soporte (`soberano-doctor`)

Escrito en Bash puro (cero Python, cero `jq`, cero telemetría), `soberano-doctor` audita **9 dominios críticos en ~1 segundo**, autorrepara fallos sin root y genera un dossier Markdown 100% local y saneado para soporte en Discord o GitHub Issues.

```bash
soberano-doctor                      # auditoría completa de solo lectura (sin editar archivos ni pedir sudo)
soberano-doctor --fix                # autorrepara Git, ABI/binarios, symlinks, units systemd, GTK/MIME, Polkit y daemons
soberano-doctor --preflight          # chequeo previo rápido antes de actualizar el sistema (/, HOME, /boot, db.lck, keyring, kernel)
soberano-doctor --preflight-dotfiles # chequeo ligero usado por soberano-update antes de git fetch
soberano-doctor --report             # guarda dossier local y saneado en ~/soberano-diagnostico-AAAAMMDD-HHMMSS.md
soberano-doctor --fix --report       # autorrepara primero y genera el dossier final saneado
soberano-doctor --json               # salida JSON estructurada (sin dependencias externas, lista para scripts/CI)
soberano-doctor --quiet              # vista compacta solo con WARN/FAIL y acciones sudo pendientes
```

- **Binarios y ABI (`ldd`)**: prueba los 26 binarios Rust en tu CPU, detecta librerías `.so` faltantes tras updates rolling, valida `libsoberano_lwe_mouse.so` y ejecuta `soberano-lock-rs --check` + `soberano-bar-rs --check`.
- **Sesión Wayland en vivo**: audita `hyprctl configerrors`, shader `#version 300 es`, `soberano-bar-rs` (`0 GPU FDs`), `awww-daemon` (detector de zombis `<defunct>`), `soberano-soundd-rs`, IPC y modo degradado de `soberano-audiod`, `soberano-polkit.service`, portal de pantalla, enlaces rotos de units y `0 GPU FDs` en HUDs Cairo.
- **Higiene, preflight y helpers root**: verifica espacio en MiB en `/`, `$HOME` y `/boot`/`/efi`, locks huérfanos de `pacman`/Git, keyring (`pubring.kbx`), `pacman -Dk`, caché, `.pacnew` críticos, desfase de kernel/módulos/initramfs, copias root desfasadas por `cmp -s`, estados `error`/`deferred_*` del modo autónomo, estado S4 y los 12 paquetes legados eliminables.

---

## Estructura del Proyecto

```text
soberano/
├── assets/screenshots/     # Capturas reales del escritorio, overview y herramientas
├── bench/run.sh            # Benchmark local reproducible (PSS/RSS/Privado + latencia IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Traducciones oficiales del README (8 idiomas)
├── scripts/                # 26 binarios nativos Rust, shim LWE 125 Hz, soberano-setup-greeter.sh y shims
├── tools/                  # 25 crates Rust (26 binarios + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Migraciones versionadas e idempotentes (0001–0010)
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
