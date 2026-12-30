# Suíte Nativa Soberano (`tools/`)

Vinte e nove crates em Rust (**31 binários nativos** — 28 core + `soberano-steam-rs` opcional + `soberano-eac-sandbox`/`soberano-eac-helper` opcionais, **1 crate lib** `soberano-theme-style` e **1 shared library** `soberano-lwe-mouse-shim`, **0% Python**, **0 `jq` em runtime nos scripts/configs**) que consolidam o Soberano em um ecossistema Wayland 100% próprio e aposentam **13+ pacotes legados** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`), além de scripts pesados em runtime. Nenhum deles carrega runtime JavaScript, QML ou Python: são artefatos nativos falando direto com Wayland, Hyprland, PipeWire, D-Bus, `greetd`, `/sys` e `/proc`.

| Crate | O que faz | Como é disparado | Binário publicado |
| :--- | :--- | :--- | :--- |
| [`soberano-bar-rs`](soberano-bar-rs/README.md) | **Shell Wayland nativo** em Rust puro (`wl_shm` + Cairo + PangoCairo + `librsvg-2` + GIO D-Bus, **0 GTK4 / 0 GPU FDs**, **`13,8–22,4 MB PSS`** = **`-87%` a `-92%`** vs `wayle`): barra horizontal/vertical nos 48 temas e 26 presets, `org.freedesktop.Notifications` (toasts + histórico + DND), systray SNI + `DBusMenu` com submenus, MPRIS2, OSD, tooltips e backdrop transparente de 4 bytes via `wp_viewporter` | `soberano-bar.service` (`autostart.lua`, migração `0009`) | `scripts/soberano-bar-rs` |
| [`soberano-overview-rs`](soberano-overview-rs/README.md) | Grid de workspaces com miniaturas ao vivo + **Switcher Alt+Tab visual** (`--switcher` / `soberano-switcher`, ordem MRU com previews ao vivo) | `Super + A` / `Alt + Tab` → `scripts/soberano-overview-rs` | `scripts/soberano-overview-rs` |
| [`wallpaper-picker-rs`](wallpaper-picker-rs/README.md) | Cofre GTK4 + motor nativo estático (`awww` + Matugen), **Oficina Steam** online (`AppID 431960` + parser SSR 1 round-trip + cache TTL + QR Code Steam Mobile + filtros SFW/`18+`/período/resolução/gênero + aba Inscritos + onda priorizada HTTP/2 em qualidade nativa com despejo por viewport) e live (`linux-wallpaperengine` sem janela preta, overlay `v3-hardlink`, `PKGV`, deduplicação, propriedades por cena / `mpvpaper`) | `Super + W` / `--workshop` / `WallpaperSelect.sh` / `soberano-livewallpaper.sh` | `scripts/wallpaper-picker-rs` |
| [`display-picker-rs`](display-picker-rs/README.md) | Resolução, Hz, VRR, escala e posição por monitor, com arrasto 1:1 | `Super + M` | `scripts/display-picker-rs` |
| [`soberano-cockpit-bar-rs`](soberano-cockpit-bar-rs/README.md) | Barra inferior do preset 18 (Cockpit Split Dual-Surface) | `WayleBarPresetSelect.sh` no preset 18 | `scripts/soberano-cockpit-bar-rs` |
| [`soberano-draft-ruler-rs`](soberano-draft-ruler-rs/README.md) | Régua CAD Cairo no topo + stream de cotas da janela (Preset 19 Blueprint) | `WayleBarPresetSelect.sh` no preset 19 | `scripts/soberano-draft-ruler-rs` |
| [`soberano-theme-hud-rs`](soberano-theme-hud-rs/README.md) | Motor Cairo de borda/selos vetoriais e telemetry streams por tema (`--hud`/`--watch`) | `soberano-theme-rs` + Wayle custom modules | `scripts/soberano-theme-hud-rs` |
| [`soberano-theme-rs`](soberano-theme-rs/README.md) | Motor nativo de 23 temas, 26 presets Wayle, Loja GitHub com `store upgrade`, esquemas Matugen (`scheme`), animações Hyprland (`animations`), shaders GLSL + Studio GTK4 em **tela cheia** com **7 abas** (`Temas`, `Barras · 26`, **`Menu · 20`**, `Bloqueio · 23` + `Ativar no Login`, **`+ Ferramentas · 12`** com **120 layouts estruturais + 9 materiais + transparência**, `Steam · 8`, `Loja · GitHub`) | `Super + Ctrl + B` / `Super + Alt + S` / `Super + Shift + W` / `Super + Shift + A` → shims | `scripts/soberano-theme-rs` |
| [`soberano-soundd-rs`](soberano-soundd-rs/README.md) | Daemon event-push (`.socket2.sock` + D-Bus, 0 wakeups em idle) + CLI nativa (`--play`, `--boot`, `--ctl`, `--menu`) e `--bench-ipc` | `autostart.lua` e shims `soberano-sound*.sh` | `scripts/soberano-soundd-rs` |
| [`soberano-keybinds-rs`](soberano-keybinds-rs/README.md) | HUD interativo de atalhos em GTK4 + layer-shell com busca e abas | `Super + K` / `H` / `?` → `scripts/KeyBinds.sh` | `scripts/soberano-keybinds-rs` |
| [`soberano-hardware-menu-rs`](soberano-hardware-menu-rs/README.md) | Popover CPU/RAM/Disco/Top Processos via `/proc` e `statvfs` | Clique CPU/RAM/Disco na barra Wayle | `scripts/soberano-hardware-menu-rs` |
| [`soberano-wallpaper-watcher-rs`](soberano-wallpaper-watcher-rs/README.md) | Supervisor de live wallpaper: auto-mute/pausa por áudio externo (`pactl` + `pactl subscribe`), fullscreen/maximizado e regras por app via `.socket.sock`/`.socket2.sock` (congela LWE/mpvpaper com `SIGSTOP`/`SIGCONT`) | `wallpaper-picker-rs --live` | `scripts/soberano-wallpaper-watcher-rs` |
| [`soberano-dashboard-rs`](soberano-dashboard-rs/README.md) | Dashboard adaptativo GTK4 que muda layout, estilo e emblema conforme o tema | Clique no emblema do dashboard na barra Wayle | `scripts/soberano-dashboard-rs` |
| [`soberano-cursors-gen-rs`](soberano-cursors-gen-rs/README.md) | Gerador nativo paralelo (`Cairo` + Deflate `.hlc`) dos 48 cursores (23 nativos + 25 da Loja) | `soberano-theme-rs`, `autostart.lua` e `migrations/0005` | `scripts/soberano-cursors-gen-rs` |
| [`soberano-sysup-rs`](soberano-sysup-rs/README.md) | Central unificada de atualização (Só Soberano sem `sudo` + Arch/AUR), perfis (`fast`/`aur`/`source` em `system.conf`), agendamento (`Manual`/`Auto (2h)`/`Diário HH:MM`), **Modo Autônomo Headless** opt-in (`visudo` sem wildcards + guarda de jogos/bateria), limpeza segura de legados e paridade nos 48 temas ao vivo | Clique esquerdo na barra / `Super + Alt + U` / Fuzzel / `soberano-sysup` | `scripts/soberano-sysup-rs` |
| [`soberano-power-rs`](soberano-power-rs/README.md) | Motor zero-deps de perfis de energia (`eco`/`balanced`/`compute`), GameMode com `flock` + helper root endurecido e encerramento seguro do processo ativo (`--kill-active` sem `jq`) | `Super + G` / `Super + F2` / `Super + Shift + Q` → `GameMode.sh` / `KillActiveProcess.sh` | `scripts/soberano-power-rs` |
| [`soberano-sounds-gen-rs`](soberano-sounds-gen-rs/README.md) | Sintetizador DSP paralelo em Rust puro (zero deps) dos 48 packs × 10 eventos Opus (23 nativos + 25 da Loja, 48 kHz + `loudnorm`) | `scripts/soberano-sounds-gen.sh` / `soberano-sounds-gen` | `scripts/soberano-sounds-gen-rs` |
| [`soberano-lock-rs`](soberano-lock-rs/README.md) | Lockscreen nativo (`ext-session-lock-v1`) **+ Greeter de login `greetd`** (`--greeter` / `soberano-greeter` via `wlr-layer-shell`, faixa visual de modos/sessões clicável + `Tab` unificado adaptada aos 23 layouts, filtro de `hyprland-uwsm` redundante e trava automática da conta sandbox, migração segura e rollback via `scripts/soberano-setup-greeter.sh`): wgpu 60 FPS + glyphon + 23 shaders WGSL + áudio DSP + PAM/`greetd` IPC | `Super + L` / `Ctrl + Alt + L` / `greetd` no boot (`Tab` ou clique troca modo) | `scripts/soberano-lock-rs` (symlinks `soberano-lock`, `soberano-greeter`) |
| [`soberano-launcher-rs`](soberano-launcher-rs/README.md) | Lançador unificado com **20 layouts estruturais** e **11 materiais** (`auto`/`glass`/`matte`/`brutalist`/`neon`/`paper`/`oled`/`acrylic`/`wireframe`/`clay`/`phosphor`): Apps fuzzy + frecency, ações Soberano `>`, **Clipboard visual** com miniaturas e swatches de cor, **Calculadora científica** `DEC`/`HEX`/`BIN`, Janelas e modo `--dmenu` nos 48 temas | `Super + D` / `Super + V` / `Super + C` / `--dmenu` | `scripts/soberano-launcher-rs` (symlink `soberano-launcher`) |
| [`soberano-shot-rs`](soberano-shot-rs/README.md) | Captura congelada via `zwlr-screencopy-manager-v1`, **Conta-Gotas com lupa 11×11** (`HEX`/`RGB`/`HSL`), **Editor Vetorial** (seta, caixa, elipse, pincel, marca-texto, blur mosaico, passos, texto) e **Pin flutuante** | `Print` / `Super + Shift + S` / `Super + P` / `ScreenShot.sh` | `scripts/soberano-shot-rs` (symlink `soberano-shot`) |
| [`soberano-polkit-rs`](soberano-polkit-rs/README.md) | Arquitetura split de agente Polkit: daemon headless `soberano-polkitd` sobre GIO System D-Bus (**1,09 MB PSS**, 14 `.so`, 0 GTK/Qt/GPU = **-95,7%** vs `hyprpolkitagent` `25,1 MB TotalPss`) que dispara `soberano-polkit-rs --dialog` efêmero nos 48 temas somente durante autenticação | `soberano-polkit.service` (`autostart.lua`) | `scripts/soberano-polkitd` (daemon headless) + `scripts/soberano-polkit-rs` (GUI efêmera; symlink `soberano-polkit`) |
| [`soberano-session-rs`](soberano-session-rs/README.md) | Overlay visual de Sessão, Energia e Hibernação S4 (Bloquear, Suspender, Hibernar S4 com checagem de swap/`resume=`, Reiniciar, Desligar, Sair com confirmação segura) | `Super + X` / `Ctrl + Alt + Delete` | `scripts/soberano-session-rs` (symlink `soberano-session`) |
| [`soberano-audiod-rs`](soberano-audiod-rs/README.md) | Gestor de áudio nativo (control plane PipeWire/WirePlumber): canais e microfones virtuais (mix), mixer por app com regras/override/último canal, perfis automáticos por dispositivo, cenas TOML, CLI JSON-RPC, `watch --json` e GUI GTK4 com **10 layouts** (incluindo mesa de faders verticais) + 9 materiais + recarga ao vivo (`gio::FileMonitor`) | systemd user (`soberano-audiod.service`, binário headless sem GTK) + `Super + Alt + O` (GUI) / `soberano-audio` | `scripts/soberano-audiod-rs` (GUI) + `scripts/soberano-audiod` (daemon/CLI headless; symlinks `soberano-audiod`, `soberano-audio`) |
| [`soberano-files-rs`](soberano-files-rs/README.md) | **Gerenciador de arquivos nativo** em Rust + GTK4 que aposenta o `nemo`: abas, painel duplo (`F3`), Quick Look (`Espaço`), ícones coloridos Freedesktop/GIO, sincronia ao vivo com `gtk-4.0/settings.ini`, **10 layouts estruturais** + **9 materiais** + opacidade regulável | `Super + E` / handler `inode/directory` / `soberano-files` | `scripts/soberano-files-rs` (symlink `soberano-files`) |
| [`soberano-welcome-rs`](soberano-welcome-rs/README.md) | **Apresentação interativa de 9 páginas** ilustrada pelo mascote FreeBSD (**Beastie**): visão geral, arquitetura completa de pastas (`~/dotfiles`, `config/`, `tools/`, `scripts/`, `~/.config/soberano/`), temas, ferramentas, atalhos, Doctor, aviso de transparência (dev solo, terceiros e futuro CNPJ) e checkbox persistente de inicialização (`--autostart` sai em `<1 ms` antes do GTK quando desativado) | `autostart.lua` (`--autostart`) / Menu / `soberano-welcome` | `scripts/soberano-welcome-rs` (symlink `soberano-welcome`) |
| [`soberano-steam-rs`](soberano-steam-rs/README.md) | Cliente Steam Linux nativo opcional (`0% CEF`, `features.conf`): Loja completa, download paralelo CDN 16x, biblioteca offline VDF + CM WebSocket, Proton, Ponte Steam Auto-Close, 4 layouts + 8 materiais Matugen | Opt-in via Studio (`Steam · 8`) / `soberano-steam` | `scripts/soberano-steam-rs` (symlink `soberano-steam`) |
| [`soberano-bigpicture-rs`](soberano-bigpicture-rs/README.md) | **Modo Console 10-foot Steam nativo** (Rust + GTK4 + Cairo + Linux `evdev`): vinheta vetorial Beastie 60 FPS com preparo assíncrono em 2º plano, modal/HUD de atalhos (`?`/`H`/`Super+K`), 4 layouts (`Cinemático`, `Vitrine Hero`, `Grade Tática`, `Prateleiras Deck`), 12 materiais 100% Matugen, telemetria CPU/RAM/GPU + discos Steam, mixer PipeWire, **Modo Console Puro** em tempo real e **Sessão Dedicada 0% Desktop** (`soberano-bigpicture-session`, acessível com `F2` no Soberano Greeter) | `Super + Shift + B` / `soberano-bigpicture` / `F2` no Soberano Greeter | `scripts/soberano-bigpicture-rs` + `scripts/soberano-bigpicture-session` |
| [`soberano-eac-sandbox`](soberano-eac-sandbox/README.md) | **Sandbox Isolada opcional para Epic Games AppImage + EAC Linux v2** (`features.conf`, padrão `disabled`, nunca pergunta novamente): usuário dedicado sem `sudo`, blindagem `0700`/NTFS `0077`, runner smart auto-exit (`hl.dsp.exit()`), HUD de atalhos/ações (`--hud-keys` / `Super+K`) e helper privilegiado Polkit com rollback completo | Opt-in via `install.sh --with-eac-sandbox` / `soberano-eac-feature enable` | `scripts/soberano-eac-sandbox` + `scripts/soberano-eac-helper` |
| [`soberano-theme-style`](soberano-theme-style/README.md) | Biblioteca interna compartilhada de geometria, texturas e tipografia dos 48 temas (zero deps) | Linkada estaticamente nas ferramentas GTK4 do stack | *(crate lib interno)* |
| [`soberano-lwe-mouse-shim`](soberano-lwe-mouse-shim/README.md) | Shim `LD_PRELOAD` em Rust puro: cursor global do Hyprland (`125 Hz`) em cenas reativas + `eglSwapInterval(display, 0)` para pacing cheio no `linux-wallpaperengine` (corrige meia taxa no NVIDIA Wayland) | Sempre injetado pelo `wallpaper-picker-rs` no LWE | `scripts/libsoberano_lwe_mouse.so` |

## Build

```bash
./tools/build.sh                                  # interativo: recompila todos
./tools/build.sh --only soberano-overview-rs      # um crate
./tools/build.sh --if-stale                       # só o que mudou (usado pelo updater)
./tools/build.sh --force --no-sudo                # força, sem pedir senha
./tools/qa-vm.sh --static-only                    # gates estáticos (sintaxe, GLSL, SCSS, x86-64, pacman -T)
./tools/qa-vm.sh --distro both                    # QA completo em VM limpa Arch puro + CachyOS real
soberano-doctor --preflight                       # pré-voo rápido antes de upgrades (disco, /boot, db.lck, keyring, kernel)
soberano-doctor --fix --report                    # auditoria forense em ~1s (25 binários + ABI ldd + daemons + dossiê local sanitizado)
```

O `build.sh` detecta a microarquitetura da CPU, seleciona automaticamente o linker mais rápido disponível (`mold` → `lld` → `ld`), exporta `RUSTFLAGS="-C target-cpu=native..."`, compila em `target/release/` (`lto=true`, `codegen-units=1`, `panic=abort`, `strip=true`) e copia o resultado para `scripts/<crate>` — que é o caminho que os binds e o `install.sh` usam.

## Artefato commitado x build local

- O binário versionado em `scripts/` é **portátil** (`x86-64` baseline, sem instruções AVX2/AVX-512), para que qualquer cliente consiga abrir a ferramenta logo após o `git pull`.
- Quando a máquina compila localmente, o `build.sh` substitui esse arquivo por um binário nativo. O updater trata os binários e `scripts/libsoberano_lwe_mouse.so` como `LOCAL_BINARIES`: não sobrescreve builds locais válidos, e recompila se a verificação falhar.
- O overview é o único com launcher dedicado (`soberano-overview.sh`), porque precisa derrubar daemon obsoleto e, se o artefato não executar (SIGILL/loader), recompilar sozinho.

## Memória medida

Números reais medidos em `/proc/<pid>/smaps_rollup` (`2026-12-22`, Ryzen 9 9950X, RTX 3060 Ti `620.85.02`, Kernel `7.3.9-2-cachyos`, Hyprland `0.57.2`, IPC mediano `0,01 ms`):

| Processo | Estado | Privado (anon) | PSS | RSS |
| :--- | :--- | ---: | ---: | ---: |
| `Hyprland` | compositor residente | 118,1 MB | 124,2 MB | 145,3 MB |
| `soberano-bar-rs` | shell/barra nativa (0 GTK4, 0 GPU FDs · 13,8 MB idle) | 13,5 MB | 22,4 MB | 49,4 MB |
| `awww-daemon` | wallpaper residente | 0,3 MB | 0,3 MB | 2,3 MB |
| `soberano-soundd-rs` | daemon de som (event-push) | 0,4 MB | 0,5 MB | 2,7 MB |
| `soberano-audiod` | daemon PipeWire (0 GTK) | 2,0 MB | 2,1 MB | 5,5 MB |
| `soberano-polkitd` | daemon Polkit (D-Bus isolado, 0 GTK/Qt/GPU) | 0,2 MB | 0,4 MB | 5,5 MB |
| **18 ferramentas sob demanda** (`launcher`, `shot`, `session`, `polkit-rs`, `lock/greeter`, `audiod-rs`, `sysup`, `overview`, `dashboard`, etc.) | fechadas / idle | **0,0 MB** | **0,0 MB** | **0,0 MB** |
| **Total 6 processos residentes** | sessão ativa | **134,4 MB** | **149,8 MB** | **210,7 MB** |

Reduções comprovadas frente ao stack legado:
- **Shell / Barra (`-87,1%` ativo / `-92,1%` idle PSS · `0 GPU FDs`)**: `soberano-bar-rs` (`13,8–22,4 MB PSS`, `0 GPU FDs`) substitui `wayle` (`173,8 MB PSS`, `23 GPU FDs`), cortando o PSS total da sessão base pela metade (`296,3 → 149,8 MB PSS`, `-49,4%`) e acelerando a troca de temas para `~328 ms`.
- **Polkit (`-95,7%` RAM / `23×` menos)**: `soberano-polkitd` (`0,4–1,09 MB PSS`, 14 `.so`) substitui `hyprpolkitagent` Qt6/QML/Kirigami (`25,1 MB TotalPss`: `6,0 MB` PSS + `19,1 MB` SwapPss).
- **HUDs de tema (`-73%` PSS / 0 GPU FDs)**: `theme-hud`, `cockpit-bar` e `draft-ruler` em Cairo 2D puro.
- **Lançador + Calc + Clipboard (`-93%` disco, `0 MB` idle)**: `soberano-launcher-rs` (`850 KB`, `37,3 MB RssAnon` aberto, `1–9 ms/tecla`) substitui `fuzzel` + `gnome-calculator` (`11,67 MiB` + `libadwaita`/`gtksourceview5`).
- **Overview & Picker**: `soberano-overview-rs` (~38 MB priv / 79 MB PSS aberto) encerra após `SOBERANO_OVERVIEW_IDLE` s (padrão 120) com partida fria em ~330 ms; `wallpaper-picker-rs` mantém texturas apenas na viewport ativa.

## Estrutura de um crate

```text
tools/<crate>/
├── Cargo.toml
├── README.md        # o que faz, como é disparado, como compilar
└── src/
    └── main.rs      # (o overview tem também capture.rs)
```

Os links em `~/.local/bin` e a lista de configs instaladas ficam em `install.sh`; a proteção contra sobrescrita fica em `scripts/soberano-update.sh`.
