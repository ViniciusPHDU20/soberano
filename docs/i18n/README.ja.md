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
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Soberano デスクトップ: Hyprland、soberano-bar-rs バー、Matugen" width="100%">
</p>

**Arch Linux** と **CachyOS** 向けの**自己完結型 Rust 製 Wayland デスクトップエコシステム**です。**Hyprland（ネイティブ Lua）**、**Soberano Native Shell（`soberano-bar-rs` — 0 GTK4・0 GPU FD）**、**Matugen（Material Design 3）**、**awww**、そして **28 本の独自 Soberano Rust バイナリ（コア 27 + 任意 Soberano Steam）+ 1 つの `.so` シム**（Python 0%、実行時 `jq` 0）で構成されています。今日の Soberano はデスクトップの全層に独自ツールを提供し、**13 以上のサードパーティパッケージ**（`wayle-bin`、`nemo`、`fuzzel`、`gnome-calculator`、`grim`、`slurp`、`swappy`、`hyprpicker`、`hyprpolkitagent`、`hyprlock`、`pavucontrol`、`sddm`、`quickshell`）を置換、実測の省リソース化（シェル PSS **`-87%`〜`-92%`**・`0 GPU FD`、セッション全体 RAM **`-49.4%`**、Polkit RAM **`-95.7%`**、HUD PSS **`-73%`**、21 ツール待機時 **`0 MB`**）を達成しています。

---

## ビジュアルギャラリー＆プリセット

**Soberano** は Material Design 3 と統合されたレスポンシブなテーマエンジンを備えています。テーマを切り替えると、soberano-bar-rs バー、ダッシュボード、Hyprland、Kitty、Fuzzel、Btop、GTK、デュアルカーソル、操作サウンドパックまでミリ秒単位で一括適応します。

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
> **`Super + Ctrl + B`** または **`soberano-theme`** でフルスクリーン対応ネイティブ GTK4 スタジオ（**テーマ**、**バー · 26**、**メニュー · 20**［20 レイアウト＋11 質感］、**ロック · 23**［23 種の独立 GPU シルエット＋ログイン画面有効化］、**+ ツール · 12**［全 12 ツール計 **120 構造レイアウト＋9 質感**］、**Steam · 8**［ワンクリック有効化］、**ストア · GitHub** の 7 タブ）を開き、壁紙・26 種のバーレイアウト・フォント・Matugen 配色・GLSL 300 es シェーダー・アニメーション・デュアルカーソル・SVG エンブレム・10 種の Opus DSP サウンドを Python 常駐なしで一括適用できます。

### テーマ別インタラクティブサウンド

各バンドルには 10 種類の独立シンセサイザー音源が含まれており、単なるピッチ変更ではなく倍音構成やエンベロープから異なる楽器として合成されます。

| イベント | トリガー |
| :--- | :--- |
| `theme` | テーマ切り替え |
| `open` / `close` | ウィンドウの開閉 |
| `workspace` | ワークスペース移動 |
| `notify` | soberano-bar-rs 通知 |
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

| Soberano Welcome（`soberano-welcome-rs` · Beastie ツアー） | Soberano Welcome — フォルダ構成マップ |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files（`soberano-files-rs` · `Super + E` · GIO アイコン） | Studio `+ Tools · 12` 全画面（120 レイアウト + 9 質感） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Lock · 23` 全画面（23 種の独立 GPU シルエット） | Soberano Welcome — ライトモード＆透明性ページ |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-claro.webp" width="100%"> |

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

| ショートカット HUD（`soberano-keybinds-rs`） | オーバービュー（`soberano-overview-rs` + `--switcher`） |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| ランチャー Start トレイ（`soberano-launcher-rs` · 20 設計） | ランチャー Split-Inspector（`soberano-launcher-rs` · 11 質感） |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| ランチャー GNOME グリッド（`soberano-launcher-rs`） | ネイティブ `greetd` ログイン画面（`soberano-greeter` · 60 FPS） |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### クイックデモガイド

| 機能 | 開き方 | 見どころ |
| :--- | :--- | :--- |
| **48 テーマ + 26 バー + 20 メニュー + ロック + ストア** | `Super + Ctrl + B` | 6 タブ Studio。**`Menu · 20`** でランチャー構造と質感を即時変更、**`Lock · 23`** で独立テーマ選択や `soberano-greeter` 有効化が可能 |
| **統合ランチャー（20 レイアウト＋11 質感）** | `Super + D` / `V` / `C` | Fuzzy 検索＋頻度順、`>` アクション、**視覚クリップボード**、**関数電卓**（`DEC`/`HEX`/`BIN`）、`--dmenu` — `fuzzel` + `gnome-calculator` を置換 |
| **スクショ・Cairo 編集・11×11 スポイト** | `Print` / `Super + Shift + S` / `P` | 静止キャプチャ `zwlr-screencopy`、Cairo 編集、フローティングピン、`11×11` ルーペ — `grim`/`slurp`/`swappy`/`hyprpicker` を置換 |
| **セッション・Polkit・Alt+Tab** | `Super + X` / `Alt + Tab` | S4/電源オーバーレイ（`soberano-session-rs`）、視覚 Alt+Tab（`soberano-switcher`）、`1.09 MB PSS` Polkit（`-95.7%` 削減） |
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
- **Soberano Native Shell（`soberano-bar-rs`）+ 48 フルテーマ**：純 Rust Wayland シェル（`13.8–22.4 MB PSS`・`0 GTK4 / 0 GPU FD`、`wayle-bin` 比 `-87%〜-92%`、テーマ切替 `~328 ms`）、内蔵 23 種 + GitHub ストア 25 種（SHA-256）、バープリセット 26 種、Arch 公式フォント 48 種、デュアルカーソル 48 種、DSP `.opus` 480 音。
- **ネイティブ PipeWire 音声（`soberano-audiod`）＆ロック画面（`soberano-lock-rs`）**：`soberano-audiod`（`2.1–2.6 MB PSS`、GTK 0、10 GUI レイアウト＋9 質感、更新時のユーザー opt-out 尊重、`core.sync()` クリーン終了、USB 番号変更 `.99`/`.2` 耐性、`audio.rate`）が `pavucontrol` を置換、`soberano-lock-rs`（23 独立 GPU シルエット＋25 ストア対応）が `hyprlock` を置換。
- **Soberano Files（`soberano-files-rs`）＆ Welcome ツアー（`soberano-welcome-rs`）**：ネイティブ GTK4 ファイルマネージャ（`Super + E` & `inode/directory`、タブ、`F3` 2 ペイン、Quick Look、フルカラー GIO アイコン、10 レイアウト＋9 質感）が `nemo` を置換。FreeBSD Beastie 付き 9 ページ対話ツアーがフォルダ構造・ツール・透明性方針（個人開発・サードパーティ免責・将来の法人向け CNPJ 版）を案内し、自動起動チェックボックスを永続化。
- **Matugen パレット＆GLSL シェーダー**：リアルタイム Material Design 3 抽出（`Super + Alt + B`）、ライトテーマ同期（`matugen_light`）、19 種の `#version 300 es` シェーダー（`Super + Alt + S`）。

---

## Electron / JavaScript ではなく Rust を選ぶ理由

JS/GJS/Electron・Qt/QML・重い GTK4 GPU バーは常にランタイムを常駐させます。Soberano はバー/シェル全体（`soberano-bar-rs`）と本リポジトリの **25 Rust クレート**（**25 バイナリ** ＋ `soberano-theme-style` ＋ `libsoberano_lwe_mouse.so` 125 Hz / `eglSwapInterval(0)` シム — 詳細は [`tools/README.md`](../../tools/README.md)）すべてがネイティブ Rust で Wayland・Hyprland・PipeWire・D-Bus・`/sys`・`/proc` と直接対話し、常駐 6 プロセスのベースセッション RAM を **`296.3 MB` から `149.8 MB PSS`（`-49.4%`）** へ削減（4 つの Soberano デーモン合計 `25.4 MB PSS`・`0 GPU FD`）、**18 本のオンデマンドツールは待機時 `0.0 MB`** を維持しています。

アップストリームの `wayle-bin`（Rust/GTK4、`173.8 MB PSS`、`23 GPU FD`）を、`smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus で構築した純 Rust Wayland シェル（`tools/soberano-bar-rs`）に置き換えました：
- **GTK4 ゼロ・GPU FD ゼロ**：常駐 Vulkan/EGL/GL コンテキストを完全に排除（`23 → 0 GPU FD`）し、バー RAM を **`-87.1%`（アクティブ）/ `-92.1%`（待機）** 削減（`173.8 MB → 13.8–22.4 MB PSS`）、`SlotPool` 自動縮小と `malloc_trim(0)` を搭載。
- **48 テーマ＆26 バープリセット完全互換**：`~/.config/wayle/config.toml` と `_external_theme.scss` を直接読み込み、23 種の内蔵ビジュアル DNA と水平/垂直レールを描画、`inotify` で `<5 ms` にライブ再読み込み、テーマ切替を `>3.5 s` から **`~328 ms`** へ短縮。
- **完全なシェルサービス**：内蔵 `org.freedesktop.Notifications` サーバー（トースト・履歴・DND）、`org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` 深さ 2 トレイ（サブメニュー、Ayatana 左クリックメニュー、Hyprland ワークスペース間フォーカス）、MPRIS2、フローティング OSD、ツールチップ、そして **4 バイトの `wp_viewporter` バックドロップ**で外側クリック時にポップアップを即時閉鎖。

### 省メモリ・省リソースの実測証明（`2026-12-22` 計測）

`/proc/<pid>/smaps_rollup` で実機計測（`AMD Ryzen 9 9950X`、`RTX 3060 Ti (620.85.02)`、`Kernel 7.3.9-2-cachyos`、`Hyprland 0.57.2`、Hyprland IPC 中央値 **`0.01 ms`**・`0.01–0.06 ms`）：
- **常駐 6 プロセス全体：** **`149.8 MB PSS`**（Private `134.4 MB`、RSS `210.7 MB` — v2.4.5 の `296.3 MB` から **`-49.4%`**）— `Hyprland` `124.2 MB`、`soberano-bar-rs` アクティブ `22.4 MB`（待機 `13.8 MB`・`0 GPU FD`）、`awww-daemon` `0.3 MB`、`soberano-soundd-rs` `0.5 MB`、`soberano-audiod` `2.1 MB`、`soberano-polkitd` `0.4 MB`（ピーク `1.09 MB`）。**18 本のオンデマンドツールは待機時 `0.0 MB`**。

| デスクトップ機能 | 従来（サードパーティ） | 現在（Soberano ネイティブ Rust） | 実測効果 |
| :--- | :--- | :--- | ---: |
| **デスクトップシェル / バー** | `wayle`（`wayle-bin` GTK4 · **173.8 MB PSS**・**23 GPU FD**） | `soberano-bar-rs`（純 Rust `wl_shm` + Cairo · **13.8–22.4 MB PSS**・**0 GPU FD**） | **`-87.1%`〜`-92.1%` PSS · GPU `0`** |
| **常駐 Polkit エージェント** | `hyprpolkitagent`（Qt6/QML · **25.1 MB** TotalPss） | `soberano-polkitd`（GIO ヘッドレス · **0.4–1.09 MB PSS**、Qt/GTK 0） | **`-95.7%` RAM（`23×`）** |
| **テーマ HUD（3 種）** | GPU コンテキスト常駐 GTK4 Vulkan/GL | `theme-hud` · `cockpit-bar` · `draft-ruler`（純 Cairo 2D） | **`-73%` PSS · GPU `0`** |
| **ランチャー＋電卓＋履歴** | `fuzzel` + `gnome-calculator`（**11.67 MiB** + libadwaita） | `soberano-launcher-rs`（**884 KB** · 20 レイアウト＋11 質感） | **`-93%` 容量 · 待機 `0 MB`** |
| **スクショ＋編集＋スポイト** | `grim` + `slurp` + `swappy`（GTK3）+ `hyprpicker` | `soberano-shot-rs`（**752 KB** · 11×11 ルーペ＋Cairo） | **`4→1` 本 · 待機 `0 MB`** |
| **PipeWire オーディオ** | `pavucontrol`（GTK4/gtkmm-4.0 + libpulse） | `soberano-audiod`（**2.1–2.6 MB PSS**、GTK 0）＋オンデマンド GUI | **GTK `0` · GUI 待機 `0 MB`** |
| **オーバービュー＆Alt+Tab** | `quickshell`（**6.20 MiB** + 常駐 Qt6/QML） | `soberano-overview-rs` + `soberano-switcher`（**848 KB**） | **Qt6 `0` · 待機 `0 MB`** |
| **ログイン＆ロック画面** | `sddm`（**5.35 MiB** + Qt6/Xorg）+ `hyprlock`（**0.86 MiB**） | `soberano-lock-rs` + `soberano-greeter`（単一 60 FPS エンジン） | **Xorg `0` · ログイン後 `0 MB`** |

---

## コンポーネント構成

| コンポーネント | バイナリ | 主な役割 |
| :--- | :--- | :--- |
| **コンポジタ** | `Hyprland` (`hyprland.lua`) | 100% ネイティブ Lua 設定の Wayland WM（`144Hz`、VRR、Direct Scanout） |
| **デスクトップシェル** | `soberano-bar-rs` | 純 Rust Wayland バー（`0 GTK4 / 0 GPU FD`・`13.8–22.4 MB PSS`）、通知、SNI+DBusMenu トレイ、ポップアップ、OSD、Matugen 統合（`wayle-bin` を置換） |
| **オーバービュー** | `soberano-overview-rs` | ライブサムネイル付きワークスペースグリッド（GTK4 + layer-shell） |
| **カラーエンジン** | `matugen` (`matugen-bin`) | Material Design 3 配色を soberano-bar-rs・Hyprland・Kitty・Fuzzel・Btop・GTK へ同期 |
| **ランチャー/電卓/履歴** | `soberano-launcher-rs` | 20 レイアウト＋11 質感、視覚クリップボード、関数電卓、`--dmenu`（`fuzzel` + `gnome-calculator` 置換） |
| **スクショ/Polkit/電源** | `soberano-shot-rs` · `soberano-polkitd` · `soberano-session-rs` | Cairo 編集＋11×11 ルーペ、`1.09 MB PSS` Polkit（`-95.7%`）、S4 オーバーレイ |
| **ログイン＆ロック** | `soberano-lock-rs` / `soberano-greeter` | 60 FPS WGSL 単一エンジン（`hyprlock` + `sddm` 置換） |
| **壁紙エンジン** | `awww` (`awww-daemon`) | 144 FPS の滑らかな壁紙切替（~2.7 MB RAM） |
| **端末・モニター** | `kitty` + `btop` | Matugen テンプレートでリアルタイム連動 |
| **自動更新** | `soberano-update` | Git 継続同期 ＋ systemd タイマー ＋ `soberano-doctor` |

---

## 実行フロー（自己完結型 Rust エコシステム）

セッション全体で常駐するのは **6 プロセスのみ**（`Hyprland`、`soberano-bar-rs`、`awww-daemon`、`soberano-soundd-rs`、`soberano-audiod`、`soberano-polkitd` — 計 **`149.8 MB PSS`**、`-49.4%`）。**18 本の対話ツール**はオンデマンド起動し、閉じると 100% メモリを返却します（待機時 `0.0 MB`）。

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

### バージョン履歴ハイライト（`v2.9.0` / `v2.9.1` → `v2.1.4`）
- **`v2.9.0` / `v2.9.1` — Soberano Steam（`soberano-steam-rs`、0% CEF、129–159 MB PSS）：** Rust + GTK4製ネイティブLinux Steamクライアント。完全ストア（199k+タイトル、`mpv` HDトレーラー、ProtonDB、DLC）、`appinfo.vdf`即時オフライン読み込み＋CM WebSocket/Protobuf同期、16ワーカー並列CDN（`AES-256` + `pwrite64` + `SHA-1`）、Studio新タブ**`Steam · 8`**（6タブ構成）とライブ同期する**4レイアウト＋8種100% Matugen素材**、`steam_api`検出＋ヘッドレス監視（`--watch-bridge`）による自動`steam -shutdown`（待機0 MB）、`~/.config/soberano/features.conf`永続Opt-inを搭載。

- **`v2.5.0`**: 純 Rust Wayland シェル **`soberano-bar-rs`**（`wl_shm` + Cairo + GIO D-Bus、**`0 GTK4`**・**`0 GPU FD`**・**`13.8–22.4 MB PSS`**）が `wayle-bin`（`173.8 MB PSS`・`23 GPU FD`）を置換。48 テーマ＆26 バープリセット完全互換、D-Bus 通知、サブメニュー付き SNI+DBusMenu トレイ、外側クリックでポップアップを閉じる 4 バイト `wp_viewporter` バックドロップ、テーマ切替 **`~328 ms`** を実現。`migrations/0009-wayle-to-soberano-bar.sh` で安全移行し、4 デーモンすべて `0 GPU FD`（ベースセッション **`149.8 MB PSS`**・**`-49.4%`**）。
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
- **ログイン/ロック画面の安全な移行（`soberano-setup-greeter.sh`）**：**`SDDM`**・**`GDM`**・**`LightDM`**・**`Ly`**・**`LXDM`**・**`greetd + tuigreet`**・**`hyprlock`/`swaylock`** 環境からの更新時、無断置換や削除は行わず、**（1）現在を維持**、**（2）Soberano Greeter に置換（旧 DM を予備として保持）**、**（3）置換して旧パッケージ削除** の 3 択を確認します。`--check` 検証・`tuigreet` 常時フォールバック・失敗時自動ロールバックを備えます。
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
| `Super + D` | 統合ネイティブランチャー（`soberano-launcher-rs` — 20 レイアウト・11 質感） |
| `Super + Space` | フローティング / タイリング切替 |
| `Super + Shift + S` / `Print` / `Super + P` | 静止スクショ＋Cairo 編集 / `11×11` スポイト（`soberano-shot-rs`） |
| `Alt + Tab` / `Super + X` | 視覚 `soberano-switcher` / セッション＆S4 オーバーレイ（`soberano-session-rs`） |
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

## フォレンジック診断・自己修復・サポート (`soberano-doctor`)

純 Bash 製（Python・`jq`・テレメトリゼロ）の `soberano-doctor` は **約 1 秒で 9 つの重要領域を監査** し、非 root の障害を自動修復、Discord や GitHub Issues 向けの 100% ローカル・秘匿化済み Markdown レポートを生成します。

```bash
soberano-doctor                      # 読み取り専用の完全監査（ファイル変更や sudo 要求なし）
soberano-doctor --fix                # Git・ABI/バイナリ・リンク・systemd・GTK/MIME・Polkit・デーモンを自動修復
soberano-doctor --preflight          # システム更新前の高速チェック（/・HOME・/boot・db.lck・キーリング・カーネル）
soberano-doctor --preflight-dotfiles # soberano-update が git fetch 前に実行する軽量チェック
soberano-doctor --report             # ローカル秘匿化レポートを ~/soberano-diagnostico-YYYYMMDD-HHMMSS.md に保存
soberano-doctor --fix --report       # 自己修復を実行してから秘匿化レポートを生成
soberano-doctor --json               # 構造化 JSON 出力（外部依存なし、スクリプト/CI 向け）
soberano-doctor --quiet              # WARN/FAIL と保留中の sudo 操作のみ表示
```

- **バイナリ＆ABI (`ldd`)**：ローカル CPU で全 25 Rust バイナリを検証し、ローリング更新後の欠損 `.so` を検出、`libsoberano_lwe_mouse.so`・`soberano-lock-rs --check`・`soberano-bar-rs --check` を確認。
- **ライブ Wayland セッション**：`hyprctl configerrors`、`#version 300 es` シェーダー、`soberano-bar-rs`（`0 GPU FD`）、`awww-daemon`（`<defunct>` ゾンビ検出）、`soberano-soundd-rs`、`soberano-audiod` IPC/フェイルセーフ、`soberano-polkit.service`、画面共有ポータル、壊れた unit リンク、Cairo HUD `0 GPU FDs` を監査。
- **システム衛生・プリフライト＆root ヘルパー**：`/`・`$HOME`・独立 `/boot`/`/efi` の MiB 空き容量、孤立 `pacman`/Git ロック、キーリング（`pubring.kbx`）、`pacman -Dk`、キャッシュ容量、重要 `.pacnew`、カーネル/モジュール/initramfs 不整合、`cmp -s` による古い root コピー、自律更新の `error`/`deferred_*` 状態、S4 休止状態、安全に削除可能な 12 旧パッケージを確認。

---

## プロジェクト構成

```text
soberano/
├── assets/screenshots/     # デスクトップ・オーバービュー・ツールの実機スクリーンショット
├── bench/run.sh            # 再現可能なローカルベンチマーク（PSS/RSS/Private + IPC 遅延）
├── config/                 # hypr (Lua)、wayle、matugen、fuzzel、kitty、btop、systemd、fish
├── docs/i18n/              # 8 言語 README ローカライズ
├── scripts/                # ネイティブ Rust バイナリ 25 本、125 Hz LWE シム、soberano-setup-greeter.sh、ラッパー
├── tools/                  # 25 Rust クレート（25 バイナリ＋lib＋cdylib、Python 0%）+ tools/README.md
├── migrations/             # バージョン管理・冪等マイグレーション（0001–0010）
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
