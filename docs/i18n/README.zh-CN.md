# Soberano — 基于 Rust 的 Wayland 桌面环境

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ru.md">Русский</a> ·
  <b>简体中文</b> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Soberano 桌面：Hyprland、Wayle 状态栏与 Matugen" width="100%">
</p>

专为 **Arch Linux** 与 **CachyOS** 打造的精简、模块化、高性能桌面架构，基于 **Hyprland（原生 Lua）**、**Wayle Shell（Rust/GTK4 `wayle-bin`）**、**Matugen（Material Design 3）**、**Fuzzel** 与 **awww** 从零构建。工作区总览同样由本仓库采用 Rust + GTK4 + `wlr-layer-shell` 原生实现。

---

## 视觉画廊与预设

**Soberano** 内置深度集成 Material Design 3 的响应式主题引擎。切换主题时，Wayle 状态栏、仪表盘、Hyprland、Kitty、Fuzzel、Btop、GTK、双模式光标以及交互音效包会在毫秒内同步完成切换。

| Nordic Slate（专注与代码） | Cyberpunk Glow（赛博霓虹） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet（柔和粉彩） | Japanese Minimalist（侘寂与禅意） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist（有机雾林） | Crimson Eclipse（战术日蚀） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage（极光频谱与音频） | Tokyo Sakura（东京樱春） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost（磨砂玻璃） | ROG Cyber-HUD（遥测驾驶舱） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial（瑞士排版网格） | Retro Terminal（CRT 大型机） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float（悬浮岛屿） | macOS Dock（底部程序坞） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark（零干扰隐身） | Blueprint Cyanotype（CAD 蓝图） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137（车库与多元宇宙） | Baphomet Sigil（赫尔墨斯圣坛） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe（天文时计台） | Radar Sonar（深海 PPI 声呐） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper（折纸导轨与 φ） | Synthwave Tape（Hi-Fi 卡座与 PipeWire VU） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef（深海发光珊瑚） | 自适应 Soberano Studio（`soberano-theme-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 套内置主题 + 官方 GitHub 商店（`ViniciusPHDU20/soberano-themes` · `v3.2.1`）25 套按需下载并经 SHA-256 校验的多边缘架构 —— 48 款不同的 Arch 官方字体、48 套专属矢量光标（`Hyprcursor` + `Xcursor`），零素材复用；所有截图均来自真实会话，无任何效果图。**
> 按 **`Super + Ctrl + B`** 或在终端运行 **`soberano-theme`** 打开原生 GTK4 工作室（**主题**、**状态栏 · 26**、**锁屏 · 23**、**商店 · GitHub** 四大标签页），一键同步壁纸、26 种状态栏布局、字体、Matugen 配色、自适应 GLSL 300 es 着色器、动画曲线、双模式光标、SVG 徽章与 10 声道 Opus DSP 音效包，全程无常驻 Python。

### 每套主题专属交互音效

每套主题自带 10 种独立合成乐器音效（非同一采样简单变调），通过谐波与包络塑造截然不同的听觉质感。

| 事件 | 触发时机 |
| :--- | :--- |
| `theme` | 切换主题 |
| `open` / `close` | 打开 / 关闭窗口 |
| `workspace` | 切换工作区 |
| `notify` | Wayle 通知 |
| `error` | 窗口请求注意 |
| `volume` / `mute` | 音量按键 |
| `shot` | 截图 |
| `lock` | 锁定会话 |

原生 Rust 守护进程（`scripts/soberano-soundd-rs`）以**事件推送**模式直连 Hyprland `.socket2.sock`：**空闲 0 次唤醒/秒**、响应 <1 ms、**空闲 0.0% CPU**、**~0.5–1.5 MB PSS**，无轮询、无 Python。全屏游戏或视频时自动静音环境事件；显式操作（音量、静音、截图、锁屏）始终响应。按 `pw-play` → `paplay` → `ffplay` 顺序播放，使用 `scripts/soberano-sounds-gen-rs` 可在约 0.51 秒内重新生成并按 EBU R128 `loudnorm` 标准化。控制方式：`Super + Alt + M` 或 `soberano-sounds`，配置持久化在 `~/.config/soberano/sound.conf`。

---

## 原生工作区总览

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Soberano 原生工作区总览与实时缩略图" width="100%">
</p>

`Super + A` 打开基于 GTK4 + `wlr-layer-shell` 的工作区网格（`tools/soberano-overview-rs`），通过 `ext-image-copy-capture` 每 ~700 ms 采集**实时**窗口缩略图，无需 `grim` 或 Web 运行时：

- **拖拽移动**：拖动缩略图到另一工作区即可移动窗口，拖出网格自动弹回。
- **键鼠操作**：方向键导航、`Enter` 聚焦、`Esc` 关闭，左键切换工作区、中键关闭窗口。
- **实时配色与低占用**：每次打开直接读取 Matugen 缓存；私有内存 ~38 MB（79 MB PSS），关闭后空闲 `SOBERANO_OVERVIEW_IDLE` 秒（默认 120）自动退出释放全部内存，下次冷启动仅 ~330 ms。

## 原生工具套件

以下界面全部为原生 Rust 二进制（GTK4 + `gtk4-layer-shell` 或 `wgpu` + `glyphon`），零 Electron、零 Qt WebEngine、零 Python。常驻打开的面板（`soberano-audio`、`soberano-sysup-rs`、`wallpaper-picker-rs`、`display-picker-rs`）通过 inotify（`gio::FileMonitor`）实时跟随主题与亮暗模式热更新。

| Soberano Studio — Biolum Reef（23 主题 · 26 状态栏） | Soberano Studio — Origami Paper（0px 折纸几何） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| `状态栏 · 26` 标签页（实时 Cairo 预览） | `商店 · GitHub` 标签页（25 套 SHA-256 主题） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| PipeWire 音频管理器（`soberano-audiod-rs`） | 原生 `ext-session-lock-v1` 锁屏（`soberano-lock-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| 更新中心与自主模式（`soberano-sysup-rs`） | 自适应仪表盘（`soberano-dashboard-rs` · 3×2 网格） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| 壁纸库（201 张静态 + 动态引擎） | 内置 Steam 创意工坊（`AppID 431960` + 二维码登录） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| 快捷键 HUD（`soberano-keybinds-rs`） | 工作区总览（`soberano-overview-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

### 快速演示指南

| 功能 | 打开方式 | 展示亮点 |
| :--- | :--- | :--- |
| **48 主题 + 26 状态栏 + 锁屏 + 商店** | `Super + Ctrl + B` | 在暗色、亮色（`Yamanote Shinjuku`、`E-Ink Broadsheet`）与游戏主题间瞬间切换；**`锁屏 · 23`** 标签页可单独指定锁屏主题 |
| **PipeWire 音频管理器** | `Super + Alt + O` | 创建虚拟声道（游戏/音乐/语音）、按规则路由应用、创建混音虚拟麦克风与 TOML 场景 — 彻底取代 `pavucontrol` |
| **更新中心与自主模式** | `Super + Alt + U` 或点击状态栏 | 选择构建模式（`fast`/`aur`/`source`）、无密码仅更新 Soberano，或开启**自主模式**（1 次密码、无通配符 `visudo`、游戏/电池自动延后） |
| **原生锁屏** | `Super + L` | `ext-session-lock-v1`（`wgpu` + `glyphon`）、**23 套 60 FPS GPU 实时架构与专属 DSP `.opus` 音效**（12 层 WGSL、3D 视差 + `wl_pointer` 光标聚光、自动衔接 Wallpaper Engine）、32-tap 模糊与 fail-closed PAM — 取代 `hyprlock` |
| **壁纸与 Steam 创意工坊** | `Super + W` | 本地壁纸库 + **Steam 创意工坊**（手机扫码免密登录、`SFW`/`18+`/分辨率筛选，`165 Hz` 显示器满跑 `165 fps`） |
| **实时总览** | `Super + A` | `ext-image-copy-capture` 实时窗口缩略图与跨工作区拖拽 |
| **GameMode 与 S4 休眠** | `Super + G` / 仪表盘 | `immediate` 撕裂低延迟、PipeWire `256` 帧、退出自动恢复 Wallpaper Engine、`3×2` 电源面板支持 `休眠` / `混合睡眠` |
| **快捷键与遥测** | `Super + K` / 点击 CPU-RAM | 实时搜索快捷键，直读 `/proc` 与 `statvfs`，关闭后零内存占用 |

---

## 架构亮点

- **硬件自检 TUI 安装器（`dialog`）**：自动识别 GPU（NVIDIA/AMD/Intel/VM）、CPU 微架构（`znver5`、`alderlake`、`skylake` 等）与笔记本触控板，自动配置 `CFLAGS="-march=native -O3 -pipe -fno-plt"` 与防 OOM `MAKEFLAGS`。
- **更新中心与自主模式（`soberano-sysup-rs`）**：统一 `~/.config/soberano/system.conf`（`fast`/`aur`/`source`），支持无 `sudo` 更新 Soberano、定时策略（`Manual`/`Auto 2h`/`Daily HH:MM`）与可选 **Headless 自主模式**。
- **Wayle Shell + 48 套完整主题**：23 内置 + 25 商店（SHA-256）、26 状态栏预设、48 款 Arch 官方字体、48 双模式光标与 480 个 `.opus` DSP 音效。
- **原生 PipeWire 音频与锁屏**：`soberano-audiod`（无头守护进程 `2.6 MB PSS`，0 个 GTK 库）+ GUI 取代 `pavucontrol`；`soberano-lock-rs` 取代 `hyprlock`；`soberano-cleanup-legacy.sh` 在验证替代品健康后才安全移除旧包。
- **Matugen 配色与 GLSL 着色器**：实时 Material Design 3 提取（`Super + Alt + B`）、亮色同步（`matugen_light`）与 19 个 `#version 300 es` 着色器（`Super + Alt + S`）。

---

## 为何选择 Rust 而非 Electron 或 JavaScript

基于 JS/GJS/Electron 的桌面外壳需要全天候运行虚拟机。在 Soberano 中，状态栏（[`wayle-rs/wayle`](https://github.com/wayle-rs/wayle)）及本仓库全部 **20 个 Rust crates**（**19 个原生二进制** + `soberano-theme-style` 库 + `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` 垫片，详见 [`tools/README.md`](../../tools/README.md)）均直接与 Wayland、Hyprland、PipeWire、D-Bus、`/sys` 和 `/proc` 通信，运行时零 `jq`，可通过 `./bench/run.sh` 随时在本机复现基准测试。

| 指标 | 传统方案（Noctalia / AGS / Electron） | Soberano 架构（Wayle + 原生 Rust） |
| :--- | :--- | :--- |
| **语言与运行时** | JavaScript / GJS / V8 | **Rust（原生 LLVM 机器码）** |
| **内存占用** | 350 MB – 850 MB | **~56 MB 私有 / ~154 MB PSS**（降低 >55%） |
| **输入延迟与掉帧** | 较高（GC 停顿与 JSON 序列化） | **零停顿（确定性 144Hz+ 帧节奏）** |
| **窗口拖拽与 UI** | 指针拖影明显 | **GPU 硬件加速（`WindowHandle`）** |
| **硬件优化** | 通用解释字节码 | **本机指令集（`-C target-cpu=native`、AVX-512）** |
| **稳定性** | 运行时 / `node_modules` 崩溃 | **内存安全、无空指针、静态二进制** |

---

## 组件栈

| 组件 | 二进制 | 核心职责 |
| :--- | :--- | :--- |
| **合成器** | `Hyprland` (`hyprland.lua`) | 100% 原生 Lua 配置的 Wayland 窗口管理器（`144Hz`、VRR、Direct Scanout） |
| **桌面栏** | `wayle` (`wayle-bin`) | 状态栏、通知中心、OSD、CAVA、音频、网络、天气与原生 Matugen |
| **总览** | `soberano-overview-rs` | 实时缩略图工作区网格与拖拽（GTK4 + layer-shell） |
| **配色引擎** | `matugen` (`matugen-bin`) | Material Design 3 同步 Wayle、Hyprland、Kitty、Fuzzel、Btop 与 GTK3/4 |
| **应用启动器** | `fuzzel` | 极轻量 C 语言 Wayland 启动器，动态跟随 Matugen |
| **壁纸引擎** | `awww` (`awww-daemon`) | 144 FPS 顺滑切换（~2.7 MB 内存） |
| **终端与监控** | `kitty` + `btop` | 实时同步 Matugen 模板 |
| **自动更新** | `soberano-update` | Git 持续同步 + systemd 定时器 + `soberano-doctor` |

---

## 运行架构流（v2.3.2）

整个会话仅常驻 **5 个进程**（`Hyprland`、`wayle`、`soberano-soundd-rs`、`soberano-wallpaper-watcher-rs`、`soberano-audiod`），其余工具全部按需启动、关闭即归还 100% 内存：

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

### 版本演进亮点（`v2.3.2` → `v2.1.4`）
- **`v2.3.2`**：`soberano-lock-rs` 升级为 **23 套 60 FPS GPU 实时锁屏架构**（12 层 WGSL、3D 视差 + `wl_pointer` 光标光效、32-tap Vogel 模糊、自动播放 **Wallpaper Engine** 视频或 3D/Web 帧）、**23 套专属 `.opus` DSP 音效**（`lock`/`key`/`error`/`open`，经 `pw-play -P` 播放）以及 Studio 新增 **`锁屏 · 23`** 标签页（23 个 1:1 Cairo 缩略图与独立 `Sound: ON/OFF` 开关）。
- **`v2.3.1`**：可选 **Headless 自主模式**（`soberano-sysup-helper` + 无通配符 `visudo` + 游戏/电池保护）、全套 GTK4 面板 inotify 实时热更新，并通过纯净 **Arch Linux（`24/24 PASS`）** 与 **CachyOS（`26/26 PASS`）** KVM 虚拟机端到端验证。
- **`v2.3.0`**：原生 `soberano-lock-rs`、`soberano-audiod`（`2.6 MB PSS`）+ `soberano-audiod-rs`、`soberano-sysup-rs`、`soberano-cleanup-legacy.sh`，以及 `eglSwapInterval(0)` 在 `165 Hz` 屏幕稳跑 `165 swaps/s`。
- **`v2.2.3` – `v2.1.4`**：内置 **Steam 创意工坊**（扫码登录与 `SFW`/`18+` 筛选）、多硬件自适应 S4 休眠（Limine/GRUB/systemd-boot/Btrfs/ZRAM/NVIDIA）、极限低输入延迟（`immediate = true`、PipeWire `256` 帧）、退出 GameMode 自动 `--live-restore`、Wave 2 的 20 套架构（含 7 套亮色主题 + 6 套 Valve 宇宙 + 7 套模拟/CRT）、SHA-256 商店更新与零 `jq` 运行时。

---

## 安装方式

### 1. 一键安装（Arch Linux 与 CachyOS）
直接在 TTY 的 `bash`、`zsh`、`fish`（CachyOS 默认）或 `sh` 中运行。引导脚本会先校验 GitHub 标签与锁定提交哈希再启动 `install.sh`：

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

仅执行硬件诊断而不改动任何文件（`--dry-run`）：

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> 安装程序通过 `pacman -T` 识别已有虚拟包提供者（如 CachyOS 的 `jack2`、`rustup`、`NVIDIA-MODULE`），避免 `--noconfirm` 下的包冲突。

### 2. 通过 Git 手动安装

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # 安全模拟（dry-run）
./install.sh          # 正式安装
```

### 3. 纯净 KVM 虚拟机自动化 QA（Arch + CachyOS）

```bash
./tools/qa-vm.sh --static-only        # 本地静态检查（无需虚拟机）
./tools/qa-vm.sh --distro arch        # 一次性 Arch Linux 虚拟机
./tools/qa-vm.sh --distro cachyos     # 一次性 CachyOS 虚拟机
./tools/qa-vm.sh --distro both        # 双发行版完整测试套件
```

---

## 更新中心与自主模式

通过 `Super + Alt + U`、左键点击状态栏更新按钮或在 Fuzzel 中启动 **Soberano Update**（`soberano-sysup-rs`）：

- **统一构建配置（`~/.config/soberano/system.conf`）**：`fast`（便携二进制）、`aur`（部分本机编译）或 `source`（`pkgctl`/`makepkg -march=native`）。
- **仅更新 Soberano（免 `sudo`）** 或 **全部更新**，支持 **手动 / 自动 2h / 每日 HH:MM**。
- **Headless 自主模式（可选，仅需 1 次密码）**：安装 `/usr/local/libexec/soberano-sysup-helper`、无通配符 `/etc/sudoers.d/50-soberano-sysup`（经 `visudo -cf` 校验）与 `soberano-sysup-auto.timer`，游戏/全屏/电池自动延后，绝不自动重启，支持一键撤销。
- **命令行**：
  ```bash
  soberano-update              # 仅更新 Soberano（无需 sudo）
  soberano-sysup --cli         # TTY 交互菜单
  soberano-sysup --auto-status # 查看自主模式状态
  ```

---

## 核心快捷键

| 快捷键 | 功能 |
| :--- | :--- |
| `Super + Enter` | 打开 Kitty 终端 |
| `Super + Q` / `Super + Shift + Q` | 关闭聚焦窗口 / 强制结束进程 |
| `Super + D` | 应用启动器（Fuzzel） |
| `Super + Space` | 切换浮动 / 平铺窗口 |
| `Super + Shift + S` / `Print` | Swappy 区域截图编辑 |
| `Super + Print` / `Super + Shift + Print` | 全屏截图 / 区域直拷贝到剪贴板 |
| `Super + A` | 工作区实时总览 |
| `Super + W` / `Super + Shift + W` / `Super + Alt + W` | 壁纸库与 Steam 创意工坊 / 动态壁纸 / 随机壁纸 |
| `Super + Ctrl + B` | Soberano Studio（23 主题、26 状态栏、锁屏与商店） |
| `Super + Alt + M` / `O` / `U` | 音效控制 / PipeWire 音频管理 / 更新中心 |
| `Super + Alt + B` / `S` / `A` | Matugen 配色 / GLSL 着色器 / 动画曲线 |
| `Super + V` | 剪贴板历史（`cliphist` + `fuzzel`） |
| `Super + G` / `Super + F1` | 竞技 GameMode |
| `Super + Shift + P` / `F2` / `Shift + E` | 电源模式菜单 / 快速节能 Eco |
| `Super + M` / `Super + K` | 显示器与刷新率管理 / 快捷键 HUD |
| `Super + S` / `Super + Ctrl + S` | 显示 / 移入隐藏工作区（Scratchpad） |
| `Super + C` / `E` / `B` / `L` | 计算器 / 文件管理器 / 浏览器 / 锁定会话 |

个人覆盖配置保存在 Git 忽略的 `config/hypr/config/user_binds.lua`、`user_variables.lua` 和 `user_rules.lua` 中，升级零冲突。

---

## 电源配置文件（CPU + GPU）

`scripts/soberano-power-profile.sh`（底层由零依赖 Rust 二进制 `scripts/soberano-power-rs`、`flock` 锁与 `/usr/local/libexec/soberano-power-helper` 驱动）按真实驱动选择调频策略，并逐核读取 `cpuinfo_min_freq`/`cpuinfo_max_freq`（安全兼容 Intel 大小核）：

```bash
soberano-power-profile.sh --menu | --eco | --balanced | --compute | --toggle-eco | --status | --probe | --dry-run
```

| 驱动 | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave`（静态下限） | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## 项目结构

```text
soberano/
├── assets/screenshots/     # 桌面、总览与原生工具实机截图
├── bench/run.sh            # 本地可复现基准测试（PSS/RSS/Private + IPC 延迟）
├── config/                 # hypr (Lua)、wayle、matugen、fuzzel、kitty、btop、systemd、fish
├── docs/i18n/              # 8 种语言 README 本地化文档
├── scripts/                # 19 个原生 Rust 二进制、125 Hz LWE 垫片与兼容脚本
├── tools/                  # 20 个 Rust crates（0% Python）+ tools/README.md
├── migrations/             # 版本化幂等迁移脚本（0001–0006）
├── sounds/themes/          # 23 套主题 × 10+ 音效（.opus 48 kHz 单声道 loudnorm）
├── wallpapers/             # 精选动态配色壁纸库（.webp）
└── install.sh              # 硬件自检交互式 TUI 安装器
```

---

## 许可证

本仓库代码基于 **MIT 许可证**开源 —— 全文见 [`LICENSE`](../../LICENSE)。`wallpapers/` 目录下的图片归原版权方所有，不适用 MIT 许可。

---

<p align="center">
  <b>Soberano</b> • 面向 Arch Linux &amp; CachyOS 的 Rust Wayland 桌面
</p>
