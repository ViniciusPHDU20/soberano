# Soberano — Rust 製 Wayland デスクトップ

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.pt-BR.md">Português (BR)</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <b>日本語</b> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Soberano デスクトップ: Hyprland、Wayle バー、Matugen" width="100%">
</p>

**Arch Linux** および **CachyOS** 向けの軽量・モジュラー・超高速デスクトップアーキテクチャです。**Hyprland（ネイティブ Lua）**、**Wayle Shell（Rust/GTK4 製 `wayle-bin`）**、**Matugen（Material Design 3）**、**Fuzzel**、**awww** を基盤にゼロから構築されています。ワークスペースオーバービューも GTK4 + `wlr-layer-shell` を用いて本リポジトリ内の Rust でネイティブ実装されています。

---

## ビジュアルギャラリー＆プリセット

**Soberano** は Material Design 3 と統合されたレスポンシブなテーマエンジンを備えています。テーマを切り替えると、Wayle バー、ダッシュボード、Hyprland、Kitty、Fuzzel、Btop、GTK、デュアルカーソル、操作サウンドパックまでミリ秒単位で一括適応します。

| Nordic Slate（集中＆コード） | Cyberpunk Glow（サイバーパンクネオン） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet（ソフトパステル） | Japanese Minimalist（侘び寂び＆禅） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist（オーガニック霧） | Crimson Eclipse（タクティカル日食） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage（スペクトラム＆オーディオ） | Tokyo Sakura（東京の春） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost（すりガラス） | ROG Cyber-HUD（テレメトリ） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial（タイポグラフィグリッド） | Retro Terminal（CRT メインフレーム） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float（フローティングアイランド） | macOS Dock（下部ドック） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark（ゼロディストラクション） | Blueprint Cyanotype（CAD 図面） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137（ガレージ＆マルチバース） | Baphomet Sigil（ヘルメス祭壇） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe（天文時計台） | Radar Sonar（深海 PPI ソナー） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper（折り紙レール＆φ） | Synthwave Tape（Hi-Fi デッキ＆PipeWire VU） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef（深海発光サンゴ） | アダプティブ Soberano Studio（`soberano-theme-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

> [!TIP]
> **23 種類の内蔵バンドル ＋ 公式 GitHub ストア（`ViniciusPHDU20/soberano-themes` · `v3.2.1`）による SHA-256 検証済み 25 種のマルチエッジ設計 — Arch 公式フォント 48 種、専用ベクターカーソル 48 種（`Hyprcursor` + `Xcursor`）、使い回しゼロ。すべて実セッションのスクリーンショットです。**
> **`Super + Ctrl + B`** または **`soberano-theme`** でネイティブ GTK4 スタジオ（**テーマ**、**バー · 26**、**ロック · 23**、**ストア · GitHub**）を開き、壁紙・26 種の Wayle バーレイアウト・フォント・Matugen 配色・GLSL 300 es シェーダー・アニメーション・デュアルカーソル・SVG エンブレム・10 種の Opus DSP サウンドを Python 常駐なしで一括適用できます。

### テーマ別インタラクティブサウンド

各バンドルには 10 種類の独立シンセサイザー音源が含まれており、単なるピッチ変更ではなく倍音構成やエンベロープから異なる楽器として合成されます。

| イベント | トリガー |
| :--- | :--- |
| `theme` | テーマ切り替え |
| `open` / `close` | ウィンドウの開閉 |
| `workspace` | ワークスペース移動 |
| `notify` | Wayle 通知 |
| `error` | アテンション要求 |
| `volume` / `mute` | 音量キー操作 |
| `shot` | スクリーンショット |
| `lock` | セッションロック |

ネイティブ Rust デーモン（`scripts/soberano-soundd-rs`）は Hyprland の `.socket2.sock` に**イベントプッシュ**で直結し、**アイドル時 0 wakeup/s**・応答 <1 ms・**アイドル CPU 0.0%**・**~0.5–1.5 MB PSS** で動作します。フルスクリーン（ゲーム・動画）中は環境音を自動ミュートし、明示操作は常に再生します。`pw-play` → `paplay` → `ffplay` のフォールバックに対応し、`scripts/soberano-sounds-gen-rs` で約 0.51 秒で再生成・EBU R128 `loudnorm` 正規化できます。設定は `Super + Alt + M` または `soberano-sounds`（`~/.config/soberano/sound.conf`）。

---

## ネイティブ・ワークスペースオーバービュー

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="ライブサムネイル付き Soberano ワークスペースオーバービュー" width="100%">
</p>

`Super + A` で GTK4 + `wlr-layer-shell` 製のワークスペースグリッド（`tools/soberano-overview-rs`）を開きます。`ext-image-copy-capture` により ~700 ms ごとに**ライブ**サムネイルを取得し、`grim` や Web ランタイムは不要です。

- **ドラッグ＆ドロップ**: サムネイルを別タイルへドラッグしてウィンドウ移動、グリッド外にドロップで元の位置へ復帰。
- **キーボード＆マウス**: 矢印で移動、`Enter` でフォーカス、`Esc` で終了、左クリックで切替、中クリックでウィンドウ終了。
- **ライブパレット＆省メモリ**: 毎回 Matugen キャッシュを反映。プライベートメモリ ~38 MB（79 MB PSS）、閉じた状態が `SOBERANO_OVERVIEW_IDLE` 秒（既定 120）続くと自動終了してメモリを全解放し、次回コールド起動も ~330 ms です。

## ネイティブツール群

以下の画面はすべて Rust ネイティブバイナリ（GTK4 + `gtk4-layer-shell` または `wgpu` + `glyphon`）であり、Electron・Qt WebEngine・Python は一切不使用です。開いたままのパネル（`soberano-audio`、`soberano-sysup-rs`、`wallpaper-picker-rs`、`display-picker-rs`）も inotify（`gio::FileMonitor`）によりテーマ変更やライト/ダーク切替へ即座に追従します。

| Soberano Studio — Biolum Reef（23 テーマ · 26 バー） | Soberano Studio — Origami Paper（0px ジオメトリ） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| `Bars · 26` タブ（ライブ Cairo プレビュー） | `Store · GitHub` タブ（SHA-256 検証済み 25 テーマ） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| PipeWire オーディオ管理（`soberano-audiod-rs`） | ネイティブ `ext-session-lock-v1` ロック画面（`soberano-lock-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| アップデートセンター＆自律モード（`soberano-sysup-rs`） | アダプティブダッシュボード（`soberano-dashboard-rs` · 3×2） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| 壁紙ライブラリ（201 点＋ライブエンジン） | 統合 Steam ワークショップ（`AppID 431960` ＋ QR ログイン） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| ショートカット HUD（`soberano-keybinds-rs`） | ワークスペースオーバービュー（`soberano-overview-rs`） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

### クイックデモガイド

| 機能 | 開き方 | 見どころ |
| :--- | :--- | :--- |
| **48 テーマ + 26 バー + ロック + ストア** | `Super + Ctrl + B` | ダーク・ライト（`Yamanote Shinjuku`、`E-Ink Broadsheet`）・ゲーム系を一括切替。**`Lock · 23`** タブでロック画面だけ別テーマも指定可能 |
| **PipeWire オーディオ管理** | `Super + Alt + O` | 仮想チャンネル（ゲーム・音楽・通話）、アプリ別ルーティング、ミックス対応仮想マイク、TOML シーン — `pavucontrol` を完全置換 |
| **アップデート＆自律モード** | `Super + Alt + U` またはバーのボタン | プロファイル（`fast`/`aur`/`source`）、パスワード不要の **Soberano のみ更新**、または **自律モード**（1 回認証・ワイルドカードなし `visudo`・ゲーム/バッテリー時は自動延期） |
| **ネイティブロック画面** | `Super + L` | `ext-session-lock-v1`（`wgpu` + `glyphon`）、**23 種の 60 FPS GPU ライブ表現とテーマ別 DSP `.opus` 音声**（12 層 WGSL・3D パララックス＋`wl_pointer` カーソル光・Wallpaper Engine 自動連携）、32-tap ブラー＆fail-closed PAM — `hyprlock` を完全置換 |
| **壁紙＆Steam ワークショップ** | `Super + W` | ローカル壁紙＋QR ログイン対応 **Steam ワークショップ**（`SFW`/`18+`/解像度フィルタ、`165 Hz` で `165 fps` 安定） |
| **ライブオーバービュー** | `Super + A` | `ext-image-copy-capture` による実時間サムネイルとワークスペース間ドラッグ |
| **GameMode＆S4 ハイバネーション** | `Super + G` / ダッシュボード | `immediate` ティアリング、PipeWire `256` フレーム、終了時 Wallpaper Engine 自動復帰、`3×2` 電源グリッドの `休止` / `ハイブリッドスリープ` |
| **ショートカット＆テレメトリ** | `Super + K` / CPU-RAM クリック | 高速検索 HUD と `/proc`・`statvfs` 直接読み取り（閉鎖時 RAM 0%） |

---

## アーキテクチャの特長

- **ハードウェア自動検出 TUI インストーラー（`dialog`）**：GPU（NVIDIA/AMD/Intel/VM）、CPU マイクロアーキテクチャ（`znver5`、`alderlake`、`skylake` など）、ノート PC ジェスチャーを自動検出し、`CFLAGS="-march=native -O3 -pipe -fno-plt"` と Anti-OOM `MAKEFLAGS` を構成。
- **アップデートセンター＆自律モード（`soberano-sysup-rs`）**：`~/.config/soberano/system.conf`（`fast`/`aur`/`source`）を統合し、無パスワード Soberano 更新、スケジュール（`Manual`/`Auto 2h`/`Daily HH:MM`）、オプトイン **Headless 自律モード** を提供。
- **Wayle Shell + 48 フルテーマ**：内蔵 23 種 + GitHub ストア 25 種（SHA-256）、バープリセット 26 種、Arch 公式フォント 48 種、デュアルカーソル 48 種、DSP `.opus` 480 音。
- **ネイティブ PipeWire 音声＆ロック画面**：`soberano-audiod`（ヘッドレス `2.6 MB PSS`、GTK ライブラリ 0）＋ GUI が `pavucontrol` を置換、`soberano-lock-rs` が `hyprlock` を置換、`soberano-cleanup-legacy.sh` が健全性検証後に旧パッケージを安全削除。
- **Matugen パレット＆GLSL シェーダー**：リアルタイム Material Design 3 抽出（`Super + Alt + B`）、ライトテーマ同期（`matugen_light`）、19 種の `#version 300 es` シェーダー（`Super + Alt + S`）。

---

## Electron / JavaScript ではなく Rust を選ぶ理由

JS/GJS/Electron ベースのシェルは常に仮想マシンを常駐させます。Soberano はアップストリームの [`wayle-rs/wayle`](https://github.com/wayle-rs/wayle) と本リポジトリの **20 Rust クレート**（**19 バイナリ** ＋ `soberano-theme-style` ＋ `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` シム — 詳細は [`tools/README.md`](../../tools/README.md)）すべてがネイティブ Rust で Wayland・Hyprland・PipeWire・D-Bus・`/sys`・`/proc` と直接対話し、実行時 `jq` ゼロを実現しています。`./bench/run.sh` で実機ベンチマークを再現可能です。

| 指標 | 従来スタック（Noctalia / AGS / Electron） | Soberano 構成（Wayle + ネイティブ Rust） |
| :--- | :--- | :--- |
| **言語・ランタイム** | JavaScript / GJS / V8 | **Rust（LLVM ネイティブコード）** |
| **RAM 消費量** | 350 MB – 850 MB | **プライベート ~56 MB / PSS ~154 MB**（55% 以上削減） |
| **入力遅延・フレーム落ち** | 大（GC 停止・JSON 処理） | **ゼロ（決定論的 144Hz+ フレームペーシング）** |
| **ウィンドウドラッグ＆UI** | カーソル遅延が目立つ | **GPU ハードウェア加速（`WindowHandle`）** |
| **ハードウェア最適化** | 汎用バイトコード | **ネイティブ最適化（`-C target-cpu=native`、AVX-512）** |
| **安定性** | ランタイム / `node_modules` 障害 | **メモリ安全・ヌルポインタなし・静的バイナリ** |

---

## コンポーネント構成

| コンポーネント | バイナリ | 主な役割 |
| :--- | :--- | :--- |
| **コンポジタ** | `Hyprland` (`hyprland.lua`) | 100% ネイティブ Lua 設定の Wayland WM（`144Hz`、VRR、Direct Scanout） |
| **デスクトップシェル** | `wayle` (`wayle-bin`) | バー、通知、OSD、CAVA、オーディオ、ネットワーク、天気、Matugen 統合 |
| **オーバービュー** | `soberano-overview-rs` | ライブサムネイル付きワークスペースグリッド（GTK4 + layer-shell） |
| **カラーエンジン** | `matugen` (`matugen-bin`) | Material Design 3 配色を Wayle・Hyprland・Kitty・Fuzzel・Btop・GTK へ同期 |
| **ランチャー** | `fuzzel` | Matugen 連動の超軽量 C 製 Wayland ランチャー |
| **壁紙エンジン** | `awww` (`awww-daemon`) | 144 FPS の滑らかな壁紙切替（~2.7 MB RAM） |
| **端末・モニター** | `kitty` + `btop` | Matugen テンプレートでリアルタイム連動 |
| **自動更新** | `soberano-update` | Git 継続同期 ＋ systemd タイマー ＋ `soberano-doctor` |

---

## 実行フロー（v2.3.2 アーキテクチャ）

セッション全体で常駐するのは **5 プロセスのみ**（`Hyprland`、`wayle`、`soberano-soundd-rs`、`soberano-wallpaper-watcher-rs`、`soberano-audiod`）。それ以外のツールはオンデマンド起動し、閉じるとメモリを 100% 返却します。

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

### バージョン履歴ハイライト（`v2.3.2` → `v2.1.4`）
- **`v2.3.2`**：`soberano-lock-rs` に **60 FPS GPU ライブ設計 23 種**（12 層 WGSL・3D パララックス＋`wl_pointer` スポットライト・32-tap Vogel ブラー・**Wallpaper Engine** 自動動画/フレーム連動）、**23 テーマ専用 `.opus` DSP サウンド**（`lock`/`key`/`error`/`open`、`pw-play -P` 再生）、Studio の **`Lock · 23`** タブ（1:1 Cairo サムネイル＆`Sound: ON/OFF`）を搭載。
- **`v2.3.1`**：オプトイン **Headless 自律モード**（`soberano-sysup-helper` ＋ワイルドカードなし `visudo` ＋ゲーム/バッテリー保護）、全 GTK4 パネルの inotify ライブ再読込、クリーン KVM VM での **Arch Linux（`24/24 PASS`）**・**CachyOS（`26/26 PASS`）** E2E 検証。
- **`v2.3.0`**：ネイティブ `soberano-lock-rs`、`soberano-audiod`（`2.6 MB PSS`）＋ `soberano-audiod-rs`、`soberano-sysup-rs`、`soberano-cleanup-legacy.sh`、`165 Hz` で `165 swaps/s` を実現する `eglSwapInterval(0)`。
- **`v2.2.3` – `v2.1.4`**：QR ログイン対応 **Steam ワークショップ**（`SFW`/`18+` フィルタ）、マルチハードウェア S4 ハイバネーション（Limine/GRUB/systemd-boot/Btrfs/ZRAM/NVIDIA）、超低入力遅延（`immediate = true`、PipeWire `256` フレーム）、GameMode 後の `--live-restore`、Wave 2 の 20 種（ライト 7 種＋Valve 6 種＋アナログ/CRT 7 種）、SHA-256 ストア更新、実行時 `jq` 完全排除。

---

## インストール方法

### 1. クイックインストール（1 コマンド — Arch Linux＆CachyOS）
TTY 上の `bash`、`zsh`、`fish`（CachyOS 標準）、`sh` でそのまま動作します。ブートストラップは GitHub のタグと固定コミットハッシュを検証してから `install.sh` を実行します。

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

パッケージやファイルを一切変更せずハードウェア診断のみ実行（`--dry-run`）：

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> `pacman -T` で既存プロバイダ（CachyOS の `jack2`、`rustup`、`NVIDIA-MODULE` 等）を尊重するため、`--noconfirm` 時のパッケージ競合を防止します。

### 2. Git からの手動インストール

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # 安全なシミュレーション（dry-run）
./install.sh          # 本インストール
```

### 3. クリーン VM 自動 QA（Arch + CachyOS）

```bash
./tools/qa-vm.sh --static-only        # ローカル静的検証（VM 不要）
./tools/qa-vm.sh --distro arch        # 使い捨て Arch Linux VM
./tools/qa-vm.sh --distro cachyos     # 使い捨て CachyOS VM
./tools/qa-vm.sh --distro both        # 両ディストロ完全テスト
```

---

## アップデートセンター＆自律モード

**Soberano Update**（`Super + Alt + U`、バーの更新ボタン左クリック、または Fuzzel）はシステムとプロジェクト更新を 1 つの GTK4 パネル（`soberano-sysup-rs`）に統合します。

- **統合プロファイル（`~/.config/soberano/system.conf`）**：`fast`（ポータブルバイナリ）、`aur`（一部ネイティブビルド）、`source`（`pkgctl`/`makepkg -march=native`）。
- **Soberano のみ（`sudo` 不要）** と **すべて更新**、スケジュール（**手動 / 2 時間毎 / 毎日 HH:MM**）。
- **Headless 自律モード（オプトイン・初回 1 回認証）**：`/usr/local/libexec/soberano-sysup-helper`、ワイルドカードなし `/etc/sudoers.d/50-soberano-sysup`（`visudo -cf` 検証済み）、`soberano-sysup-auto.timer` を導入。ゲーム・フルスクリーン・バッテリー駆動中は自動延期、自動再起動なし、1 クリックで完全解除可能。
- **CLI**：
  ```bash
  soberano-update              # Soberano のみ更新（sudo 不要）
  soberano-sysup --cli         # TTY インタラクティブメニュー
  soberano-sysup --auto-status # 自律モード状態確認
  ```

---

## 主なキーボードショートカット

| ショートカット | 動作 |
| :--- | :--- |
| `Super + Enter` | Kitty ターミナルを起動 |
| `Super + Q` / `Super + Shift + Q` | ウィンドウを閉じる / アクティブプロセス強制終了 |
| `Super + D` | アプリランチャー（Fuzzel） |
| `Super + Space` | フローティング / タイリング切替 |
| `Super + Shift + S` / `Print` | Swappy 範囲スクリーンショット |
| `Super + Print` / `Super + Shift + Print` | 全画面キャプチャ / 範囲を即クリップボードコピー |
| `Super + A` | ワークスペースオーバービュー（ライブサムネイル） |
| `Super + W` / `Super + Shift + W` / `Super + Alt + W` | 壁紙＆Steam ワークショップ / ライブ壁紙 / ランダム壁紙 |
| `Super + Ctrl + B` | Soberano Studio（23 テーマ・26 バー・ロック・ストア） |
| `Super + Alt + M` / `O` / `U` | サウンド / PipeWire オーディオ / アップデートセンター |
| `Super + Alt + B` / `S` / `A` | Matugen スキーム / GLSL シェーダー / アニメーション |
| `Super + V` | クリップボード履歴（`cliphist` + `fuzzel`） |
| `Super + G` / `Super + F1` | 競技向け GameMode |
| `Super + Shift + P` / `F2` / `Shift + E` | 電源プロファイル / クイック Eco |
| `Super + M` / `Super + K` | ディスプレイ＆Hz 管理 / ショートカット HUD |
| `Super + S` / `Super + Ctrl + S` | スクラッチパッド表示 / ウィンドウ移動 |
| `Super + C` / `E` / `B` / `L` | 電卓 / ファイル管理 / ブラウザ / セッションロック |

個人設定は Git 管理外の `config/hypr/config/user_binds.lua`、`user_variables.lua`、`user_rules.lua` に記述でき、更新時に上書きされません。

---

## 電源プロファイル（CPU + GPU）

`scripts/soberano-power-profile.sh`（依存ゼロの Rust バイナリ `scripts/soberano-power-rs`、`flock` 排他制御、`/usr/local/libexec/soberano-power-helper`）はドライバ別のガバナーとコア個別の `cpuinfo_min_freq`/`cpuinfo_max_freq`（Intel P+E ハイブリッド CPU 安全対応）を自動適用します。

```bash
soberano-power-profile.sh --menu | --eco | --balanced | --compute | --toggle-eco | --status | --probe | --dry-run
```

| ドライバ | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave`（固定下限） | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

---

## プロジェクト構成

```text
soberano/
├── assets/screenshots/     # デスクトップ・オーバービュー・ツールの実機スクリーンショット
├── bench/run.sh            # 再現可能なローカルベンチマーク（PSS/RSS/Private + IPC 遅延）
├── config/                 # hypr (Lua)、wayle、matugen、fuzzel、kitty、btop、systemd、fish
├── docs/i18n/              # 8 言語 README ローカライズ
├── scripts/                # ネイティブ Rust バイナリ 19 本、125 Hz LWE シム、互換ラッパー
├── tools/                  # 20 Rust クレート（Python 0%）+ tools/README.md
├── migrations/             # バージョン管理・冪等マイグレーション（0001–0006）
├── sounds/themes/          # 23 バンドル × 10+ イベント（.opus 48 kHz mono loudnorm）
├── wallpapers/             # 厳選ダイナミック壁紙コレクション（.webp）
└── install.sh              # ハードウェア自動検出 TUI インストーラー
```

---

## ライセンス

本リポジトリのコードは **MIT ライセンス** の下で公開されています — 全文は [`LICENSE`](../../LICENSE) をご覧ください。`wallpapers/` 内の画像は各権利者に帰属し、MIT ライセンスの対象外です。

---

<p align="center">
  <b>Soberano</b> • Arch Linux &amp; CachyOS 向け Rust 製 Wayland デスクトップ
</p>
