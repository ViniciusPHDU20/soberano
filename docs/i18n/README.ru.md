# Soberano — Рабочий стол Wayland на Rust

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <a href="README.es.md">Español</a> ·
  <b>Русский</b> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Рабочий стол Soberano: Hyprland, панель Wayle и Matugen" width="100%">
</p>

Лёгкая, модульная и высокопроизводительная архитектура рабочего стола для **Arch Linux** и **CachyOS**, построенная с нуля на **Hyprland (нативный Lua)**, **Wayle Shell (`wayle-bin` на Rust/GTK4)**, **Matugen (Material Design 3)**, **Fuzzel** и **awww**. Обзор рабочих столов также полностью нативный: GTK4 + `wlr-layer-shell`, написан на Rust прямо в этом репозитории.

---

## Визуальная галерея и пресеты

**Soberano** оснащён отзывчивым движком тем на базе Material Design 3. При смене темы все компоненты системы (панель Wayle, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, двойной курсор и набор звуков интерфейса) гармонично адаптируются за миллисекунды.

| Nordic Slate (Фокус и код) | Cyberpunk Glow (Неоновый киберпанк) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Мягкая пастель) | Japanese Minimalist (Ваби-саби и дзен) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Органический туман) | Crimson Eclipse (Тактическое затмение) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Спектр и аудио) | Tokyo Sakura (Японская весна) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Матовое стекло) | ROG Cyber-HUD (Телеметрия) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Типографическая сетка) | Retro Terminal (Мейнфрейм CRT) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Плавающие острова) | macOS Dock (Нижний док) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Ноль отвлечений) | Blueprint Cyanotype (Чертёж CAD) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Гараж и мультивселенная) | Baphomet Sigil (Герметический алтарь) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Часовая обсерватория) | Radar Sonar (Абиссальный PPI-радар) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Сложенный рельс и φ) | Synthwave Tape (Hi-Fi дека и VU PipeWire) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Абиссальный риф) | Адаптивная Soberano Studio (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 встроенных набора + официальный магазин GitHub (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) с 25 уникальными архитектурами по запросу и проверкой SHA-256 — 48 официальных шрифтов Arch, 48 эксклюзивных векторных курсоров (`Hyprcursor` + `Xcursor`) и ноль повторно использованных ассетов; все скриншоты сняты с реальной сессии без макетов.**
> Переключение через **`Super + Ctrl + B`** или **`soberano-theme`** в терминале (нативная GTK4-студия `soberano-theme-rs`, вкладки **Themes**, **Bars · 26**, **Lock · 23** и **Store · GitHub**). Тема одновременно применяет обои, геометрию панели Wayle (26 пресетов), синхронизированную типографику, схему Matugen, адаптивные шейдеры GLSL 300 es, кривые анимации, двойной курсор, SVG-эмблему и набор из 10 DSP-звуков Opus — без резидентного Python.

### Интерактивные звуки для каждой темы

Каждый набор содержит 10 синтезированных звуков — это не один сэмпл с изменённой высотой, а разные инструменты с уникальными гармониками и огибающей.

| Событие | Когда срабатывает |
| :--- | :--- |
| `theme` | смена темы |
| `open` / `close` | открытие / закрытие окна |
| `workspace` | переключение рабочего стола |
| `notify` | уведомление Wayle |
| `error` | окно запрашивает внимание |
| `volume` / `mute` | клавиши громкости |
| `shot` | скриншот |
| `lock` | блокировка сессии |

Нативный Rust-демон (`scripts/soberano-soundd-rs`) работает в режиме **event-push** напрямую через `.socket2.sock` Hyprland — **0 пробуждений/с в простое**, отклик <1 мс, **0,0% CPU в простое** и **~0,5–1,5 МБ PSS** без опроса, `hyprctl` и Python. Фоновые звуки автоматически замолкают поверх полноэкранных игр и видео; явные действия (громкость, mute, скриншот, блокировка) срабатывают всегда. Цепочка воспроизведения `pw-play` → `paplay` → `ffplay` устойчива к сборкам `libsndfile` без Opus. Перегенерация и нормализация (EBU R128 `loudnorm`) занимает ~0,51 с через `scripts/soberano-sounds-gen-rs`.

Управление: `Super + Alt + M` или `soberano-sounds` (`volume <0-100>`, `on`, `off`, `toggle`, `test`, `reset`). Настройки хранятся в `~/.config/soberano/sound.conf`.

---

## Нативный обзор рабочих столов

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Обзор рабочих столов Soberano с живыми миниатюрами" width="100%">
</p>

`Super + A` открывает сетку рабочих столов на GTK4 + `wlr-layer-shell` (`tools/soberano-overview-rs`). Окна отображаются в виде **живых** миниатюр через `ext-image-copy-capture` каждые ~700 мс — без `grim` и без веб-движка.

- **Перетаскивание**: перетащите миниатюру на другую плитку для переноса окна; сброс вне сетки возвращает окно обратно.
- **Клавиатура и мышь**: стрелки, `Enter` (фокус), `Esc` (закрыть), ЛКМ (перейти), СКМ (закрыть окно).
- **Живая палитра**: цвета подхватываются из кэша Matugen при каждом открытии.
- **Ресурсы**: ~38 МБ приватной памяти (79 МБ PSS), 0% CPU в фоне и автовыгрузка через `SOBERANO_OVERVIEW_IDLE` секунд (по умолчанию 120 с; холодный старт ~330 мс).

## Нативные инструменты

Все приложения ниже — нативные бинарники на Rust (GTK4 + `gtk4-layer-shell` или `wgpu` + `glyphon`), без Electron, Qt WebEngine и Python. Открытые панели (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) мгновенно перекрашиваются при смене темы и светлого/тёмного режима через inotify (`gio::FileMonitor`).

| Soberano Studio — Biolum Reef (23 темы · 26 панелей) | Soberano Studio — Origami Paper (геометрия 0px) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| Вкладка `Bars · 26` с живым превью Cairo | Вкладка `Store · GitHub` (25 тем SHA-256) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| Аудиоменеджер PipeWire (`soberano-audiod-rs`) | Нативный экран блокировки `ext-session-lock-v1` (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Центр обновлений и автономный режим (`soberano-sysup-rs`) | Адаптивный Dashboard (`soberano-dashboard-rs` · сетка 3×2) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Хранилище обоев (201 файл + live engine) | Встроенная мастерская Steam (`AppID 431960` + QR-код) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| HUD горячих клавиш (`soberano-keybinds-rs`) | Обзор рабочих столов (`soberano-overview-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

### Краткий гид для демонстрации

| Функция | Как открыть | Что показать |
| :--- | :--- | :--- |
| **48 тем + 26 панелей + Блокировка + Магазин** | `Super + Ctrl + B` | Переключение тёмных, светлых (`Yamanote Shinjuku`, `E-Ink Broadsheet`) и игровых тем; вкладка **`Lock · 23`** позволяет выбрать отдельную тему для экрана блокировки |
| **Аудиоменеджер PipeWire** | `Super + Alt + O` | Виртуальные каналы (`Игры`, `Музыка`, `Голос`), маршрутизация приложений, виртуальные микрофоны и TOML-сцены — полная замена `pavucontrol` |
| **Центр обновлений и авторежим** | `Super + Alt + U` или кнопка на панели | Профили (`fast`/`aur`/`source`), обновление **Только Soberano** без пароля или **Автономный режим** (1× пароль, `visudo` без wildcard, пауза в играх/от батареи) |
| **Нативный экран блокировки** | `Super + L` | `ext-session-lock-v1` (`wgpu` + `glyphon`), **23 живых архитектуры 60 FPS с уникальным DSP-аудио `.opus`** (12 слоёв WGSL, 3D-параллакс + свет за курсором `wl_pointer`, поддержка Wallpaper Engine), 32-tap blur и fail-closed PAM — замена `hyprlock` |
| **Обои и Steam Workshop** | `Super + W` | Локальная галерея + **Steam Workshop** с входом по QR-коду, фильтрами `SFW`/`18+`/разрешения и стабильными `165 fps` на `165 Hz` |
| **Живой обзор** | `Super + A` | Миниатюры `ext-image-copy-capture` в реальном времени и перетаскивание окон |
| **GameMode и гибернация S4** | `Super + G` / Dashboard | `immediate` tearing, PipeWire `256` frames, автовозврат Wallpaper Engine и сетка `3×2` с `Гибернация` / `Гибридный сон` |
| **Клавиши и телеметрия** | `Super + K` / клик CPU-RAM | Мгновенный поиск хоткеев и прямое чтение `/proc` и `statvfs` (0% RAM в закрытом виде) |

---

## Ключевые особенности архитектуры

- **TUI-установщик (`dialog`) с автодетектом железа**: определяет GPU (NVIDIA/AMD/Intel/VM), микроархитектуру CPU (`znver5`, `alderlake`, `skylake` и др.), векторные расширения и форм-фактор ноутбука; настраивает `CFLAGS="-march=native -O3 -pipe -fno-plt"` и anti-OOM `MAKEFLAGS`.
- **Центр обновлений и автономный режим (`soberano-sysup-rs`)**: единый профиль (`fast`/`aur`/`source`), обновление Soberano без `sudo`, расписание (`Manual`, `Auto 2h`, `Daily HH:MM`) и опциональный **Headless Autonomous Mode** с паузой во время игр, полного экрана и работы от батареи.
- **Wayle Shell + 48 полных тем**: 23 встроенных + 25 из GitHub Store (SHA-256), 26 пресетов панелей, 48 шрифтов Arch, 48 двойных курсоров и 480 DSP-звуков `.opus`.
- **Нативные PipeWire Audio и Lockscreen**: `soberano-audiod` (`2,6 МБ PSS`, 0 GTK-библиотек) + GUI заменяют `pavucontrol`; `soberano-lock-rs` заменяет `hyprlock`; `soberano-cleanup-legacy.sh` безопасно удаляет старые пакеты только после проверки замен.
- **Палитра Matugen и GLSL-шейдеры**: извлечение Material Design 3 (`Super + Alt + B`), синхронизация светлых тем (`matugen_light`) и 19 шейдеров `#version 300 es` (`Super + Alt + S`).

---

## Почему Rust вместо Electron и JavaScript

Оболочки на JS/GJS/Electron постоянно держат в памяти виртуальную машину. В Soberano и панель (Wayle), и все 19 собственных утилит — нативные бинарники на Rust с прямым доступом к Wayland, Hyprland, PipeWire, D-Bus, `/sys` и `/proc`.

### 1. Wayle Shell (`wayle` на Rust)

Wayle — upstream-проект [`wayle-rs/wayle`](https://github.com/wayle-rs/wayle), используемый как панель рабочего стола; утилиты ниже разработаны в этом репозитории.
- **Без пауз сборщика мусора**: стабильный фреймпейсинг на экранах 144–360 Гц.
- **Скромное потребление памяти**: ~56 МБ приватной (~154 МБ PSS) против 300–800 МБ у JS/Electron.
- **Прямые протоколы**: `wlr-layer-shell`, `xdg-shell`, PipeWire и D-Bus.

### 2. Нативные утилиты Soberano (`tools/` на Rust + GTK4)
Все **20 крейтов Rust** (**19 бинарников**: `soberano-theme-rs`, `display-picker-rs`, `wallpaper-picker-rs`, `soberano-cockpit-bar-rs`, `soberano-draft-ruler-rs`, `soberano-theme-hud-rs`, `soberano-overview-rs`, `soberano-soundd-rs`, `soberano-sounds-gen-rs`, `soberano-power-rs`, `soberano-lock-rs`, `soberano-audiod-rs`, `soberano-audiod`, `soberano-keybinds-rs`, `soberano-hardware-menu-rs`, `soberano-wallpaper-watcher-rs`, `soberano-dashboard-rs`, `soberano-cursors-gen-rs`, `soberano-sysup-rs`; библиотека `soberano-theme-style`; и `LD_PRELOAD`-шим `libsoberano_lwe_mouse.so` 125 Hz + `eglSwapInterval(0)`) собраны в `tools/` с единым `build.sh` и описаны в [`tools/README.md`](../../tools/README.md). Ноль `jq` в рантайме; локальные бенчмарки доступны через `./bench/run.sh`.

| Метрика | Устаревшие стеки (Noctalia / AGS / Electron) | Архитектура Soberano (Wayle + Rust) |
| :--- | :--- | :--- |
| **Язык и рантайм** | JavaScript / GJS / V8 | **Rust (нативный код LLVM)** |
| **Потребление ОЗУ** | 350 – 850 МБ | **~56 МБ приватной / ~154 МБ PSS** (снижение >55%) |
| **Задержка ввода** | Высокая (GC-паузы, JSON) | **Ноль (детерминированный 144Hz+ pacing)** |
| **Перетаскивание окон** | Заметный лаг курсора | **GPU-ускорение (`WindowHandle`)** |
| **Оптимизация CPU** | Обобщённый байткод | **Нативная (`-C target-cpu=native`, AVX-512)** |
| **Надёжность** | Сбои рантайма / `node_modules` | **Memory Safe, статические бинарники** |

---

## Стек компонентов

| Компонент | Бинарник | Назначение |
| :--- | :--- | :--- |
| **Композитор** | `Hyprland` (`hyprland.lua`) | Оконный менеджер Wayland полностью на Lua (`144Hz`, VRR, Direct Scanout) |
| **Панель** | `wayle` (`wayle-bin`) | Панель, уведомления, OSD, CAVA, аудио, сеть, погода и Matugen |
| **Обзор** | `soberano-overview-rs` | Сетка рабочих столов с живыми миниатюрами (GTK4 + layer-shell) |
| **Цвета** | `matugen` (`matugen-bin`) | Material Design 3 для Wayle, Hyprland, Kitty, Fuzzel, Btop и GTK3/4 |
| **Лаунчер** | `fuzzel` | Сверхлёгкий лаунчер на C с палитрой Matugen |
| **Обои** | `awww` (`awww-daemon`) | Плавные переходы 144 FPS (~2.7 МБ ОЗУ) |
| **Терминал и монитор** | `kitty` + `btop` | Живая синхронизация шаблонов Matugen |
| **Обновления** | `soberano-update` | Git-синхронизация + systemd timer + `soberano-doctor` |

---

## Поток выполнения (Архитектура v2.3.2)

В памяти постоянно работают только **5 процессов** (`Hyprland`, `wayle`, `soberano-soundd-rs`, `soberano-wallpaper-watcher-rs` и `soberano-audiod`). Все остальные утилиты запускаются по требованию и полностью освобождают ОЗУ после закрытия:

```mermaid
flowchart LR
  subgraph S["01 - Boot & Resident Session"]
    Boot["greetd + start-hyprland"] --> Hypr["Hyprland (Native Lua)"]
    Hypr --> Wayle["wayle (Bar, OSD, Notifications)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock + D-Bus)"]
    Hypr --> Watch["soberano-wallpaper-watcher-rs (Auto-Mute)"]
    Hypr --> Audiod["soberano-audiod (PipeWire Control Plane · 2.6 MB PSS)"]
  end

  subgraph T["02 - Themes, Live Wallpaper & Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["Wayle SCSS, Kitty, Fuzzel, Btop, GTK, Cursors"]
    Theme["soberano-theme-rs (23 Themes, 26 Bars, 25 Store SHA-256)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (Cairo)"]
    WP["wallpaper-picker-rs (awww + Steam Workshop QR + LWE 165 fps)"] --> Overlay["v3-hardlink Overlay + PKGV + 125 Hz Shim + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - On-Demand Utilities (0% Idle RAM)"]
    Ondemand["lock-rs, audiod-rs, sysup-rs, overview-rs, keybinds-rs, hardware-menu-rs, dashboard-rs, display-picker-rs"] --> Release["Live theme hot-reload (inotify) & 0 MB on close"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 literal actions)"]
  end

  subgraph M["04 - Pinned Install, Autonomous Mode & QA"]
    BootInstall["curl install | bash (TAG + COMMIT_PIN) -> install.sh"] --> SysUpd["soberano-sysup-rs + soberano-sysup-helper (opt-in visudo)"]
    SysUpd --> Builds["binary/partial/source profiles + Game/Battery Guard + Arch/CachyOS QA"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

### Главные изменения `v2.3.2` → `v2.1.4`
- **`v2.3.2`**: `soberano-lock-rs` получил **23 живые архитектуры GPU на 60 FPS** (12 слоёв WGSL, 3D-параллакс + прожектор за курсором `wl_pointer`, 32-tap Vogel blur, автовоспроизведение видео/кадра из **Wallpaper Engine**), **23 уникальных набора DSP `.opus`** (`lock`/`key`/`error`/`open` через `pw-play -P`) и отдельную вкладку **`Lock · 23`** в Soberano Studio с 23 миниатюрами Cairo 1:1 и переключателем `Sound: ON/OFF`.
- **`v2.3.1`**: Опциональный **Автономный режим** (`soberano-sysup-helper` + `visudo` без wildcard + защита игр/батареи), горячая перезагрузка тем через inotify во всех открытых GTK4-панелях и QA на чистых KVM VM **Arch Linux (`24/24 PASS`)** и **CachyOS (`26/26 PASS`)**.
- **`v2.3.0`**: Нативные `soberano-lock-rs`, `soberano-audiod` (`2,6 МБ PSS`) + `soberano-audiod-rs`, `soberano-sysup-rs`, `soberano-cleanup-legacy.sh` и `eglSwapInterval(0)` на `165 swaps/s`.
- **`v2.2.3` – `v2.1.4`**: Встроенный **Steam Workshop** с QR-логином и фильтрами `SFW`/`18+`, адаптивная гибернация S4 (Limine/GRUB/systemd-boot/Btrfs/ZRAM/NVIDIA), минимальный input lag (`immediate = true`, PipeWire `256` frames), `--live-restore` после GameMode, 20 тем Wave 2 (7 светлых + 6 Valve + 7 аналоговых/CRT), `store upgrade` с SHA-256 и полное удаление `jq` из рантайма.

---

## Установка

### 1. Быстрая установка (1 команда — Arch Linux и CachyOS)
Работает прямо в TTY под `bash`, `zsh`, `fish` (по умолчанию в CachyOS) и `sh`. Bootstrap проверяет тег и хэш коммита на GitHub перед запуском `install.sh`:

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

Безопасная проверка железа без изменения файлов (`--dry-run`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> Установщик учитывает уже установленные провайдеры через `pacman -T` (`jack2` в CachyOS, `rustup`, `NVIDIA-MODULE`), исключая конфликты при `--noconfirm`.

### 2. Ручная установка через Git

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # безопасная симуляция (dry-run)
./install.sh          # полная установка
```

### 3. Автоматический QA в чистой VM (Arch + CachyOS)

```bash
./tools/qa-vm.sh --static-only        # локальные статические проверки (без VM)
./tools/qa-vm.sh --distro arch        # одноразовая VM Arch Linux
./tools/qa-vm.sh --distro cachyos     # одноразовая VM CachyOS
./tools/qa-vm.sh --distro both        # полный прогон на обоих дистрибутивах
```

---

## Центр обновлений и автономный режим

**Soberano Update** (`Super + Alt + U`, ЛКМ по кнопке обновлений на панели или `Soberano Update` в Fuzzel) объединяет системные обновления и синхронизацию проекта:

- **Единый профиль (`~/.config/soberano/system.conf`)**: `fast` (портативные бинарники), `aur` (частичная нативная сборка) или `source` (`pkgctl`/`makepkg -march=native`).
- **Только Soberano (без `sudo`)** или **Обновить всё** (Arch/CachyOS + AUR + Soberano), расписание **Manual / Auto (2h) / Daily HH:MM**.
- **Автономный режим (opt-in, 1× пароль)**: устанавливает `/usr/local/libexec/soberano-sysup-helper`, правило `/etc/sudoers.d/50-soberano-sysup` без wildcard (`visudo -cf`) и `soberano-sysup-auto.timer`, автоматически откладывает обновления в играх/от батареи, не перезагружает ПК сам и отключается в 1 клик.
- **CLI**:
  ```bash
  soberano-update              # обновить только Soberano (без sudo)
  soberano-sysup --cli         # интерактивное меню в TTY
  soberano-sysup --auto-status # статус автономного режима
  ```

---

## Основные горячие клавиши

| Сочетание | Действие |
| :--- | :--- |
| `Super + Enter` | Терминал Kitty |
| `Super + Q` / `Super + Shift + Q` | Закрыть окно / Принудительно завершить процесс |
| `Super + D` | Лаунчер приложений (Fuzzel) |
| `Super + Space` | Плавающий / тайлинговый режим |
| `Super + Shift + S` / `Print` | Скриншот области в Swappy |
| `Super + Print` / `Super + Shift + Print` | Скриншот всего экрана / Копирование области в буфер |
| `Super + A` | Обзор рабочих столов (живые миниатюры) |
| `Super + W` / `Super + Shift + W` / `Super + Alt + W` | Обои + Steam Workshop / Живые обои / Случайные обои |
| `Super + Ctrl + B` | Soberano Studio (23 темы, 26 панелей, Блокировка и Магазин) |
| `Super + Alt + M` / `O` / `U` | Звуки / Аудио PipeWire / Центр обновлений |
| `Super + Alt + B` / `S` / `A` | Схема Matugen / Шейдеры GLSL / Анимации |
| `Super + V` | История буфера обмена (`cliphist` + `fuzzel`) |
| `Super + G` / `Super + F1` | GameMode |
| `Super + Shift + P` / `F2` / `Shift + E` | Профили питания / Быстрый Eco |
| `Super + M` / `Super + K` | Мониторы и Гц / HUD горячих клавиш |
| `Super + S` / `Super + Ctrl + S` | Показать / отправить в Scratchpad |
| `Super + C` / `E` / `B` / `L` | Калькулятор / Файлы / Браузер / Блокировка сессии |

Пользовательские переопределения хранятся в игнорируемых Git файлах `config/hypr/config/user_binds.lua`, `user_variables.lua` и `user_rules.lua`.

---

## Профили питания (CPU + GPU)

`scripts/soberano-power-profile.sh` (нативный Rust-бинарник `scripts/soberano-power-rs`, `flock`, helper `/usr/local/libexec/soberano-power-helper`) подбирает политики по реальному драйверу и индивидуальным пределам ядер (`cpuinfo_min_freq`/`cpuinfo_max_freq`, безопасно на гибридных Intel P+E):

```bash
soberano-power-profile.sh --menu | --eco | --balanced | --compute | --toggle-eco | --status | --probe | --dry-run
```

| Драйвер | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (минимум) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## Структура проекта

```text
soberano/
├── assets/screenshots/     # Реальные скриншоты рабочего стола, обзора и утилит
├── bench/run.sh            # Воспроизводимый локальный бенчмарк (PSS/RSS/Private + IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Локализации README (8 языков)
├── scripts/                # 19 нативных Rust-бинарников, шим LWE 125 Hz и совместимые обёртки
├── tools/                  # 20 крейтов Rust (0% Python) + tools/README.md
├── migrations/             # Версионируемые идемпотентные миграции (0001–0006)
├── sounds/themes/          # 23 набора × 10+ событий (.opus 48 кГц mono, loudnorm)
├── wallpapers/             # Коллекция обоев (.webp)
└── install.sh              # Интерактивный TUI-установщик с автодетектом железа
```

---

## Лицензия

Код репозитория распространяется по лицензии **MIT** — см. [`LICENSE`](../../LICENSE). Изображения в `wallpapers/` принадлежат их авторам и не покрываются лицензией MIT.

---

<p align="center">
  <b>Soberano</b> • Рабочий стол Wayland на Rust для Arch Linux &amp; CachyOS
</p>
