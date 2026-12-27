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
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Рабочий стол Soberano: Hyprland, панель soberano-bar-rs и Matugen" width="100%">
</p>

Самостоятельная **Wayland-экосистема на Rust** для **Arch Linux** и **CachyOS**, построенная на **Hyprland (нативный Lua)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 GPU FD)**, **Matugen (Material Design 3)**, **awww** и **28 нативных Rust-бинарников Soberano (27 базовых + опциональный Soberano Steam) + 1 `.so`-шим** (0% Python, 0 `jq` в рантайме). Сегодня у Soberano есть собственный инструмент для каждого слоя рабочего стола — заменено **13+ сторонних пакетов** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) с подтверждённым снижением потребления (`-87%`…`-92%` PSS шелла при `0 GPU FD`, `-49,4%` ОЗУ всей сессии, `-95,7%` ОЗУ у Polkit, `-73%` PSS у HUD, `0 МБ` в простое для 21 утилиты по запросу).

---

## Визуальная галерея и пресеты

**Soberano** оснащён отзывчивым движком тем на базе Material Design 3. При смене темы все компоненты системы (панель soberano-bar-rs, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, двойной курсор и набор звуков интерфейса) гармонично адаптируются за миллисекунды.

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
> Переключение через **`Super + Ctrl + B`** или **`soberano-theme`** в терминале (полноэкранная нативная GTK4-студия `soberano-theme-rs`, **7 вкладок**: **Themes**, **Bars · 26**, **Menu · 20** (20 макетов и 11 материалов), **Lock · 23** (23 полностью уникальных GPU-силуэта + **Включить при входе**), **+ Tools · 12** (**120 структурных макетов и 9 материалов** для всех 12 утилит), **Steam · 8** (opt-in в 1 клик) и **Store · GitHub**). Тема одновременно применяет обои, геометрию панели (26 пресетов), синхронизированную типографику, схему Matugen, адаптивные шейдеры GLSL 300 es, кривые анимации, двойной курсор, SVG-эмблему и набор из 10 DSP-звуков Opus — без резидентного Python.

### Интерактивные звуки для каждой темы

Каждый набор содержит 10 синтезированных звуков — это не один сэмпл с изменённой высотой, а разные инструменты с уникальными гармониками и огибающей.

| Событие | Когда срабатывает |
| :--- | :--- |
| `theme` | смена темы |
| `open` / `close` | открытие / закрытие окна |
| `workspace` | переключение рабочего стола |
| `notify` | уведомление soberano-bar-rs |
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

| Soberano Welcome (`soberano-welcome-rs` · Тур Beastie) | Soberano Welcome — Карта структуры каталогов |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · Иконки GIO) | Studio `+ Tools · 12` Полный экран (120 макетов + 9 материалов) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Lock · 23` Полный экран (23 уникальных GPU-силуэта) | Soberano Welcome — Светлый режим и прозрачность |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-claro.webp" width="100%"> |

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

| HUD горячих клавиш (`soberano-keybinds-rs`) | Обзор (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| Лаунчер Start-Tray (`soberano-launcher-rs` · 20 макетов) | Лаунчер Split-Inspector (`soberano-launcher-rs` · 11 материалов) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Лаунчер GNOME Grid (`soberano-launcher-rs`) | Экран входа `greetd` (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Краткий гид для демонстрации

| Функция | Как открыть | Что показать |
| :--- | :--- | :--- |
| **48 тем + 26 панелей + 20 меню + Блокировка + Магазин** | `Super + Ctrl + B` | 6 вкладок Studio; **`Menu · 20`** меняет макет и материал лаунчера в реальном времени, а **`Lock · 23`** выбирает тему блокировки или включает `soberano-greeter` при входе |
| **Нативный лаунчер (20 макетов + 11 материалов)** | `Super + D` / `V` / `C` | Fuzzy-поиск + frecency, действия `>`, **визуальный буфер обмена**, **инженерный калькулятор** (`DEC`/`HEX`/`BIN`) и `--dmenu` — заменяет `fuzzel` + `gnome-calculator` |
| **Скриншоты, редактор Cairo и пипетка 11×11** | `Print` / `Super + Shift + S` / `P` | Замороженный захват `zwlr-screencopy`, редактор Cairo, закрепление на экране и лупа `11×11` — заменяет `grim`, `slurp`, `swappy` и `hyprpicker` |
| **Оверлей сессии, Polkit и Alt+Tab** | `Super + X` / `Alt + Tab` | Оверлей S4/питания (`soberano-session-rs`), визуальный Alt+Tab (`soberano-switcher`) и headless Polkit `1,09 МБ PSS` (`-95,7%` против `hyprpolkitagent`) |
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
- **Soberano Native Shell (`soberano-bar-rs`) + 48 полных тем**: чистый Rust Wayland-шелл (`13,8–22,4 МБ PSS`, `0 GTK4 / 0 GPU FD`, `-87%`…`-92%` RAM против `wayle-bin`, смена темы `~328 мс`), 23 встроенных + 25 из GitHub Store (SHA-256), 26 пресетов панелей, 48 шрифтов Arch, 48 двойных курсоров и 480 DSP-звуков `.opus`.
- **Нативные PipeWire Audio (`soberano-audiod`) и Lockscreen (`soberano-lock-rs`)**: `soberano-audiod` (`2,1–2,6 МБ PSS`, 0 GTK-библиотек, 10 макетов + 9 материалов в GUI, уважает opt-out при обновлениях, чистый shutdown через `core.sync()`, устойчивость к USB-суффиксам `.99`/`.2` и `audio.rate`) заменяет `pavucontrol`; `soberano-lock-rs` (23 уникальных GPU-силуэта + 25 тем Магазина) заменяет `hyprlock`.
- **Soberano Files (`soberano-files-rs`) и Тур Welcome (`soberano-welcome-rs`)**: Нативный файловый менеджер GTK4 (`Super + E` и `inode/directory`, вкладки, двухпанельный режим `F3`, Quick Look, цветные иконки GIO, 10 макетов + 9 материалов) заменяет `nemo`; 9-страничный интерактивный тур с Beastie описывает структуру папок, утилиты, прозрачность (соло-разработчик, отказ от ответственности за сторонние приложения и будущая корпоративная версия для CNPJ) и настройку автозапуска.
- **Палитра Matugen и GLSL-шейдеры**: извлечение Material Design 3 (`Super + Alt + B`), синхронизация светлых тем (`matugen_light`) и 19 шейдеров `#version 300 es` (`Super + Alt + S`).

---

## Почему Rust вместо Electron и JavaScript

Оболочки на JS/GJS/Electron, Qt/QML или тяжёлые GTK4-GPU-панели постоянно держат в памяти целые рантаймы. В Soberano вся панель/шелл (`soberano-bar-rs`) и все **25 собственных Rust-бинарников** (+ 1 `cdylib`-шим, 25 крейтов) — нативный код с прямым доступом к Wayland, Hyprland, PipeWire, D-Bus, `/sys` и `/proc`, снижающий RAM базовой сессии из 6 процессов с **`296,3 МБ` до `149,8 МБ PSS` (`-49,4%`)** (`25,4 МБ PSS` на все 4 демона Soberano с `0 GPU FD`), а **18 утилит по запросу остаются на `0,0 МБ` в простое**.

Апстрим-панель `wayle-bin` (Rust/GTK4, `173,8 МБ PSS`, `23 GPU FD`) заменена собственным Wayland-шеллом на чистом Rust (`tools/soberano-bar-rs`) на базе `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus:
- **Ноль GTK4, ноль GPU FD**: полностью убирает постоянный Vulkan/EGL/GL-контекст (`23 → 0 GPU FD`) и снижает RAM панели на **`-87,1%` активно / `-92,1%` в простое** (`173,8 МБ → 13,8–22,4 МБ PSS`), с автосжатием `SlotPool` и `malloc_trim(0)`.
- **Полная совместимость с 48 темами и 26 пресетами**: читает `~/.config/wayle/config.toml` и `_external_theme.scss`, рисует все 23 встроенных визуальных DNA + горизонтальные/вертикальные панели, перезагружается через `inotify` за `<5 мс` и ускоряет смену темы с `>3,5 с` до **`~328 мс`**.
- **Полный набор сервисов шелла**: встроенный сервер `org.freedesktop.Notifications` (тосты + история + DND), трей `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` глубины 2 (подменю, левоклик-меню Ayatana, фокус окон между рабочими столами Hyprland), MPRIS2, OSD, подсказки и **4-байтовый `wp_viewporter`-бэкдроп**, мгновенно закрывающий попап по клику снаружи.

### 1. Soberano Native Shell (`soberano-bar-rs` на чистом Rust — заменяет `wayle-bin`)

### 2. Нативные утилиты Soberano (`tools/` на Rust + GTK4)
Все **25 крейтов Rust** (**25 бинарников**, включая `soberano-bar-rs`, `soberano-launcher-rs`, `soberano-shot-rs`, `soberano-polkitd` + `soberano-polkit-rs`, `soberano-session-rs`, `soberano-lock-rs`/`soberano-greeter`, `soberano-audiod`, `soberano-overview-rs`/`soberano-switcher`, внутреннюю библиотеку `soberano-theme-style` и шим `libsoberano_lwe_mouse.so` 125 Hz + `eglSwapInterval(0)`; всего **`32,89 МиБ`**) собраны в `tools/` с единым `build.sh` и описаны в [`tools/README.md`](../../tools/README.md). Ноль `jq` в рантайме; локальные бенчмарки воспроизводятся через `./bench/run.sh`.

### Подтверждённое снижение потребления (измерено `2026-12-22`)

Измерено вживую через `/proc/<pid>/smaps_rollup` на `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, медианный Hyprland IPC **`0,01 мс`** (`0,01–0,06 мс`):
- **Вся резидентная 6-процессная сессия:** **`149,8 МБ PSS`** (`134,4 МБ` приватно, `210,7 МБ` RSS — **`-49,4%`** против `296,3 МБ` в v2.4.5) — `Hyprland` `124,2 МБ`, `soberano-bar-rs` `22,4 МБ` активно (`13,8 МБ` в простое, `0 GPU FD`), `awww-daemon` `0,3 МБ`, `soberano-soundd-rs` `0,5 МБ`, `soberano-audiod` `2,1 МБ` и `soberano-polkitd` `0,4 МБ` (пик `1,09 МБ`). **18 утилит по запросу = `0,0 МБ` в простое**.

| Функция | До (сторонний стек) | Сейчас (экосистема Rust Soberano) | Измеренный выигрыш |
| :--- | :--- | :--- | ---: |
| **Панель / оболочка** | `wayle` (`wayle-bin` GTK4 · **173,8 МБ PSS**, **23 GPU FD**) | `soberano-bar-rs` (чистый Rust `wl_shm` + Cairo · **13,8–22,4 МБ PSS**, **0 GPU FD**) | **`-87,1%`…`-92,1%` PSS · `0` GPU** |
| **Polkit-агент** | `hyprpolkitagent` (Qt6/QML · **25,1 МБ** TotalPss) | `soberano-polkitd` (GIO headless · **0,4–1,09 МБ PSS**, 0 Qt/GTK) | **`-95,7%` ОЗУ (`23×`)** |
| **HUD тем (3×)** | GTK4 Vulkan/GL с постоянным GPU-контекстом | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D) | **`-73%` PSS · `0` GPU** |
| **Лаунчер + Calc + Clip** | `fuzzel` + `gnome-calculator` (**11,67 МиБ** + libadwaita) | `soberano-launcher-rs` (**850 КБ** · 20 макетов + 11 материалов) | **`-93%` диска · `0 МБ` idle** |
| **Скриншот + Редактор + Лупа** | `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 КБ** · лупа 11×11 + Cairo) | **`4→1` бин · `0 МБ` idle** |
| **Аудио PipeWire** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,1–2,6 МБ PSS**, 0 GTK) + GUI по запросу | **`0` GTK · `0 МБ` GUI** |
| **Обзор и Alt+Tab** | `quickshell` (**6,20 МиБ** + Qt6/QML резидентно) | `soberano-overview-rs` + `soberano-switcher` (**848 КБ**) | **`0` Qt6 · `0 МБ` idle** |
| **Вход и блокировка** | `sddm` (**5,35 МиБ** + Qt6/Xorg) + `hyprlock` (**0,86 МиБ**) | `soberano-lock-rs` + `soberano-greeter` (единый 60 FPS движок) | **`0` Xorg · `0 МБ` после входа** |

---

## Стек компонентов

| Компонент | Бинарник | Назначение |
| :--- | :--- | :--- |
| **Композитор** | `Hyprland` (`hyprland.lua`) | Оконный менеджер Wayland полностью на Lua (`144Hz`, VRR, Direct Scanout) |
| **Панель** | `soberano-bar-rs` | Нативная Wayland-панель на чистом Rust (`0 GTK4 / 0 GPU FD`, `13,8–22,4 МБ PSS`), уведомления, SNI+DBusMenu трей, попапы, OSD и Matugen (заменяет `wayle-bin`) |
| **Обзор** | `soberano-overview-rs` | Сетка рабочих столов с живыми миниатюрами (GTK4 + layer-shell) |
| **Цвета** | `matugen` (`matugen-bin`) | Material Design 3 для soberano-bar-rs, Hyprland, Kitty, Fuzzel, Btop и GTK3/4 |
| **Лаунчер / Calc / Clip** | `soberano-launcher-rs` | 20 макетов + 11 материалов, визуальный буфер, калькулятор и `--dmenu` (заменяет `fuzzel` + `gnome-calculator`) |
| **Скриншоты / Polkit / Сессия** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Редактор Cairo + лупа 11×11, Polkit `1,09 МБ PSS` (`-95,7%`), оверлей S4 |
| **Вход и блокировка** | `soberano-lock-rs` / `soberano-greeter` | Единый 60 FPS WGSL-движок для `ext-session-lock-v1` и `greetd` (заменяет `hyprlock` + `sddm`) |
| **Обои** | `awww` (`awww-daemon`) | Плавные переходы 144 FPS (~2.7 МБ ОЗУ) |
| **Терминал и монитор** | `kitty` + `btop` | Живая синхронизация шаблонов Matugen |
| **Обновления** | `soberano-update` | Git-синхронизация + systemd timer + `soberano-doctor` |

---

## Поток выполнения (Собственная экосистема на Rust)

В памяти постоянно работают только **6 базовых процессов** (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` и `soberano-polkitd` — всего **`149,8 МБ PSS`**, `-49,4%`). Все **18 интерактивных утилит** запускаются по требованию и освобождают 100% ОЗУ (`0,0 МБ` в простое):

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

### Главные изменения `v2.9.0` / `v2.9.1` → `v2.1.4`
- **`v2.9.0` / `v2.9.1` — Soberano Steam (`soberano-steam-rs`, `0% CEF`, `129–159 МБ PSS`):** Нативный Linux-клиент Steam на Rust + GTK4 с полным магазином (`199k+` игр, HD-трейлеры через `mpv`, ProtonDB, DLC), мгновенной офлайн-библиотекой (`appinfo.vdf` + CM WebSocket/Protobuf), 16-поточным CDN-загрузчиком (`AES-256` + `pwrite64` + `SHA-1`), **4 раскладками + 8 материалами 100% Matugen** в новой вкладке **`Steam · 8`** Studio (6 вкладок), мостом Steam по требованию с детектором `steam_api` и headless авто-выходом (`--watch-bridge`, `0 МБ` в простое), а также однократным opt-in в `~/.config/soberano/features.conf`.

- **`v2.5.0`**: собственная Wayland-панель **`soberano-bar-rs`** на чистом Rust (`wl_shm` + Cairo + GIO D-Bus, **`0 GTK4`**, **`0 GPU FD`**, **`13,8–22,4 МБ PSS`**) заменяет `wayle-bin` (`173,8 МБ PSS`, `23 GPU FD`) с полной совместимостью 48 тем и 26 пресетов, D-Bus-уведомлениями, треем SNI+DBusMenu с подменю, 4-байтовым `wp_viewporter`-бэкдропом для закрытия попапов по клику снаружи и сменой темы за **`~328 мс`**; `migrations/0009-wayle-to-soberano-bar.sh` безопасно мигрирует существующие системы, а все 4 демона Soberano работают с `0 GPU FD` (базовая сессия **`149,8 МБ PSS`**, **`-49,4%`**).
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
- **Безопасная миграция экрана входа и блокировки (`soberano-setup-greeter.sh`)**: при обновлении с **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`** или **`hyprlock`/`swaylock`** Soberano никогда не подменяет и не удаляет экран молча — интерактивно предлагает **(1) Оставить текущий**, **(2) Заменить на Soberano Greeter (оставив старый про запас)** или **(3) Заменить И удалить старый пакет** с проверкой `--check`, постоянным резервом `tuigreet` и автоматическим откатом при ошибке.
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
| `Super + D` | Нативный лаунчер (`soberano-launcher-rs` — 20 макетов, 11 материалов) |
| `Super + Space` | Плавающий / тайлинговый режим |
| `Super + Shift + S` / `Print` / `Super + P` | Замороженный скриншот + редактор Cairo / Пипетка `11×11` (`soberano-shot-rs`) |
| `Alt + Tab` / `Super + X` | Визуальный `soberano-switcher` / Оверлей сессии и S4 (`soberano-session-rs`) |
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

## Глубокая диагностика, автоисправление и поддержка (`soberano-doctor`)

Написанный на чистом Bash (без Python, `jq` и телеметрии), `soberano-doctor` за **~1 секунду проверяет 9 критических доменов**, автоматически исправляет сбои без root и создаёт 100% локальный очищенный Markdown-отчёт для Discord или GitHub Issues.

```bash
soberano-doctor                      # полный аудит только для чтения (не меняет файлы и не запрашивает sudo)
soberano-doctor --fix                # автоисправление Git, ABI/бинарников, симлинков, systemd, GTK/MIME, Polkit и демонов
soberano-doctor --preflight          # быстрая предпроверка перед обновлением системы (/, HOME, /boot, db.lck, keyring, ядро)
soberano-doctor --preflight-dotfiles # лёгкая предпроверка в soberano-update перед git fetch
soberano-doctor --report             # локальный очищенный отчёт в ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md
soberano-doctor --fix --report       # сначала автоисправление, затем генерация очищенного отчёта
soberano-doctor --json               # структурированный JSON (без внешних зависимостей, для скриптов/CI)
soberano-doctor --quiet              # компактный вывод только с WARN/FAIL и нужными командами sudo
```

- **Бинарники и ABI (`ldd`)**: проверяет все 25 Rust-бинарников на вашем CPU, находит пропавшие `.so` после rolling-обновлений, валидирует `libsoberano_lwe_mouse.so`, `soberano-lock-rs --check` и `soberano-bar-rs --check`.
- **Живая сессия Wayland**: проверяет `hyprctl configerrors`, шейдер `#version 300 es`, `soberano-bar-rs` (`0 GPU FD`), `awww-daemon` (детектор зомби `<defunct>`), `soberano-soundd-rs`, IPC и fail-safe `soberano-audiod`, `soberano-polkit.service`, портал экрана, битые симлинки юнитов и `0 GPU FDs` в Cairo HUD.
- **Гигиена, preflight и root-хелперы**: проверяет место в МиБ на `/`, `$HOME` и отдельном `/boot`/`/efi`, зависшие блокировки `pacman`/Git, связку ключей (`pubring.kbx`), `pacman -Dk`, кэш, критические `.pacnew`, соответствие ядра/модулей/initramfs, устаревшие root-копии (`cmp -s`), статусы `error`/`deferred_*` автономного цикла, готовность S4 и 12 удаляемых легаси-пакетов.

---

## Структура проекта

```text
soberano/
├── assets/screenshots/     # Реальные скриншоты рабочего стола, обзора и утилит
├── bench/run.sh            # Воспроизводимый локальный бенчмарк (PSS/RSS/Private + IPC)
├── config/                 # hypr (Lua), wayle, matugen, fuzzel, kitty, btop, systemd, fish
├── docs/i18n/              # Локализации README (8 языков)
├── scripts/                # 26 нативных Rust-бинарников, шим LWE 125 Hz, soberano-setup-greeter.sh и обёртки
├── tools/                  # 25 крейтов Rust (25 бинарников + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Версионируемые идемпотентные миграции (0001–0010)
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
