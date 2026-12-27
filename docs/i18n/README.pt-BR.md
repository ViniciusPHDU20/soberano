# Soberano — Desktop Wayland em Rust

<p align="center">
  <a href="../../README.md">English</a> ·
  <b>Português (BR)</b> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Desktop Soberano: Hyprland, barra soberano-bar-rs e Matugen" width="100%">
</p>

Um **ecossistema Wayland próprio em Rust** enxuto, modular e de altíssimo desempenho para **Arch Linux** e **CachyOS**, construído sobre **Hyprland (Lua Nativo)**, **Soberano Native Shell (`soberano-bar-rs` — 0 GTK4, 0 FDs GPU)**, **Matugen (Material Design 3)**, **awww** e **28 binários nativos Soberano em Rust (27 core + Soberano Steam opcional) + 1 shim `.so`** (0% Python, 0 `jq` em runtime). Hoje o Soberano entrega binário próprio em Rust para cada camada do desktop — aposentando **13+ pacotes de terceiros** (`wayle-bin`, `nemo`, `fuzzel`, `gnome-calculator`, `grim`, `slurp`, `swappy`, `hyprpicker`, `hyprpolkitagent`, `hyprlock`, `pavucontrol`, `sddm`, `quickshell`) com redução de consumo comprovada (`-87,1%` a `-92,1%` de PSS na barra com `0 GPU FDs`, `-49,4%` na RAM total da sessão, `-95,7%` no Polkit, `-73%` nos HUDs, `0 MB` parados em 21 ferramentas sob demanda).

---

## Galeria Visual & Presets

O **Soberano** foi desenvolvido com um motor de temas responsivo integrado ao Material Design 3. Ao trocar o tema, todos os componentes do ecossistema (Barra soberano-bar-rs, Launcher, Dashboard, Lockscreen & Tela de Login, Hyprland, Kitty, Btop, GTK, o cursor dual e o pack de sons de interação) se adaptam harmonicamente em milissegundos.

| Nordic Slate (Foco & Código) | Cyberpunk Glow (Neon Cyberpunk) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-nordic-slate.webp" width="100%"> | <img src="../../assets/screenshots/tema-cyberpunk-glow.webp" width="100%"> |

| Catppuccin Velvet (Pastel Suave) | Japanese Minimalist (Wabi-Sabi & Zen) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-catppuccin-velvet.webp" width="100%"> | <img src="../../assets/screenshots/tema-japanese-minimalist.webp" width="100%"> |

| Everforest Mist (Névoa Orgânica) | Crimson Eclipse (Eclipse Tático) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-everforest-mist.webp" width="100%"> | <img src="../../assets/screenshots/tema-crimson-eclipse.webp" width="100%"> |

| Aurora Soundstage (Espectro & Áudio) | Tokyo Sakura (Primavera Japonesa) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-aurora-soundstage.webp" width="100%"> | <img src="../../assets/screenshots/tema-tokyo-sakura.webp" width="100%"> |

| Glassmorphism Frost (Vidro Fosco) | ROG Cyber-HUD (Telemetria) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-glassmorphism-frost.webp" width="100%"> | <img src="../../assets/screenshots/tema-rog-cyber-hud.webp" width="100%"> |

| Swiss Editorial (Grade Tipográfica) | Retro Terminal (Mainframe CRT) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-swiss-editorial.webp" width="100%"> | <img src="../../assets/screenshots/tema-retro-terminal.webp" width="100%"> |

| Archipelago Float (Ilhas Flutuantes) | macOS Dock (Dock Inferior) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-archipelago-float.webp" width="100%"> | <img src="../../assets/screenshots/tema-macos-dock.webp" width="100%"> |

| Stealth Dark (Zero Distrações) | Blueprint Cyanotype (Prancha CAD) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-stealth-dark.webp" width="100%"> | <img src="../../assets/screenshots/tema-blueprint-cyanotype.webp" width="100%"> |

| Portal C-137 (Garagem &amp; Multiverso) | Baphomet Sigil (Altar Hermético) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-portal-c137.webp" width="100%"> | <img src="../../assets/screenshots/tema-baphomet-sigil.webp" width="100%"> |

| Chronos Astrolabe (Observatório Horológico) | Radar Sonar (Escopo PPI Abissal) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-chronos-astrolabe.webp" width="100%"> | <img src="../../assets/screenshots/tema-radar-sonar.webp" width="100%"> |

| Origami Paper (Trilho Dobrado &amp; φ) | Synthwave Tape (Deck Hi-Fi &amp; VU PipeWire) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-origami-paper.webp" width="100%"> | <img src="../../assets/screenshots/tema-synthwave-tape.webp" width="100%"> |

| Biolum Reef (Santuário Abissal) | Soberano Studio Adaptativo (`soberano-theme-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/tema-biolum-reef.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> |

| Soberano Steam (`0% CEF` · Cyber HUD) | Soberano Steam (Vitrine · Deck OLED) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-steam.webp" width="100%"> | <img src="../../assets/screenshots/steam-deck-oled.webp" width="100%"> |

> [!TIP]
> **São 23 bundles nativos + Loja GitHub oficial (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) com 25 arquiteturas multi-edge sob demanda verificadas por SHA-256 — 48 fontes oficiais distintas do Arch, 48 pacotes de cursor vetorial exclusivos (`Hyprcursor` + `Xcursor`) e zero asset reaproveitado; todas as capturas são da sessão real, sem mockup.**
> Alterne com **`Super + Ctrl + B`** ou **`soberano-theme`** no terminal (estúdio GTK4 nativo `soberano-theme-rs` com suporte a **tela cheia** e **7 abas**: **Temas**, **Barras · 26**, **Menu · 20** com 20 layouts e 11 materiais, **Bloqueio · 23** com 23 silhuetas GPU distintas + **Ativar no Login**, **`+ Ferramentas · 12`** com **120 layouts estruturais + 9 materiais**, **Steam · 8** e **Loja · GitHub**). Cada tema aplica wallpaper, geometria da barra (26 presets + bordas customizadas), tipografia própria sincronizada em barra/GTK4/Launcher/HUD/Kitty, dashboard e esquema Matugen, shaders GLSL 300 es adaptativos, curva de animação, cursor vetorial (`Hyprcursor` + `Xcursor`), emblema SVG e pack de 10 sons DSP em Opus — de uma vez, sem Python residente.

### Som interativo por tema

Cada bundle traz um conjunto próprio de 10 sons sintetizados — não é o mesmo arquivo transposto, é outro instrumento. Um sino de templo, um square distorcido e um pad lento diferem pelas parciais harmônicas e pelo envelope, não só pelo pitch.

| Evento | Dispara em |
| :--- | :--- |
| `theme` | troca de bundle |
| `open` / `close` | janela aberta / fechada |
| `workspace` | troca de workspace |
| `notify` | notificação do soberano-bar-rs |
| `error` | janela pedindo atenção |
| `volume` / `mute` | teclas de áudio |
| `shot` | screenshot |
| `lock` | lock de sessão |

O daemon nativo em Rust (`scripts/soberano-soundd-rs`) opera em modo **event-push** direto no `.socket2.sock` do Hyprland — **0 wakeups/s em idle**, reação <1 ms, **0,0% CPU em idle** e **~0,5–1,5 MB PSS** — sem polling, sem `hyprctl` por evento, sem Python residente e sem `fork/exec` de shell. Eventos ambientes se calam sobre janela em fullscreen (jogo ou vídeo); ações explícitas (volume, mute, screenshot, lock) sempre respondem. A reprodução tenta `pw-play` → `paplay` → `ffplay`, então sobrevive a um `libsndfile` sem Opus. Ajustes: `SOBERANO_SOUND_VOLUME` (0–1, padrão `0.55`) e `SOBERANO_SOUND_DEBOUNCE` (ms, padrão `110`). O pack é regerado e normalizado (EBU R128 `loudnorm`) em ~0,51 s por `scripts/soberano-sounds-gen-rs`.

Controle: `Super + Alt + M` abre o menu, ou `soberano-sounds` no terminal — `volume <0-100>`, `on`, `off`, `toggle`, `test`, `reset`. As preferências ficam em `~/.config/soberano/sound.conf` (volume e `enabled`), sobrevivem a reboot e não dependem de variável de ambiente; `SOBERANO_SOUND_VOLUME` continua tendo precedência para testes pontuais.

No login, o bundle ativo toca a própria assinatura (`theme.opus`) uma vez, depois que o servidor de áudio responde — o mesmo som da troca de tema, sem asset novo. Quem não quer o chime desliga os sons no menu; volume e chave geral valem para ele igual aos demais eventos.

---

## Overview de Workspaces (Nativo)

<p align="center">
  <img src="../../assets/screenshots/soberano-overview.webp" alt="Overview de workspaces do Soberano, com miniaturas ao vivo" width="100%">
</p>

`Super + A` abre um grid de workspaces em GTK4 sobre `wlr-layer-shell`, escrito em Rust e mantido em `tools/soberano-overview-rs`. Cada tile é uma workspace; as janelas aparecem em miniatura **ao vivo**, capturadas por `ext-image-copy-capture` a cada ~700 ms — sem `grim` no caminho, sem servidor de captura intermediário e sem runtime web.

- **Arrastar e soltar**: segure a miniatura e solte em outro tile para mover a janela de workspace; soltar fora da grade devolve ao lugar de origem.
- **Teclado e mouse**: setas navegam, `Enter` foca, `Esc` fecha. Clique esquerdo troca de workspace, clique do meio fecha a janela.
- **Paleta viva**: as cores vêm do cache do Matugen e são relidas a cada abertura — trocar de tema vale na hora, sem reiniciar nada.
- **Custo real**: ~38 MB privados (79 MB de PSS com as bibliotecas GTK4 compartilhadas), 0% de CPU com o overlay fechado e ~2% com ele aberto. Fechado por mais de `SOBERANO_OVERVIEW_IDLE` segundos (padrão 120, `0` desliga), o daemon encerra e devolve tudo; o próximo `Super + A` parte frio em ~330 ms.
- **À prova de build antiga**: o launcher `soberano-overview.sh` derruba daemon obsoleto e recompila localmente se o artefato publicado não executar na CPU do cliente.

## Ferramentas Nativas

Todas as telas abaixo são binários nativos em Rust (GTK4 + `gtk4-layer-shell` ou `wgpu` + `glyphon`), sem Electron, sem Qt WebEngine e sem Python. Os painéis persistentes (`soberano-audio`, `soberano-sysup-rs`, `wallpaper-picker-rs`, `display-picker-rs`) acompanham trocas de tema e modo claro/escuro ao vivo via inotify (`gio::FileMonitor`), sem precisar fechar e reabrir.

| Soberano Welcome (`soberano-welcome-rs` · Tour Beastie) | Soberano Welcome — Arquitetura de Pastas (`~/dotfiles`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-welcome.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-welcome-pastas.webp" width="100%"> |

| Soberano Files (`soberano-files-rs` · `Super + E` · Ícones GIO) | Studio `+ Ferramentas · 12` (120 Layouts + 9 Materiais) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-files.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-ferramentas.webp" width="100%"> |

| Studio `Bloqueio · 23` (23 Silhuetas Distintas) | Lockscreen Nativo `ext-session-lock-v1` (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-bloqueio-studio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Soberano Studio — Biolum Reef (23 nativos · 26 barras) | Soberano Studio — Origami Paper (geometria 0px) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-temas.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-temas-origami.webp" width="100%"> |

| Aba `Barras · 26` com pré-visualização Cairo | Aba `Loja · GitHub` (25 temas SHA-256) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-barras.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-loja.webp" width="100%"> |

| Gestor de Áudio PipeWire (`soberano-audiod-rs`) | Lockscreen Nativo `ext-session-lock-v1` (`soberano-lock-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-audio.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-lock.webp" width="100%"> |

| Central de Atualizações & Modo Autônomo (`soberano-sysup-rs`) | Dashboard Adaptativo (`soberano-dashboard-rs` · grade 3×2) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-sysup.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-dashboard.webp" width="100%"> |

| Cofre de Wallpapers (201 itens + live engine) | Oficina Steam integrada (`AppID 431960` + QR Code) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-wallpapers.webp" width="100%"> | <img src="../../assets/screenshots/ferramenta-oficina.webp" width="100%"> |

| HUD de Atalhos (`soberano-keybinds-rs`) | Overview de Workspaces (`soberano-overview-rs` + `--switcher`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

| Launcher Bandeja Start (`soberano-launcher-rs` · 20 layouts) | Launcher Split-Inspector (`soberano-launcher-rs` · 11 materiais) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-start.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-launcher-split.webp" width="100%"> |

| Launcher Grade GNOME (`soberano-launcher-rs` · tela cheia) | Tela de Login Nativa `greetd` (`soberano-greeter` · 60 FPS) |
| :---: | :---: |
| <img src="../../assets/screenshots/ecossistema-launcher-gnome.webp" width="100%"> | <img src="../../assets/screenshots/ecossistema-greeter-origami.webp" width="100%"> |

### Guia Rápido de Demonstração (para explorar ou gravar vídeo)

| Recurso | Como abrir | O que mostrar |
| :--- | :--- | :--- |
| **Soberano Welcome (Apresentação Beastie · 9 Páginas)** | `soberano-welcome` / login | Tour interativo ilustrado pelo mascote FreeBSD (Beastie) detalhando a arquitetura de pastas (`~/dotfiles`, `tools/`, `scripts/`, `~/.config/soberano/`), temas, ferramentas, atalhos, aviso honesto de dev solo/terceiros/futuro CNPJ e checkbox para ativar ou desativar ao ligar o PC (`<1 ms` sem GTK quando desativado) |
| **Soberano Files (10 Layouts + Ícones GIO)** | `Super + E` | Gerenciador de arquivos nativo em Rust + GTK4 substituindo o `nemo` (`inode/directory`), com abas, painel duplo (`F3`), Quick Look (`Espaço`), ícones coloridos Freedesktop/GIO, sincronia ao vivo com `gtk-4.0/settings.ini` e 10 layouts + 9 materiais |
| **48 Temas + 26 Barras + 20 Menus + 120 Layouts + Bloqueio · 23** | `Super + Ctrl + B` | Studio em **tela cheia** com **7 abas** (`Temas`, `Barras · 26`, `Menu · 20`, `Bloqueio · 23` com 23 silhuetas GPU únicas, `+ Ferramentas · 12` com 10 layouts estruturais por ferramenta + 9 materiais, `Steam · 8` e `Loja · GitHub`) |
| **Lançador Nativo (20 Layouts + 11 Materiais)** | `Super + D` / `Super + V` / `Super + C` | Busca fuzzy + frecency, ações `>`, **Clipboard visual** (miniaturas e swatches de cor), **Calculadora científica** (`DEC`/`HEX`/`BIN`), janelas abertas e `--dmenu` — aposenta `fuzzel` + `gnome-calculator` |
| **Captura, Editor Vetorial & Lupa 11×11** | `Print` / `Super + Shift + S` / `Super + P` | Captura congelada `zwlr-screencopy-manager-v1`, editor Cairo (setas, caixas, blur mosaico, passos, texto), pin flutuante e Conta-Gotas `11×11` — aposenta `grim`, `slurp`, `swappy` e `hyprpicker` |
| **Gestor de Áudio PipeWire** | `Super + Alt + O` | Crie canais virtuais (`Jogos`, `Música`, `Voz`), roteie apps por regra/override, crie microfones virtuais com mix e salve cenas TOML (daemon `2,6 MB PSS`) — aposenta o `pavucontrol` |
| **Central de Updates & Autônomo** | `Super + Alt + U` ou clique na barra | Escolha perfil (`fast`/`aur`/`source`), atualize **Só Soberano** sem senha ou ative o **Modo Autônomo** (1× senha, `visudo` sem wildcards, adia em jogos/bateria) |
| **Lockscreen & Tela de Login Nativos** | `Super + L` / `soberano-setup-greeter` | Motor único `wgpu` + `glyphon` a 60 FPS para bloqueio (`ext-session-lock-v1`) e login (`greetd`), **23 arquiteturas WGSL + áudio DSP `.opus` por tema**, blur 32-tap, PAM fail-closed e migração segura com rollback — aposenta `hyprlock` + `sddm` |
| **Overlay de Sessão, Polkit & Alt+Tab** | `Super + X` / `Alt + Tab` | Overlay nativo de sessão/S4 (`soberano-session-rs`), Alt+Tab visual MRU (`soberano-switcher`) e agente Polkit headless de `1,09 MB PSS` (`soberano-polkitd`, `-95,7%` RAM vs `hyprpolkitagent`) |
| **Wallpapers & Oficina Steam** | `Super + W` | Cofre local + aba **Oficina Steam** com login via QR Code, filtros `SFW`/`18+`/resolução e Wallpaper Engine cravado a `165 fps` em monitor `165 Hz` |
| **Overview Ao Vivo & Telemetria** | `Super + A` / `Super + K` / `Super + G` | Miniaturas ao vivo via `ext-image-copy-capture` (aposenta `quickshell`), HUD de atalhos, GameMode (`immediate` tearing + PipeWire `256` frames) e leitura direta `/proc` + `statvfs` (`0 MB` idle) |

---

## Destaques da Arquitetura

- **Instalador TUI (`dialog`) com autodetecção de hardware**: identifica GPU (NVIDIA híbrida/dedicada, AMD, Intel ou VM), microarquitetura real da CPU (`znver5`, `alderlake`, `skylake`, etc.), extensões vetoriais e chassi (ativa gestos de touchpad em notebooks). Calibra `CFLAGS="-march=native -O3 -pipe -fno-plt"` e `MAKEFLAGS` com proteção anti-OOM em `/etc/makepkg.conf.d/`.
- **Central de Updates & Modo Autônomo (`soberano-sysup-rs`)**: unifica o perfil escolhido na instalação (`fast` binário, `aur` parcial ou `source` Gentoo-style), sincroniza o Soberano sem `sudo`, oferece agendamento (`Manual`, `Auto 2h`, `Diário HH:MM`) e um **Modo Autônomo Headless** opt-in que atualiza o sistema oficial + Soberano sem pedir senha toda hora, adiando durante jogos, tela cheia ou bateria.
- **Soberano Native Shell (`soberano-bar-rs`) + 48 Temas Completos**: shell Wayland em Rust puro (`wl_shm` + Cairo + GIO D-Bus, `0 GTK4`, `0 GPU FDs`, `13,8–22,4 MB PSS`, troca de temas em `~328 ms`) aposentando `wayle-bin` (`173,8 MB PSS`, `23 GPU FDs`), com 23 bundles nativos + 25 pacotes na Loja GitHub verificados por SHA-256, 26 presets de barra com pré-visualização Cairo, 48 fontes oficiais do Arch, 48 cursores duais (`Hyprcursor` + `Xcursor`) e 480 sons DSP em `.opus`.
- **Ecossistema Wayland Próprio (25 Binários Rust + 1 Shim)**: aposenta **12+ pacotes legados** com ferramentas nativas próprias (`soberano-bar-rs` em `13,8–22,4 MB PSS` / `0 GPU FDs`, `soberano-launcher-rs` com 20 layouts e 11 materiais, `soberano-shot-rs` + lupa 11×11, `soberano-polkitd` em `0,4–1,09 MB PSS`, `soberano-session-rs`, `soberano-switcher`, `soberano-audiod` em `2,1–2,6 MB PSS` e `soberano-lock-rs`/`soberano-greeter` a 60 FPS); `migrations/0009-wayle-to-soberano-bar.sh`, `soberano-setup-greeter.sh` e `soberano-cleanup-legacy.sh` migram instalações existentes com segurança e rollback automático.
- **Paleta Matugen & Shaders GLSL**: extração Material Design 3 em tempo real (`Super + Alt + B`) com fallback neutro para wallpapers monocromáticos, sincronismo de temas claros (`matugen_light`) e 19 shaders `#version 300 es` (`Super + Alt + S`).

---

## Por que Rust em vez de Electron ou JavaScript

Shells baseados em JavaScript, GJS, Electron, Qt/QML ou até barras GTK4 pesadas com GPU mantêm runtimes pesados rodando na sessão o tempo todo. No Soberano, toda a barra/shell (`soberano-bar-rs`) e todas as **25 ferramentas próprias** (além de 1 shim `cdylib`) são binários nativos em Rust falando direto com Wayland, Hyprland, PipeWire, D-Bus, `greetd`, `/sys` e `/proc` — cortando a memória total da sessão base residente de 6 processos de **`296,3 MB` para `149,8 MB PSS` (`-49,4%`)** (`25,4 MB PSS` somando os 4 daemons Soberano com `0 GPU FDs`), enquanto **19 ferramentas sob demanda consomem `0,0 MB` paradas**.

### 1. Soberano Native Shell (`soberano-bar-rs` em Rust puro)

Substituiu o upstream `wayle-bin` (Rust/GTK4, `173,8 MB PSS`, `23 GPU FDs`) pela nossa própria shell Wayland em Rust puro (`tools/soberano-bar-rs`), construída diretamente sobre `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + `gio` D-Bus headless:
- **Zero GTK4, Zero GPU FDs**: elimina por completo o contexto permanente Vulkan/EGL/GL (`23 → 0 GPU FDs`) e corta a RAM da barra em **`-87,1%` ativo / `-92,1%` idle** (`173,8 MB → 13,8–22,4 MB PSS`), com encolhimento automático do `SlotPool` e `malloc_trim(0)`.
- **Paridade total de 48 Temas & 26 Presets**: lê `~/.config/wayle/config.toml` e `_external_theme.scss` diretamente, renderiza todos os 23 DNAs visuais nativos + trilhos horizontais/verticais, recarrega ao vivo via `inotify` em `<5 ms` sem reiniciar e acelera a troca completa de tema de `>3,5 s` para **`~328 ms`**.
- **Serviços completos de shell**: servidor `org.freedesktop.Notifications` embutido (toasts + histórico + DND), bandeja `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` com profundidade 2 (submenus, menus de clique esquerdo Ayatana e foco de janelas entre workspaces no Hyprland), controles MPRIS2, OSD flutuante, tooltips limitados e um **backdrop de clique-fora de 4 bytes via `wp_viewporter`** que fecha instantaneamente qualquer popup aberto.

### 2. Utilitários Nativos Soberano (`tools/` em Rust + GTK4)
- **`soberano-overview-rs` (Super + A)**: Overview de workspaces em GTK4 + `wlr-layer-shell`, com miniaturas ao vivo via `ext-image-copy-capture`, arrasto de janelas entre workspaces e retorno automático ao lugar de origem quando o solto acontece fora da grade.
- **`wallpaper-picker-rs` (Super + W)**: Cofre e motor nativo para papéis de parede estáticos (`awww`), **Oficina Steam (`AppID 431960`) integrada com login via QR Code do Steam Mobile**, filtros multi-critério combináveis (`SFW` / `18+` / período / resolução do monitor / gênero / exclusão de `.exe`), aba **Inscritos** (conta + ACF), busca/inscrição direta e pipeline enxuto de miniaturas HTTP/2 com despejo por viewport, além de motores animados (`linux-wallpaperengine` / `mpvpaper`) com transição instantânea sem janela piscando, overlay de shaders (`v3-hardlink` com `_rt_FullDepthBuffer`), scanner `PKGV`, deduplicação canônica da Workshop, painel de `project.json` e Matugen.
- **`libsoberano_lwe_mouse.so` (`soberano-lwe-mouse-shim`, 125 Hz)**: Shared library (`cdylib`) em Rust puro (`libc` mínimo) carregada via `LD_PRELOAD` em todo `linux-wallpaperengine` para sincronizar o ponteiro global do Hyprland direto pelo `.socket.sock` em cenas/partículas reativas ao mouse e aplicar `eglSwapInterval(display, 0)` (pacing EGL no NVIDIA Wayland, evita o bloqueio de vblank que limitava 120/144/165/240 Hz a ~82,5 fps em painel 165 Hz).
- **`display-picker-rs` (Super + M)**: Gerenciador gráfico de monitores, resoluções, taxas de atualização (Hz) e escala HiDPI. Utiliza `gtk4::WindowHandle` integrado à GPU do Hyprland, eliminando qualquer atraso de arrasto do cursor (movimentação 1:1 com latência zero).
- **`soberano-cockpit-bar-rs` (Preset 18)**: Barra inferior GTK4 `layer-shell` do bundle Cockpit Split Dual-Surface — relógio com calendário, notificações, volume e rede em ilhas. Sobe e desce junto com o preset 18 e herda a paleta do Matugen via `~/.config/gtk-4.0/gtk.css`, sem extração de cor própria.
- **`soberano-draft-ruler-rs` (Preset 19 — Blueprint Cyanotype)**: Régua vetorial em GTK4 `layer-shell` + Cairo no topo da tela (com pass-through de ponteiro e stream `--watch-geo`) que desenha escala calibrada em pixels e cotas CAD vivas para a janela em foco via `.socket.sock`/`.socket2.sock`.
- **`soberano-theme-rs` (Super + Ctrl + B — Motor de Temas, Matugen, Animações, Menu, Bloqueio & Soberano Studio)**: Motor nativo em Rust + GTK4 para aplicar os 23 temas oficiais, pacotes externos da Loja (`.tar.zst` com verificação SHA-256), 26 presets de barra, 20 layouts + 11 materiais do lançador (`menu`), esquemas Matugen (`scheme`), perfis de animação Hyprland (`animations`), configuração cirúrgica do lockscreen/greeter (`lock`) e shaders GLSL ES 300 adaptativos — zero `jq` em runtime; inclui o estúdio visual `Soberano Studio` com **6 abas** (`Temas`, `Barras · 26`, **`Menu · 20`** com 20 miniaturas Cairo ao vivo, `Bloqueio · 23` com `Testar agora` e **`Ativar no Login`**, e `Loja`).
- **`soberano-theme-hud-rs` (Motor Cairo por Tema)**: Binário unificado `--hud <modo>` / `--watch <modo>` para os decks vetoriais, selo *Hanko* flutuante, linha TTY mainframe, cabeçalho editorial suíço, asas corona e os HUDs horológico, sonar, origami, VU PipeWire e bioluminescente.
- **`soberano-soundd-rs` (Daemon + CLI de Som)**: Daemon residente em Rust puro (`0,6 MB` privados / `2,6 MB` RSS, `0` wakeups em idle via `.socket2.sock` + D-Bus) e utilitário integrado (`--play`, `--boot`, `--ctl`, `--menu`) sem dependência de Bash pesado ou `which`, com fallback para temas da Loja GitHub.
- **`soberano-power-rs` (Super + G / F2 / Shift + Q — Energia, GameMode & Kill Ativo)**: Motor zero-deps para perfis (`eco`/`balanced`/`compute`), GameMode Extreme com trava `flock`, helper root endurecido (`/usr/local/libexec/soberano-power-helper`) e encerramento seguro da janela ativa (`--kill-active` lendo `.socket.sock` em Rust puro, sem `jq`).
- **`soberano-launcher-rs` (`Super + D` / `Super + V` / `Super + C` — Lançador Unificado, Clipboard Visual & Calculadora)**: Lançador nativo Rust + GTK4 com **20 layouts estruturais** (`spotlight`, `gnome-grid`, `start-tray`, `android-drawer`, `split-inspector`, `dock-rail`, `command-bar`, `bento-deck`, `terminal-deck`, `corner-pad`, `right-sheet`, `halo-search`, `stage-hero`, `category-hub`, `dual-shelf`, `dynamic-island`, `arcade-strip`, `radial-orbit`, `tactical-hud`, `bottom-strip`) e **11 materiais de superfície** (`auto`/`glass`/`matte`/`brutalist`/`neon`/`paper`/`oled`/`acrylic`/`wireframe`/`clay`/`phosphor`), busca fuzzy + frecency, ações Soberano `>`, histórico visual do clipboard com miniaturas e swatches de cor, calculadora científica (`DEC`/`HEX`/`BIN`), janelas abertas e modo `--dmenu` (`884 KB`, `1–9 ms/tecla`, `0 MB` idle); aposenta `fuzzel` e `gnome-calculator`.
- **`soberano-shot-rs` (`Print` / `Super + Shift + S` / `Super + P` — Captura, Editor Vetorial & Lupa 11×11)**: Captura congelada via `zwlr-screencopy-manager-v1`, editor vetorial Cairo integrado (setas, caixas, elipses, pincel, marca-texto, blur mosaico, passos numerados, texto), pin flutuante na tela e Conta-Gotas com lupa `11×11` (`HEX`/`RGB`/`HSL`, `752 KB`, `0 MB` idle); aposenta `grim`, `slurp`, `swappy` e `hyprpicker`.
- **`soberano-polkitd` + `soberano-polkit-rs` (Agente Polkit Split Nativo)**: Daemon headless puro `gio` no System D-Bus (`388 KB`, `14` libs `.so`, `0` GTK/Qt/GPU, **`1,09 MB PSS`** idle — **`-95,7%` de RAM (`23×` menos)** que `hyprpolkitagent` Qt6/QML com `25,1 MB TotalPss`) que dispara `soberano-polkit-rs --dialog` nos 48 temas somente durante pedidos de elevação.
- **`soberano-session-rs` (`Super + X` / `Ctrl + Alt + Delete` — Overlay de Sessão & S4)**: Overlay visual GTK4 layer-shell (Bloquear, Suspender, Hibernar S4 validando swap/`resume=`, Reiniciar, Desligar, Sair) com confirmação segura (`480 KB`, `0 MB` idle).
- **`soberano-lock-rs` & `soberano-greeter` (`Super + L` / Boot `greetd` — Lockscreen & Tela de Login Unificados)**: Motor único em Rust (`wgpu` + `glyphon`, `ext-session-lock-v1` + `wlr-layer-shell` `--greeter`) com **23 layouts, materiais, animações reativas na GPU a 60 FPS e áudio DSP `.opus` exclusivo por tema** (`lock`/`key`/`error`/`open` via `pw-play -P` + 9 presets de material da Loja: 12 camadas WGSL), **paralaxe 3D + luz ao cursor `wl_pointer`**, blur 32-tap Vogel, integração automática com **Wallpaper Engine**, PAM/`greetd` fail-closed e migração segura via `scripts/soberano-setup-greeter.sh` (rollback automático + fallback permanente `tuigreet`). Aposenta `hyprlock` e `sddm`.
- **`soberano-audiod-rs` (Super + Alt + O / `soberano-audio` — Gestor de Áudio)**: Control plane nativo sobre PipeWire/WirePlumber com canais e microfones virtuais (`soberano.channel.*`, `soberano.mic.*` com mix), mixer por aplicativo (regras com prioridade, override persistente e último canal opt-in), perfis automáticos por sink/source padrão, roteamento por links nativos, cenas TOML, daemon JSON-RPC em systemd user, `watch --json` e GUI GTK4 temática; substitui o `pavucontrol` e é a superfície de áudio do cockpit/soberano-bar-rs.
- **`soberano-keybinds-rs` (Super + K / H / ?)**: HUD interativo de atalhos em Rust + GTK4 + `gtk4-layer-shell`, substituindo a antiga camada PyQt6 + Chromium WebEngine com busca instantânea, abas por categoria e fechamento por `Esc` ou clique fora.
- **`soberano-hardware-menu-rs` (Popover CPU/RAM/Disco)**: Popover de telemetria em Rust + GTK4 que lê `/proc` e `statvfs` diretamente sem forks de subprocesso, com toggle via socket Unix e paleta do Matugen.
- **`soberano-wallpaper-watcher-rs` (Auto-Mute Live Wallpaper)**: Daemon enxuto em Rust que monitora foco/fullscreen do Hyprland via `.socket.sock`/`.socket2.sock` e streams de áudio externos via `pactl` (ignorando o próprio wallpaper e chats ociosos), silencia/retoma o áudio do live wallpaper e pausa/retoma `mpvpaper` em fullscreen real sem polling de `hyprctl`.
- **`soberano-dashboard-rs` (Dashboard Adaptativo)**: Menu interno do dashboard em Rust + GTK4 que muda o emblema da barra, o arquétipo visual interno (Cyber HUD, Apple Control Center, Glass Crystal, Zen Editorial, Retro Mainframe, Drafting Sheet, Portal Lab C-137, Occult Sanctum, Horology, Sonar PPI, Origami Bauhaus, Mastering Deck e Biolum Sanctuary), sliders de volume/player e atalhos conforme o tema ativo.
- **`soberano-cursors-gen-rs` (Motor de Cursores por Tema)**: Compilador paralelo em Rust (`librsvg` + Cairo + ZIP Deflate `.hlc`) que gera e aplica em milissegundos os 48 pacotes duais (23 nativos + 25 da Loja: `Hyprcursor` vetorial + `Xcursor` multi-DPI) adaptados a cada tema.
- **`soberano-sysup-rs` (Central de Atualização, Agendamento, Compilação Nativa & Modo Autônomo)**: Central gráfica GTK4 (`layer-shell`, paridade visual total com os 48 temas via `soberano-theme-style` + `gio::FileMonitor` ao vivo; acesso via clique esquerdo no botão de updates da barra, `Super + Alt + U` ou Lançador nativo) e `--cli` que unifica o perfil de compilação em `~/.config/soberano/system.conf` (`fast`/`binary`, `aur`/`partial`, `source` via `pkgctl`/`makepkg -march=native`), permite atualizar **Só Soberano** (sem `sudo`) ou **Atualizar Tudo**, configura agendamento (`Manual`, `Auto (2h)` ou `Diário HH:MM`), oferece **Modo Autônomo Headless** opt-in (1× senha na ativação para instalar `/usr/local/libexec/soberano-sysup-helper` + regra `visudo` sem wildcards + timer `soberano-sysup-auto.timer`, com guarda de jogos/tela cheia/bateria e revogação em 1 clique) e aposentadoria segura de pacotes legados (`pavucontrol`/`hyprlock`/`quickshell`).
- **Compilação Otimizada no Cliente (`target-cpu=native` + `mold`/`lld` + Anti-OOM)**: Durante a instalação via `install.sh` (perfis **Completo** ou **`--minimal`**, modo binário ou **`--source`**), os pacotes e as ferramentas são calibrados para a arquitetura/CPU real do usuário (`x86_64`, Zen 1–5, Intel, VMs ou `aarch64`) com limite seguro de threads por RAM.
- **Organização Modular da Suíte Nativa**: Todo o código-fonte das **25 crates em Rust** (**25 binários nativos** + biblioteca interna `soberano-theme-style` + `cdylib` shim `libsoberano_lwe_mouse.so`, somando **`32,89 MiB`** com LTO + strip, 0% Python, zero `jq` em runtime) vive unificado em `tools/`, com `build.sh` único e índice completo em [`tools/README.md`](../../tools/README.md).
- **Benchmarks Locais Reprodutíveis**: Rode `./bench/run.sh` (ou `./bench/run.sh --markdown`) para medir em tempo real Privado/PSS/RSS via `/proc/<pid>/smaps_rollup`, CPU%, latência IPC do socket do Hyprland e tamanho dos binários na própria máquina.

### Prova Real de Redução de Consumo (Medido em `2026-12-22`)

Medido ao vivo via `/proc/<pid>/smaps_rollup` em `AMD Ryzen 9 9950X`, `RTX 3060 Ti (620.85.02)`, `Kernel 7.3.9-2-cachyos`, `Hyprland 0.57.2`, latência IPC mediana do Hyprland de **`0,01 ms`** (`0,01–0,06 ms`):
- **Sessão base residente completa (6 processos):** **`149,8 MB PSS`** (`134,4 MB` Privado, `210,7 MB` RSS — **`-49,4%` vs `296,3 MB PSS` da `v2.4.5`**) — `Hyprland` `124,2 MB`, `soberano-bar-rs` `22,4 MB` ativo (`13,8 MB` idle, `0 GPU FDs`), `awww-daemon` `0,3 MB`, `soberano-soundd-rs` `0,5 MB`, `soberano-audiod` `2,1 MB` e `soberano-polkitd` `0,4 MB` (`1,09 MB` pico). As **19 ferramentas sob demanda continuam em `0,0 MB` paradas**.

| Função no Desktop | Antes (Stack Legada de Terceiros) | Hoje (Ecossistema Rust Soberano) | Ganho Medido |
| :--- | :--- | :--- | ---: |
| **Desktop Shell / Barra** | `wayle` (`wayle-bin` GTK4 · **173,8 MB PSS**, **23 GPU FDs**) | `soberano-bar-rs` (Rust puro `wl_shm` + Cairo · **13,8–22,4 MB PSS**, **0 GPU FDs**) | **`-87,1%` a `-92,1%` PSS · `0` GPU** |
| **Agente Polkit Residente** | `hyprpolkitagent` (Qt6/QML/Kirigami · **25,1 MB** TotalPss) | `soberano-polkitd` (GIO headless · **0,4–1,09 MB PSS**, 0 Qt/GTK) + GUI efêmera | **`-95,7%` RAM (`23×`)** |
| **HUDs de Tema (3×)** | GTK4 Vulkan/GL com contexto GPU permanente | `theme-hud` · `cockpit-bar` · `draft-ruler` (Cairo 2D puro) | **`-73%` PSS · `0` GPU FDs** |
| **Lançador + Calc + Clipboard** | `fuzzel` + `gnome-calculator` (**11,67 MiB** + libadwaita/gtksourceview5) | `soberano-launcher-rs` (**884 KB** · 20 layouts + 11 materiais · `1–9 ms`) | **`-93%` disco · `0 MB` idle** |
| **Print + Editor + Color Picker** | 4 pacotes: `grim` + `slurp` + `swappy` (GTK3) + `hyprpicker` | `soberano-shot-rs` (**752 KB** · 1 binário, lupa 11×11 + Cairo) | **`4→1` bin · `0 MB` idle** |
| **Áudio PipeWire & Canais** | `pavucontrol` (GTK4/gtkmm-4.0 + libpulse) | `soberano-audiod` (**2,1–2,6 MB PSS**, 0 GTK) + GUI sob demanda | **`0` libs GTK · `0 MB` GUI** |
| **Overview & Alt+Tab Visual** | `quickshell` (**6,20 MiB** + Qt6/QML/Wayland residente) | `soberano-overview-rs` + `soberano-switcher` (**848 KB**) | **`0` Qt6 · `0 MB` idle** |
| **Tela de Login & Bloqueio** | `sddm` (**5,35 MiB** + Qt6/Xorg) + `hyprlock` (**0,86 MiB**) | `soberano-lock-rs` + `soberano-greeter` (motor único 60 FPS WGSL) | **`0` Xorg · `0 MB` pós-login** |

---

## Stack de Componentes

| Componente | Binário | Função Principal |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Gerenciador de janelas Wayland configurado 100% em Lua nativo (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `soberano-bar-rs` | Shell/Barra Wayland em Rust puro (`0 GTK4 / 0 GPU FDs`, `13,8–22,4 MB PSS`), Notificações, Bandeja SNI+DBusMenu, Popups, OSD, CAVA e Matugen (aposenta `wayle-bin`) |
| **Launcher / Calc / Clip** | `soberano-launcher-rs` | 20 layouts estruturais + 11 materiais, apps fuzzy, clipboard visual, calculadora científica e `--dmenu` (aposenta `fuzzel` + `gnome-calculator`) |
| **Print & Color Picker** | `soberano-shot-rs` | Captura congelada `zwlr-screencopy`, editor Cairo, pin flutuante e lupa 11×11 (aposenta `grim`/`slurp`/`swappy`/`hyprpicker`) |
| **Overview & Alt+Tab** | `soberano-overview-rs` | Grid de workspaces com miniaturas ao vivo + switcher visual MRU `soberano-switcher` (aposenta `quickshell`) |
| **Lock & Tela de Login** | `soberano-lock-rs` / `soberano-greeter` | Motor único 60 FPS `wgpu` + 23 temas WGSL para `ext-session-lock-v1` e login `greetd` (aposenta `hyprlock` + `sddm`) |
| **Polkit & Sessão** | `soberano-polkitd` + `soberano-session-rs` | Agente Polkit headless `1,09 MB PSS` (`-95,7%` vs `hyprpolkitagent`) + overlay de sessão/S4 |
| **Áudio PipeWire** | `soberano-audiod` + `soberano-audiod-rs` | Control plane headless `2,6 MB PSS` + GUI temática de canais/microfones virtuais (aposenta `pavucontrol`) |
| **Cores & Wallpapers** | `matugen` + `awww` + `wallpaper-picker-rs` | Paleta Material Design 3 em tempo real + estático / Oficina Steam QR / LWE `165 fps` |
| **Updates & Migração** | `soberano-sysup-rs` + `soberano-setup-greeter.sh` | Central unificada/autônoma + migração segura de DM/lockscreen com rollback automático |

---

## Fluxo do Projeto (Ecossistema Rust Próprio)

Apenas **6 processos base** permanecem residentes durante toda a sessão (`Hyprland`, `soberano-bar-rs`, `awww-daemon`, `soberano-soundd-rs`, `soberano-audiod` e `soberano-polkitd` — **`149,8 MB PSS` no total**, queda de **`-49,4%`** vs `v2.4.5`, com os 4 daemons Soberano em **`0 GPU FDs`**). Todas as **19 ferramentas interativas** sobem em binários nativos Rust sob demanda e devolvem 100% da RAM (`0,0 MB` paradas) ao fechar:

```mermaid
flowchart LR
  subgraph S["01 - Boot e Sessao Residente (6 procs · 149,8 MB PSS)"]
    Boot["greetd + soberano-greeter (fallback tuigreet)"] --> Hypr["Hyprland (Lua Nativo · 124,2 MB PSS)"]
    Hypr --> Bar["soberano-bar-rs (wl_shm + Cairo · 13,8-22,4 MB PSS · 0 GPU)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock · 0,5 MB PSS)"]
    Hypr --> Audiod["soberano-audiod (PipeWire · 2,1 MB PSS)"]
    Hypr --> Polkit["soberano-polkitd (GIO D-Bus · 0,4-1,09 MB PSS)"]
  end

  subgraph T["02 - Temas, Menu 20 Layouts, Live Wallpaper e Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["soberano-bar-rs, Launcher, Kitty, Btop, GTK, Cursores"]
    Theme["soberano-theme-rs (5 Abas: 23 Temas, 26 Barras, 20 Menus, 23 Locks, 25 Loja)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (adaptive Matugen Cairo -73% PSS)"]
    WP["wallpaper-picker-rs (awww + Oficina Steam QR + LWE 165 fps)"] --> Overlay["Overlay v3-hardlink + PKGV + Shim 125 Hz + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - 18 Ferramentas Rust Sob Demanda (0,0 MB Idle)"]
    Ondemand["launcher-rs, shot-rs, session-rs, polkit-rs, lock-rs, audiod-rs, sysup-rs, overview/switcher, keybinds, hardware, dashboard, display"] --> Release["Recarga de tema ao vivo (inotify) e 0 MB ao fechar"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 acoes literais)"]
  end

  subgraph M["04 - Upgrade Seguro, Migracao de DM, Autonomo e QA"]
    BootInstall["curl install | bash -> install.sh"] --> SysUpd["soberano-sysup-rs + migrations/0009 + soberano-setup-greeter.sh"]
    SysUpd --> Builds["Perfis binary/partial/source + Guarda Jogos/Bateria + QA VM Arch/CachyOS"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + D / P / X / A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

- **Destaques da `v2.9.0` / `v2.9.1` — Soberano Steam (`soberano-steam-rs`, 0% CEF), Loja Completa, CDN 16x, 8 Materiais Matugen & Opt-In Inteligente**:
  - **Cliente Steam Nativo em Rust + GTK4 (`0% Chromium/CEF`, `129–159 MB PSS` vs `~800 MB` da Steam oficial)**: Loja Steam completa (`199k+` jogos, preços BRL, filtros, 430 tags, lightbox de 20 screenshots, trailers HD via `mpv`, reviews, ProtonDB ao vivo, jogadores online, edições, DLCs clicáveis, requisitos, notícias e conquistas globais).
  - **Biblioteca Offline Instantânea + Steam CM + CDN Paralelo 16-Workers**: lê `appinfo.vdf`/`packageinfo.vdf`/`localconfig.vdf`/`librarycache/*.json` em `~36 ms` CPU, sincroniza via WebSocket/Protobuf CM (QR Code, Family Sharing, amigos/chat e Steam Cloud) e baixa depots em paralelo (`AES-256`, `Zstd`/`LZMA`, `pwrite64`, retomada `SHA-1`).
  - **4 Layouts + 8 Materiais 100% Matugen + Aba `Steam · 8` no Studio**: hot-reload ao vivo (`Clássico`, `Vitrine`, `Compacto`, `Estante` e 8 materiais sem hex fixo), guarda de janela única, coleções e artes customizadas.
  - **Ponte Steam Sob Demanda com Auto-Shutdown (`--watch-bridge`) & Opt-In Persistente (`features.conf`)**: detecta `steam_api64.dll`/`libsteam_api.so`, sobe a Steam silenciosa apenas quando preciso, monitora `/proc` (inclusive após fechar a janela via supervisor headless de `~1,5 MB` sem GTK) e executa `steam -shutdown` ao encerrar o jogo (`0 MB` em repouso). Gerenciado por `soberano-steam-feature.sh` (pergunta/decide 1 única vez; alternável em 1 clique no Studio).

- **Destaques da `v2.5.0` — Soberano Native Shell (`soberano-bar-rs`) em Rust puro aposentando `wayle-bin` (`-49,4%` de RAM total, `0 GPU FDs`, troca de tema em `328 ms`)**:
  - **Shell Wayland em Rust puro (`tools/soberano-bar-rs`)**: substitui `wayle-bin` (`173,8 MB PSS`, `23 GPU FDs`) por uma shell nativa baseada em `smithay-client-toolkit` + `wl_shm` + Cairo + PangoCairo + `librsvg-2` + GIO D-Bus rodando a **`13,8 MB` idle / `22,4 MB` ativo PSS (`-87,1%` a `-92,1%` de RAM)** e **`0 GPU FDs`**, derrubando a sessão base de 6 processos de `296,3 MB` para **`149,8 MB PSS` (`-49,4%`)**.
  - **Paridade total de 48 Temas & 26 Presets**: lê `~/.config/wayle/config.toml` e `_external_theme.scss`, renderiza todos os 23 DNAs visuais nativos com cantos assimétricos e trilhos horizontais/verticais, adapta todos os 28+ modos de HUD Cairo secundários (`soberano-theme-hud-rs`) ao Matugen dinamicamente e reduz a troca completa de tema de `>3,5 s` para **`~328 ms`**.
  - **Serviços interativos completos**: servidor `org.freedesktop.notifications` embutido (toasts, histórico, DND), bandeja `org.kde.StatusNotifierWatcher` + SNI + `com.canonical.dbusmenu` de profundidade 2 (ícones PNG/ARGB32, submenus aninhados com `‹ Voltar`, menus de clique esquerdo Ayatana, foco de janelas entre workspaces no Hyprland), popup MPRIS2, Calendário, Rede, OSD, cursores de mão via `wp_cursor_shape_v1` e um **backdrop fullscreen `wp_viewporter` de 4 bytes** que fecha qualquer popup ao clicar fora.
  - **Migração segura (`migrations/0009-wayle-to-soberano-bar.sh`)**: transiciona sistemas existentes de `wayle.service` para `soberano-bar.service` e aposenta `wayle-bin` via `soberano-cleanup-legacy.sh`, validado de ponta a ponta em VMs limpas Arch Linux e CachyOS.
- **Destaques da `v2.3.2` — Lockscreen Vivo a 60 FPS (23 Arquiteturas WGSL + Paralaxe `wl_pointer` + Aba `Bloqueio · 23` + Wallpaper Engine)**:
  - `soberano-lock-rs` passou a renderizar **23 estruturas/layouts, materiais e animações reativas na GPU a 60 FPS** (um para cada tema nativo + 9 presets de material `24..=32` herdados pela Loja GitHub), 100% adaptáveis à paleta Matugen do papel de parede atual (zero hex hardcoded) e com blur suave **32-tap Vogel disk**.
  - **Reatividade total na GPU (0 MB de vídeo extra, configurável em `[motion]`)**: **12 camadas WGSL dedicadas** cobrindo todos os 23 temas (esporos + cáusticas no `Biolum Reef`, pétalas 3D no `Tokyo Sakura`, cortinas Aurora + EQ 9 bandas no `Aurora Soundstage`, chuva neon + scanner no `Cyberpunk`/`ROG`, fósforo CRT + carretéis/VU no `Retro`/`Tape`, vórtice espiral no `Portal C-137`, brasas + selo rotativo no `Baphomet`, corona solar no `Crimson Eclipse`, vidro líquido no `Frost`/`macOS`, vagalumes/bokeh no `Everforest`/`Velvet`/`Archipelago`, névoa seda no `Zen`/`Nordic`/`Origami`, horizonte laser + ponto pulsante no `Stealth`, radar com blips no `Sonar`), **paralaxe 3D + spotlight ao cursor via `wl_pointer`**, transição de entrada de `520 ms`, halo expansivo + barra de carga ao digitar, onda de scanner PAM e choque carmim em senha incorreta.
  - **Aba dedicada `Bloqueio · 23` no Soberano Studio (`soberano-theme-rs lock`)**: permite escolher um tema exclusivo para a tela de bloqueio separado do desktop (ou `Auto · Seguir Desktop`), com **23 miniaturas vetoriais Cairo espelhando 1:1 o DNA de cada tema**, controles rápidos (`GPU: ON/OFF`, `60/30 FPS`, `Fundo: Auto/Imagem/Cor`, **`Som: ON/OFF`**), botão `Testar agora` e edição cirúrgica de `~/.config/soberano-lock/config.toml` preservando `[auth]`.
  - **Áudio DSP nativo por tema na tela de bloqueio (`[audio]`)**: cada um dos 23 temas toca seus próprios `.opus` exclusivos — `lock.opus` ao travar, **`key.opus` ao digitar a senha** (23 timbres táteis únicos sintetizados no `soberano-sounds-gen-rs`, com debounce `38 ms`), `error.opus` em senha incorreta e `open.opus` ao desbloquear — via `pw-play -P` (imune ao stream-restore do WirePlumber), acompanhando o tema escolhido para o bloqueio mesmo quando diferente do desktop.
  - **Integração automática com Wallpaper Engine (`soberano_livewallpaper.state`)**: quando o usuário aplica um live wallpaper de vídeo (Oficina Steam / Wallpaper Animator), a tela de bloqueio toca **o próprio vídeo em loop** via `ffmpeg` (com fallback estático automático); quando aplica cena 3D/Web, exibe o frame real capturado em `~/.cache/soberano_thumbnails/palette_<id>.png` harmonizado com a paleta Matugen.
  - Remoção de fontes Color Emoji do banco interno do locker + snap de peso na família ativa, eliminando fallback incorreto de dígitos `0–9` no `cosmic-text` no Arch/CachyOS.

### Destaques da Versão `v2.3.1`
- **Modo Autônomo Headless opt-in (`soberano-sysup-rs` + `soberano-sysup-helper`)**: desativado por padrão; quando o cliente opta por ativar no painel (1 única senha), instala `/usr/local/libexec/soberano-sysup-helper` (`root:root 0755`), regra `/etc/sudoers.d/50-soberano-sysup` validada com `visudo -cf` e **zero wildcards** (apenas `--helper-pacman-syu`, `--helper-trigger-now` e `--helper-sync-schedule`) e o timer de sistema `soberano-sysup-auto.timer`. Cada ciclo verifica GameMode/jogos/tela cheia no Hyprland, bateria descarregando, rede e `/var/lib/pacman/db.lck` (adiando sem atrapalhar), atualiza repositórios oficiais assinados (`pacman -Syu --noconfirm`, nunca `--overwrite`), faz drop de privilégio via `runuser` para sincronizar o Soberano, avisa sobre AUR pendente ou upgrade de kernel/NVIDIA (nunca reinicia sozinho) e pode ser revogado por completo em 1 clique.
- **Acesso direto à Central de Updates**: clique esquerdo no botão de updates da barra Wayle/Cockpit agora abre `soberano-sysup-rs` direto (botão direito faz sync rápido `soberano-update.sh`), atalho **`Super + Alt + U`** e entrada **`Soberano Update`** no Fuzzel (`~/.local/share/applications/soberano-sysup.desktop`).
- **Hot-reload real de temas em todos os painéis GTK4 abertos**: `soberano-audiod-rs`, `soberano-sysup-rs`, `wallpaper-picker-rs` e `display-picker-rs` agora usam monitor inotify de diretório (`~/.config/gtk-4.0` + `~/.cache`, 2 FDs, zero polling) com debounce trailing-edge (`150 ms`), prioridade `STYLE_PROVIDER_PRIORITY_USER + 1`, sincronia ao vivo de temas claros (`matugen_light`) e cobertura total de widgets GTK4 (`headerbar`, `notebook`, `dropdown`, `popover`, `entry`) sem precisar fechar e reabrir a janela.
- **QA ponta-a-ponta nas duas distros**: validado em VMs KVM descartáveis de **Arch Linux puro (`24/24 PASS`)** e **CachyOS real (`26/26 PASS`)**, incluindo verificação sem `NOPASSWD: ALL` do helper autônomo, status não-root (`STATUS_USER=1`), adiamento em GameMode, revogação total e hibernação S4 real.

### Destaques da Versão `v2.3.0`
- **Lockscreen nativo `soberano-lock-rs` (`Super + L`)**: construído em Rust sobre `ext-session-lock-v1` + `wgpu` + `glyphon`, com renderização adaptativa aos 48 temas/Matugen, vídeo/blur 25-tap, relógio localizado, PAM em thread dedicada (fail-closed) e fronteira de segurança impedindo que `lock.toml` de temas externos sobrescreva `[auth]` ou `[profile]`; botão de bloqueio do `soberano-dashboard-rs` integrado diretamente ao novo binário.
- **Gestor de Áudio nativo `soberano-audiod` / `soberano-audiod-rs` (`Super + Alt + O` / `soberano-audio`)**: arquitetura split com daemon headless (`soberano-audiod`, 0 libs GTK/GLib/EGL, **2,6 MB PSS**) e GUI GTK4 com paridade visual nos 48 temas (`soberano-theme-style`, zero hex hardcoded); entrega canais virtuais de saída, microfones virtuais (`Audio/Source/Virtual` com mix), regras de aplicativo com prioridade e override persistente, perfis automáticos por dispositivo, cenas TOML e `watch --json`; `soberano-soundd-rs` agora usa `pw-play -P` para blindar efeitos sonoros contra restauração de stream do WirePlumber.
- **Central Unificada de Atualização, Agendamento & Compilação (`soberano-sysup-rs` + `soberano-sysup-run.sh` + `soberano-update.sh`)**: unifica o perfil de build (`fast`/`binary`, `aur`/`partial`, `source`) em `~/.config/soberano/system.conf`, corrige a ordem de build no modo nativo (`git pull` antes de `tools/build.sh --force --clean`), integra atualização **Só Soberano** (sem `sudo`) e **Atualizar Tudo**, oferece agendamento configurável (`Manual`, `Auto (2h)`, `Diário HH:MM` via drop-in systemd) + notificações discretas de updates Arch/AUR em segundo plano e aplica paridade visual com todos os 48 temas via `soberano-theme-style` + `gio::FileMonitor`.
- **Aposentadoria segura de pacotes legados (`soberano-cleanup-legacy.sh`)**: remove `pavucontrol`, `hyprlock` ou `quickshell` apenas quando não são dependências de outro pacote (`Required By = None`) e o substituto Rust correspondente já passou nas verificações de integridade (disponível no `install.sh`, CLI e banner condicional na Central de Atualizações).
- **Pacing pleno em monitores de alta taxa no Wallpaper Engine (`165 Hz` / `240 Hz`)**: `soberano-lwe-mouse-shim` agora aplica `eglSwapInterval(display, 0)` por superfície EGL (com rastreamento em `eglDestroySurface`) e `wallpaper-picker-rs` eleva automaticamente o teto efetivo do LWE (`effective_lwe_fps`) acima do `max_refresh_hz` detectado para neutralizar o `usleep` pós-frame do LWE e cravar `165 swaps/s` reais em painel `165 Hz`.

### Destaques da Versão `v2.2.3`
- **Oficina Steam integrada, Login QR Code & Filtros multi-critério SFW/`18+` (`wallpaper-picker-rs --workshop`)**: nova aba **Oficina Steam** dentro do seletor GTK4 com sub-modos **Explorar** e **Inscritos** (nuvem da conta + `appworkshop_431960.acf` + fallback offline), busca por termo/URL/ID, ordenação (`Alta`, `Melhores`, `Recentes`), tipos (`Cena`, `Vídeo`, `Web`), alternador rápido de faixa (**SFW** / **Tudo (+18)** / **18+ (Mature)** / **Sugestivo**) e gaveta retrátil (`GtkRevealer`, `0 px` fechada) para **Período (`days=`)**, **Resolução** (com detecção automática do monitor ativo via Hyprland), **Gênero** e exclusão automática de aplicativos Windows (`.exe`), além de pareamento oficial sem senha via **QR Code vetorial Cairo (`IAuthenticationService` + Steam Guard Mobile)** e inscrição em 1 clique.
- **Pipeline HTTP/2 1-round-trip, cache rápido & RAM controlada**: a listagem lê o JSON SSR embutido (`valve-ssr-data`) em requisição HTTP/2 `--compressed` (eliminando o 2º round-trip em `GetPublishedFileDetails`), mantém cache em disco com TTL (`10 min`, máx. `4` consultas em `workshop_query_cache.json`), prioriza os primeiros `9` cards visíveis em onda HTTP/2 (`curl --parallel --parallel-max 12` + `stdbuf -oL`) na qualidade nativa do criador, limita o cache em disco (`150` miniaturas em `workshop_thumbs_hq`), mantém ring cache de 4 páginas em RAM sem texturas e faz hidratação/despejo inteligente sem upscale via `Pixbuf::file_info` por viewport (`release_textures()` ao sair da aba); credenciais (`steamLoginSecure` + `sessionid`) trafegam via `stdin` (`0700`/`0600` em `~/.config/soberano/steam/`, jars efêmeros RAII fora de `/proc/<pid>/cmdline`), oferecem arranque silencioso (`steam -silent`) ou `steam://open/downloads` e monitoram `workshop/content/431960/` a cada 2s.

### Destaques da Versão `v2.2.2`
- **Proteção contra disco cheio, swapfile adaptativo e substituição Btrfs (`soberano-power-rs`)**: ao configurar hibernação S4, `--hibernate-setup` usa tamanho cheio de RAM quando há `RAM + 12 GiB` livres, ajusta automaticamente um swapfile compacto (`>= 60%` da RAM, mínimo `4 GiB`) preservando margem rígida de `8 GiB` livres em `/` em SSDs menores, bloqueia a criação (sem abrir prompt `sudo` inútil) quando o disco não comporta nem o mínimo seguro — redirecionando para `Suspender` (`S3` na RAM, `0 GB` em disco) — e substitui automaticamente swapfiles insuficientes pré-existentes (como `/swap/swapfile` de `512 MiB` do `archinstall` Btrfs).
- **Validação S4 ponta-a-ponta nas VMs KVM (`qa-vm.sh`)**: além da suíte de 23 temas, `power-helper` e shaders, as VMs descartáveis Arch (`13 PASS`) e CachyOS (`15 PASS`) agora executam `--hibernate-setup`, reboot real no kernel com `resume_offset`, desligamento ACPI S4 real no QEMU e retomada de sessão via DRM aberto + Btrfs + GRUB preservando `boot_id` e estado em RAM.

### Destaques da Versão `v2.2.1`
- **Blindagem S4 em NVIDIA moderna (`595+`/`620+`), Early KMS & `gpu_unlock`**: `soberano-power-rs` agora detecta `NVreg_UseKernelSuspendNotifiers=1` (evitando conflito com serviços legados `nvidia-hibernate`/`nvidia-resume` em drivers novos), bloqueia tentativa insegura de hibernação S4 quando o initramfs carrega Early KMS NVIDIA (`10-chwd.conf`) ou quando o módulo `gpu_unlock` está ativo (`PM_POST_SUSPEND` apenas, incompatível com `PM_POST_HIBERNATION`), prevenindo tela preta na retomada e orientando para `Suspender` (S3 na RAM em ~1-2s).

### Destaques da Versão `v2.2.0`
- **Latência mínima de Input, Tearing competitivo & Áudio PipeWire**: `inputs.lua` fixa curva `flat` (`sensitivity = 0.0`) com resposta rápida de teclado (`repeat_delay = 220`, `repeat_rate = 45`); `windowrules.lua` habilita `immediate = true` nas janelas de jogos para scanout sem fila VSync quando o `GameMode` liga `allow_tearing = true`; `soberano-power-rs` corrige a chave removida `misc.vfr` no Hyprland e aplica `clock.force-quantum = 256` em jogo em cima do perfil PipeWire `50-soberano-lowlatency.conf` (`quantum = 512`, `min-quantum = 64`).
- **Restauração blindada do Wallpaper Engine após o GameMode**: ao sair do `GameMode` (`Super + G`), `soberano-power-rs` detecta `soberano_livewallpaper.state`, executa o novo `wallpaper-picker-rs --live-restore` (`skip_palette_sync` sem reiniciar o Wayle duas vezes e sem refazer Matugen à toa) antes de subir a barra Wayle e cai com segurança no `awww` estático apenas se o alvo não existir mais.
- **Hibernação & Dormir Híbrido multi-hardware (`--hibernate-setup` e Dashboard)**: `soberano-power-rs` adiciona diagnóstico real (`--hibernate-status`), disparo seguro (`--hibernate` / `--suspend-then-hibernate`) e configurador interativo compatível com `Limine` (preservando entradas personalizadas e `limine-enroll-config`), `systemd-boot` (pula entradas `lockdown`), `GRUB`, `ext4`/`xfs`/`btrfs` (`map-swapfile` e `chattr +C`), `ZRAM` (swapfile de baixa prioridade `pri=10` sem impactar performance) e GPUs **NVIDIA** (`PreserveVideoMemoryAllocations=1`, `/var/tmp` em disco e serviços `nvidia-hibernate`/`nvidia-resume`). O `soberano-dashboard-rs` exibe o botão `Hibernar` com grade adaptativa `3×2` e clique direito para `Dormir Híbrido` (acorda em RAM em ~1-2s e hiberna em disco com 0W após 30 min).

### Destaques da Versão `v2.1.9`
- **Emblemas personalizados em 100% dos temas (`Temas`, `Loja · GitHub` e `Dashboard`)**: `soberano-theme-rs` passa a cachear os `emblem.svg` dos 25 temas da Loja como `-symbolic.svg` (recoloridos automaticamente via GTK4) e remove o fallback `preferences-desktop-theme-symbolic` (ícone azul do Papirus), exibindo emblema exclusivo também em todos os cards da Loja, no cabeçalho do Studio e no `soberano-dashboard-rs`.
- **Integração completa Matugen/GTK no Gerenciador de Arquivos (Nemo & compatibilidade Libadwaita/GTK4)**: corrigido conflito de especificidade com `adw-gtk3` em `gtk3-colors.css` (`places-treeview` e `.nemo-window .view`), adicionado sincronismo de fonte/raios por tema via `soberano-theme.css`, atualização ao vivo das janelas GTK3 abertas logo após o `matugen`, regra `opacity = 1.0 override` no Hyprland e estilo `rubberband` limpo contra rastros de seleção.

### Destaques da Versão `v2.1.8`
- **Atualização nativa da Loja GitHub (`store upgrade`)**: a aba `Loja · GitHub` do `soberano-theme-rs` agora compara a versão instalada localmente contra o catálogo remoto (`is_version_newer`), exibe chip `↻ vX.Y.Z` + versão antiga/nova e oferece botões **`⬆ Atualizar`** / **`⬆ Atualizar & Aplicar`** / **`⬆ Atualizar instalados (N)`** com substituição atômica protegida por SHA-256 (nunca remove o tema local se offline ou corrompido). No CLI/updater, `soberano-theme-rs store upgrade [--quiet] [--no-apply]` atualiza os pacotes externos automaticamente durante `soberano-update`.
- **Proteção do tema externo no `soberano-update`**: preserva temas ativos da Loja (`ext:<slug>`) e estado `matugen-light` quando `config/wayle/` recebe atualizações de upstream (evitando sobrescrita por `WayleBarPresetSelect.sh`), além de reiniciar `soberano-cockpit-bar-rs`, `soberano-draft-ruler-rs` e `soberano-theme-hud-rs` tanto em compilações de código quanto em entregas `--binary`.

### Destaques da Versão `v2.1.7`
- **Pré-visualização visual ao vivo para as 26 barras (`Barras · 26`)**: a aba de barras do estúdio GTK4 `soberano-theme-rs` passa a exibir grade de 3 colunas com mini-desktop vetorial Cairo (`264×132`) em tempo real na paleta Matugen ativa para cada um dos **26 presets Wayle**, ilustrando posição exata (`Topo`, `Base`, `Vertical`), ilhas vs barra contínua vs *notch*, opacidade translúcida, arredondamento e gaps de janelas no Hyprland, espectro CAVA e HUD secundário acompanhante (*Cockpit Dual*, *Régua CAD* ou *HUD Cairo*).
- **Botão discreto de upgrade universal**: todos os **26 presets nativos** (incluindo botão dedicado no `soberano-cockpit-bar-rs`) e todos os **25 temas da Loja** (`v3.2.1`) passam a incluir acesso rápido de atualização com estilização discreta em estado sincronizado (`--accent` ao passar o cursor ou quando há commits pendentes).
- **Auditoria completa de métricas, Loja `v3.2.1` e site**: alinhamento exato das capturas reais da aba `Barras · 26` e da Loja reconstruída (`25` temas em `ViniciusPHDU20/soberano-themes`), além de contagem exata dos 16 binários nativos, 48 fontes/cursores, 480 áudios `.opus` e 201 wallpapers em todos os pontos do projeto e do site oficial.

### Destaques da Versão `v2.1.6`
- **Catálogo Onda 2 `v3.2.0` reconstruído do zero (`48/48` fontes + `48/48` cursores + `48/48` packs DSP)**: substituídos todos os clones repetitivos por **20 arquiteturas radicalmente distintas**, incluindo 7 temas claros/papel/esmalte reais via `matugen_light` (`matugen -m light` + `adw-gtk3` + `Papirus-Light`: *Yamanote Shinjuku*, *Ruled Looseleaf*, *Teenage Field*, *E-Ink Broadsheet*, *Celadon Porcelain*, *Alpine Sunlit*, *Acrylic Studio Clean*), 6 universos Valve dedicados (*City 17 Citadel*, *Aperture Overgrown*, *Black Mesa HEV*, *Counter-Strike Tactical*, *Dota Ancients*, *Mann Co. TF2*) e 7 temas analógicos/minerais/CRT (*Cassette Deck 80s*, *Cyanotype CAD Pro*, *Amber VFD Rack*, *Copper Astrolabe*, *Phosphor P39 Matrix*, *Terracotta Clay*, *Arctic Hydrophone*).
- **HUDs Cairo não-obstrutivos (`Layer::Bottom`)**: estampa, osciloscópios, medidores HEV/radar e selos de desktop sem `exclusive_zone` agora operam estritamente em `Layer::Bottom` (ocultando automaticamente em tela cheia), garantindo que janelas abertas nunca fiquem cobertas por widgets flutuantes; `Layer::Top` fica restrito a barras finas contínuas reservadas (`26–42px`).

### Destaques da Versão `v2.1.5`
- **20 novos temas multi-edge exclusivos na Loja (`soberano-themes` · total 25 na Loja / 48 temas)**: inclui 8 arquiteturas inspiradas no universo Valve (*City 17 Combine*, *Aperture Sector 7*, *Black Mesa HEV*, *CS2 Tactical*, *Dota Ancients*, *Mann Co. Badlands*, *Quarantine Parish*, *Zenith Xen*) e 12 arquiteturas inéditas (*Ink Notebook*, *Cassette 80s*, *Master CAD Schematic*, *Vortex Observatory*, *Brutalist Bauhaus*, *Akira Neo-Tokyo*, *Valkyrie Basalt*, *Amber Oscilloscope*, *Botanical Herbarium*, *Magma Foundry*, *Arctic Hydrophone* e *Velvet Vinyl Lounge*) — cada um com HUD Cairo exclusivo em `soberano-theme-hud-rs`, cursor dual dedicado, pack próprio de 10 sons DSP `.opus` (total 250 sons na Loja), emblema SVG e 48/48 fontes oficiais distintas do Arch.
- **Ícones da barra Wayle 100% alinhados ao `--accent`**: corrigido o mapeamento dos módulos `volume`, `netstat`, `network`, `cpu`, `ram`, `storage`, `weather` e `notifications` em `_icons_depth.scss`, `_nordic.scss`, `_everforest.scss` e `config/wayle/config.toml` (`border-accent`), eliminando o fallback padrão laranja (`--red`) do Wayle 0.7.1 no som e internet.
- **Resolução estrita `ext:<slug>`**: `soberano-theme-rs` resolve prefixos `ext:` diretamente para os temas externos instalados sem sombreamento por aliases de temas nativos.

### Destaques da Versão `v2.1.4`
- **Zero `jq` em atalhos e runtime**: encerramento de janela/processo ativo (`Super + Shift + Q` → `soberano-power-rs --kill-active`), troca de esquema Matugen (`MatugenSchemeSelect.sh` → `soberano-theme-rs scheme`), seleção de animações (`HyprAnimationsSelector.sh` → `soberano-theme-rs animations`) e boot/controle/menu de áudio (`soberano-sound*.sh` → `soberano-soundd-rs`) migrados para Rust puro lendo diretamente o `.socket.sock` e TOML/conf sem forks externos.
- **Live Wallpaper sem atrito (`linux-wallpaperengine`)**: transição instantânea em plano de fundo sem flash de janela, overlay de shaders compatíveis (`v3-hardlink`) corrigindo trilhas e partículas com mouse, filtro/inspeção de capabilities em `PKGV` (patcheando `_rt_FullDepthBuffer`), deduplicação canônica da Steam Workshop e shim `libsoberano_lwe_mouse.so` a `125 Hz` com `eglSwapInterval(0)` para pacing cheio em 165 Hz.
- **Integridade de atualização e diagnóstico**: `soberano-update` e `soberano-doctor` preservam builds nativos locais (`LOCAL_BINARIES`, incluindo `libsoberano_lwe_mouse.so`) via substituição atômica resistente a `ETXTBSY` e verificam o shim + porta limpa em VMs Arch e CachyOS antes do release.

---

## Como Instalar

### 1. Instalação Rápida (1 comando — Arch Linux & CachyOS)
Funciona direto no TTY em `bash`, `zsh`, `fish` (shell padrão do CachyOS) e `sh`. O bootstrap valida a tag e o commit publicado no GitHub antes de entregar o controle ao `install.sh` (com TUI interativa `dialog`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash
```

Para inspecionar o diagnóstico de hardware sem alterar pacotes ou arquivos (`--dry-run`):

```bash
curl -fsSL https://ia-soberano-games.com.br/install | bash -s -- --dry-run
```

> [!NOTE]
> O instalador respeita provedores já instalados no sistema via `pacman -T` (`jack2` no CachyOS, `rustup`, módulos `NVIDIA-MODULE`), evitando conflitos sob `--noconfirm`.

### 2. Instalação Manual via Git
Caso prefira clonar o repositório manualmente (`sudo pacman -S --needed git base-devel`):

```bash
git clone https://github.com/ViniciusPHDU20/soberano.git ~/dotfiles
cd ~/dotfiles
./install.sh --test   # simulação segura (dry-run)
./install.sh          # instalação definitiva
```

### 3. QA Automatizado em VM Limpa (Arch + CachyOS)
O repositório inclui um harness descartável em KVM (`tools/qa-vm.sh`) que valida invariantes estáticas, instalação limpa, sessão real `greetd` → `start-hyprland` → soberano-bar-rs, todos os 23 temas (0 erros GLSL) e adaptação Matugen tanto em **Arch Linux puro** quanto em **CachyOS real** (`cachyos-v3` + `jack2` + `fish`):

```bash
./tools/qa-vm.sh --static-only        # validações estáticas locais (sem VM)
./tools/qa-vm.sh --distro arch        # VM descartável Arch Linux puro
./tools/qa-vm.sh --distro cachyos     # VM descartável CachyOS real
./tools/qa-vm.sh --distro both        # suíte completa nas duas distros
```

---

## Central de Atualizações & Modo Autônomo

O **Soberano Update** (`Super + Alt + U`, clique esquerdo no botão de updates da barra ou `Soberano Update` no Lançador) reúne atualização do sistema e do projeto em um único painel GTK4 (`soberano-sysup-rs`):

- **Perfis unificados (`~/.config/soberano/system.conf`)**: respeita o que o cliente escolheu na instalação — `fast` (binários portáteis), `aur` (AUR + 25 binários Rust compilados nativamente) ou `source` (pacotes oficiais via `pkgctl`/`makepkg -march=native`).
- **Só Soberano (sem `sudo`) vs Atualizar Tudo**: atualiza só o projeto Soberano sem pedir senha, ou executa o ciclo completo (Arch/CachyOS + AUR + Soberano).
- **Agendamento configurável**: **Manual**, **Auto (2h)** (`soberano-autoupdate.timer`) ou **Diário em `HH:MM`** via drop-in systemd, sempre sem pedir senha para o projeto Soberano e com notificação discreta de pacotes Arch/AUR pendentes.
- **Modo Autônomo Headless (opt-in, 1× senha)**: desativado por padrão; se o cliente quiser delegar também os updates oficiais do sistema ao agendador sem digitar senha toda hora, clica em **Ativar (1× senha)** no painel. Isso instala `/usr/local/libexec/soberano-sysup-helper` (`root:root 0755`), regra `/etc/sudoers.d/50-soberano-sysup` validada por `visudo -cf` sem wildcards e `soberano-sysup-auto.timer`. O ciclo headless adia automaticamente durante jogos/GameMode/tela cheia ou bateria, nunca usa `--overwrite`, nunca reinicia o PC sozinho e pode ser revogado em 1 clique (**Revogar**).
- **Manual via Terminal**: a qualquer momento, o usuário pode rodar:
  ```bash
  soberano-update              # atualiza apenas o projeto Soberano (sem sudo)
  soberano-sysup --cli         # menu interativo completo no TTY
  soberano-sysup --auto-status # verifica o estado do modo autônomo
  ```

### Garantias de atualização & Migração Segura de Login/Bloqueio

- **Migração segura de tela de login e bloqueio (`soberano-setup-greeter.sh`)**: se o cliente estiver atualizando um sistema que usa **`SDDM`**, **`GDM`**, **`LightDM`**, **`Ly`**, **`LXDM`**, **`greetd + tuigreet`** ou **`hyprlock`/`swaylock`**, o Soberano **nunca substitui nem apaga silenciosamente a tela atual**. Em atualizações interativas (ou rodando `soberano-setup-greeter --interactive-migrate`), ele avisa e pergunta explicitamente se o usuário deseja: **(1) Manter a tela atual**, **(2) Substituir pelo Soberano Greeter (mantendo o antigo instalado como reserva)** ou **(3) Substituir E remover o pacote antigo** (nunca remove pacotes com dependências reversas e sempre preserva o `greetd-tuigreet`). Antes de desativar o DM anterior, valida `/usr/local/bin/soberano-greeter --check`, configura fallback automático para `tuigreet` e faz **rollback automático para o DM anterior** caso `greetd.service` falhe ao habilitar ou validar.
- **Migrações versionadas** (`migrations/NNNN-*.sh`): rodam uma única vez por máquina, em ordem, mesmo quando não há commit novo. O marcador só é gravado após sucesso; falha interrompe a fila e volta a ser tentada na execução seguinte. O executor é `soberano-migrate` (`--list`, `--dry-run`, `--retry ID`).
- **Edições do cliente**: antes de qualquer stash/checkout, o updater grava cópia e patch em `~/.local/state/soberano/backups/<data>/`. Todos os overrides ignorados pelo Git (`user_*.lua` — binds, variables, rules, autostart) entram sempre nessa cópia. Se o `stash pop` conflitar, o aviso aponta o backup.
- **Gate do Hyprland**: depois do reload, `hyprctl configerrors` é conferido. Configuração recusada gera notificação crítica com o commit anterior, o backup e o comando de rollback.
- **Updater novo no mesmo ciclo**: se o próprio `soberano-update.sh` chegar no pull, ele re-executa o arquivo novo (`--resume`) e conclui a atualização com a lógica recém-baixada, sem esperar o próximo timer.

---

## Atalhos de Teclado Principais

| Atalho | Ação |
| :--- | :--- |
| `Super + Enter` | Abrir Terminal Kitty |
| `Super + Q` | Fechar Janela Focada |
| `Super + Shift + Q` | Forçar Finalização do Processo Ativo (`KillActiveProcess`) |
| `Super + D` | Lançador Nativo Unificado (`soberano-launcher-rs` — 20 layouts, 11 materiais, ações `>`) |
| `Super + Espaço` | Alternar Janela Flutuante / Tiling |
| `Super + Shift + S` / `Print` | **Captura Congelada + Editor Vetorial Cairo** (`soberano-shot-rs`) |
| `Super + Print` | Captura de Tela Inteira (`soberano-shot-rs`) |
| `Super + Shift + Print` | Cópia Instantânea de Área para o Clipboard (`soberano-shot-rs`) |
| `Super + P` | Conta-Gotas Nativo com Lupa `11×11` (`soberano-shot-rs --pick`, `HEX`/`RGB`/`HSL`) |
| `Super + A` | Overview de Workspaces (miniaturas ao vivo, arrasto entre workspaces) |
| `Super + Tab` | Próximo Workspace Ocupado (com apps abertos) |
| `Alt + Tab` | Switcher Visual MRU de Janelas (`soberano-switcher`) |
| `Super + W` | Galeria de Wallpapers GTK4 & Oficina Steam Integrada (Login QR + LWE `165 fps`) |
| `Super + Shift + W` | Seletor de Wallpapers Animados (Steam Wallpaper Engine + Matugen) |
| `Super + Alt + W` | Wallpaper Aleatório com Transição + Matugen |
| `Super + Ctrl + B` | Soberano Studio (`soberano-theme-rs` — 6 abas: Temas, 26 Barras, 20 Menus, 23 Locks, Loja) |
| `Super + Alt + M` | Controle dos Sons do Sistema (volume, mudo, desligar, testar) |
| `Super + Alt + O` | Gestor de Áudio Soberano (`soberano-audio` — canais, microfones virtuais, apps e cenas PipeWire) |
| `Super + Alt + U` | Central de Atualizações Soberano (`soberano-sysup-rs` — sistema, projeto, perfis e modo autônomo) |
| `Super + Alt + B` | Seletor de Esquemas de Cores Material You |
| `Super + Alt + S` | Alternar Shaders GLSL de Tela (Cyberpunk, CRT, etc.) |
| `Super + Alt + A` | Seletor de Perfis de Animação do Hyprland |
| `Super + V` | Histórico Visual do Clipboard (`soberano-launcher-rs --clipboard`, miniaturas + swatches) |
| `Super + G` / `Super + F1` | GameMode Competitivo (Clocks GPU Travados + CPU Performance + Zero Overhead) |
| `Super + Shift + P` / `Super + F2` | Menu de Perfis de Energia (Eco Silencioso, Balanceado, Computação, Game) |
| `Super + Shift + E` | Alternar Modo Eco Rápido (Menor Clock & TDP) |
| `Super + M` | Gerenciador de Monitores, Resolução & Taxa Hz (Nativo em Rust) |
| `Super + H` / `Super + K` / `Super + ?` | HUD Visual de Atalhos do Sistema (Soberano) |
| `Super + S` | Alternar Scratchpad Especial (Workspace Oculto) |
| `Super + Ctrl + S` | Mover Janela para o Scratchpad Especial |
| `Super + C` | Calculadora Científica Nativa (`soberano-launcher-rs --calc`, `DEC`/`HEX`/`BIN`) |
| `Super + E` | Abrir Gerenciador de Arquivos |
| `Super + B` | Abrir Navegador Web |
| `Super + L` | Lockscreen Nativo a 60 FPS (`soberano-lock-rs`) |
| `Super + X` | Overlay Nativo de Sessão, Energia & Hibernação S4 (`soberano-session-rs`) |

### Como Personalizar os Atalhos

- **`config/hypr/config/binds.lua`**: arquivo principal das teclas de atalho (`hl.bind(...)`) e da tecla modificadora `mainMod` (`"SUPER"`). Basta editar e salvar (ou rodar `hyprctl reload` caso o reload automático não dispare):
  ```lua
  hl.bind(mainMod .. " + Q", hl.dsp.window.close())
  hl.bind(mainMod .. " + SHIFT + S", hl.dsp.exec_cmd(scriptsDir .. "/ScreenShot.sh --region"))
  ```
- **Overrides à prova de atualização (`config/hypr/config/user_binds.lua`, `user_variables.lua`, `user_rules.lua`)**: arquivos opcionais ignorados pelo Git e carregados pelo `hyprland.lua` após os padrões. Ideal para clientes personalizarem atalhos ou apps sem risco de conflito no `soberano-update`.
- **`config/hypr/config/variables.lua`**: define os programas padrão abertos pelos atalhos (`TERMINAL`, `FILE_MANAGER`, `BROWSER`, `EDITOR`, `CALCULATOR`, `LAUNCHER`) e `NUM_WPM`.
- **`config/hypr/config/inputs.lua`**: layout do teclado (`kb_layout`), perfil de mouse (`accel_profile`) e gestos de touchpad (`hl.gesture`).
- **`tools/soberano-keybinds-rs`**: o HUD visual (`Super + H` / `Super + K`) é um binário nativo em Rust + GTK4 (`gtk4-layer-shell`); ao alterar combinações em `binds.lua`, atualize também o catálogo em `tools/soberano-keybinds-rs/src/main.rs` (e a tabela acima).

---

## Perfis de Energia (CPU + GPU)

O motor `scripts/soberano-power-profile.sh` resolve o perfil pelo hardware real, não por uma lista fixa de modelos.

```bash
soberano-power-profile.sh --menu          # launcher --dmenu (Super + F2 / Super + Shift + P)
soberano-power-profile.sh --eco           # piso de clock por núcleo + GPU fria
soberano-power-profile.sh --balanced      # clocks dinâmicos + GPU auto
soberano-power-profile.sh --compute       # teto por núcleo + GPU desbloqueada
soberano-power-profile.sh --toggle-eco    # Super + Shift + E
soberano-power-profile.sh --status
soberano-power-profile.sh --probe         # dump do hardware (driver, EPP, PL da GPU)
soberano-power-profile.sh --dry-run       # imprime cada escrita em sysfs, sem tocar em nada
```

**Política de governor por driver** — o nome `powersave` não significa a mesma coisa em todo lugar:

| Driver | eco | balanced | compute |
|---|---|---|---|
| `amd-pstate-epp` / `intel_pstate` | `powersave` + EPP `power` | `powersave` + EPP `balance_performance` | `performance` + EPP `performance` |
| `acpi-cpufreq` / `intel_cpufreq` | `powersave` (piso estático) | `schedutil` → `ondemand` → `conservative` | `performance` → `conservative` |

Em `acpi-cpufreq` o governor `powersave` é *frequência mínima fixa* — usá-lo em "balanced" travaria a máquina no clock mais baixo. O motor escolhe `schedutil` nesses casos.

**Tetos por núcleo** — cada núcleo recebe o seu próprio `cpuinfo_max_freq` ou `cpuinfo_min_freq` lido direto do kernel (`/sys/devices/system/cpu/cpu*/cpufreq/`), nunca replicando o valor do `cpu0`. Em CPUs híbridas (Intel P+E), escrever o teto do P-core nos E-cores falha com `EINVAL` e deixaria os E-cores presos no clamp anterior até o reboot.

Tanto os perfis de energia quanto o **GameMode** rodam dentro do mesmo binário nativo Rust (`scripts/soberano-power-rs`, zero dependências externas), com `flock` nativo contra duplo-disparo e helper root-owned (`/usr/local/libexec/soberano-power-helper` + `/etc/sudoers.d/50-soberano-power` sem wildcards) para aplicar tuning de kernel/CPU/GPU via keybind sem nunca travar pedindo senha. Ao desligar o GameMode, devolve o perfil que estava ativo embaixo dele — eco continua eco.

---

## Diagnóstico Forense, Auto-Cura & Suporte (`soberano-doctor`)

Escrito em Bash puro (zero Python, zero `jq`, zero telemetria), o `soberano-doctor` audita **9 domínios críticos em ~1 segundo**, auto-cura automaticamente falhas sem privilégios root e gera um dossiê Markdown 100% local e sanitizado para abrir suporte no Discord ou GitHub Issues.

```bash
soberano-doctor                      # auditoria completa somente leitura no terminal (sem alterar arquivos ou pedir sudo)
soberano-doctor --fix                # auto-cura Git, ABI/binários, symlinks, units systemd, GTK/MIME, Polkit e daemons
soberano-doctor --preflight          # pré-voo rápido antes de upgrades do sistema (/, HOME, /boot, db.lck, keyring, kernel)
soberano-doctor --preflight-dotfiles # pré-voo leve usado automaticamente pelo soberano-update antes do git fetch
soberano-doctor --report             # grava dossiê 100% local e sanitizado em ~/soberano-diagnostico-AAAAMMDD-HHMMSS.md
soberano-doctor --fix --report       # executa auto-cura primeiro e grava o dossiê final sanitizado
soberano-doctor --json               # saída JSON estruturada (zero dependências externas, pronta para scripts/CI)
soberano-doctor --quiet              # visão compacta exibindo apenas WARN/FAIL e ações sudo pendentes
```

**O que ele audita e protege:**
- **Binários & ABI rolling (`ldd`)**: testa os 25 binários Rust na CPU local, detecta bibliotecas `.so` ausentes após updates rolling do Arch/CachyOS (recompilando com `tools/build.sh --if-broken` no `--fix`), valida `libsoberano_lwe_mouse.so` e executa `soberano-lock-rs --check` + `soberano-bar-rs --check`.
- **Sessão Wayland ao vivo**: verifica `hyprctl configerrors`, shader `#version 300 es`, `soberano-bar-rs` (`0 GPU FDs`), `awww-daemon` (com detector de processos zumbis `<defunct>`), `soberano-soundd-rs`, IPC e modo degradado/fail-safe do `soberano-audiod`, `soberano-polkit.service` (encerra `hyprpolkitagent` conflitante), `xdg-desktop-portal-hyprland`, `0 GPU FDs` nos HUDs Cairo, symlinks quebrados em `~/.config/systemd/user` e estado órfão de live wallpaper (com `reset-failed` restrito às units Soberano).
- **Higiene, pré-voo & helpers root**: impõe pisos em MiB para `/`, `$HOME` e `/boot`/`/efi` separados, detecta locks órfãos de `pacman`/Git, valida `/etc/pacman.d/gnupg` (`pubring.kbx`/`pubring.gpg`), roda `pacman -Dk`, alerta cache `/var/cache/pacman/pkg` inflado, lista `.pacnew` críticos, verifica kernel em execução vs `/usr/lib/modules` e initramfs, acusa cópias root defasadas via `cmp -s` (`soberano-power-helper`, `soberano-sysup-helper`, `soberano-greeter`), alerta status `error`/`deferred_*` do Modo Autônomo, verifica prontidão de hibernação S4 e lista pacotes legados removíveis. Roda automaticamente em `--preflight` no `soberano-sysup-run` e em `--preflight-dotfiles` no `soberano-update`.
- **Dossiê local sem vazamentos (`--report`)**: inclui tabela real de PSS/RSS via `/proc/<pid>/smaps_rollup`, probes de hardware/S4, status autônomo e journals, mascarando automaticamente `$HOME`, tokens GitHub/Steam, JWTs e senhas.

---

## Estrutura do Projeto

```text
soberano/
├── assets/
│   └── screenshots/        # Capturas reais do desktop, do overview e das ferramentas
├── bench/
│   └── run.sh              # Benchmark local reprodutível (PSS/RSS/Privado + latência IPC)
├── config/
│   ├── hypr/               # Configuração modular em Lua nativo (hyprland.lua)
│   ├── wayle/              # Configuração da shell (schema 0.7.0, lida pelo soberano-bar-rs) + ícones custom (Beastie)
│   ├── matugen/            # Templates Material Design 3
│   ├── kitty/              # Terminal acelerado por GPU
│   ├── btop/               # Monitor de recursos com tema dinâmico
│   ├── systemd/user/       # Units do timer de auto-atualização contínua
│   ├── fastfetch/
│   └── fish/
├── scripts/
│   ├── soberano-update.sh        # Motor de sincronização contínua Git
│   ├── soberano-doctor.sh        # Auditoria forense 9 domínios, pré-voo (--preflight), auto-cura (--fix) e dossiê local (--report/--json)
│   ├── soberano-migrate.sh       # Executor das migrações versionadas (--list, --dry-run, --retry)
│   ├── soberano-overview.sh      # Launcher do overview nativo (auto-recupera o binário)
│   ├── soberano-setup-greeter.sh # Migração segura de DM/lockscreen (manter/substituir/remover + rollback automático)
│   ├── soberano-cleanup-legacy.sh # Remoção segura de legados (wayle-bin, pavucontrol, hyprlock, swaylock, quickshell, etc.)
│   ├── soberano-bar-rs           # Shell/barra Wayland nativa (0 GTK4, 0 GPU FDs, 13,8–22,4 MB PSS)
│   ├── soberano-launcher-rs      # Lançador unificado (20 layouts + 11 materiais, clipboard, calc, --dmenu)
│   ├── soberano-shot-rs          # Captura congelada + editor vetorial Cairo + Conta-Gotas lupa 11×11
│   ├── soberano-polkitd          # Daemon Polkit headless GIO (0,4–1,09 MB PSS, 0 GTK/Qt/GPU = -95,7% RAM)
│   ├── soberano-polkit-rs        # Diálogo Polkit GTK4 efêmero nos 48 temas
│   ├── soberano-session-rs       # Overlay nativo de sessão, energia e hibernação S4
│   ├── soberano-lock-rs          # Motor unificado 60 FPS wgpu (lockscreen + login greeter --greeter)
│   ├── soberano-audiod           # Daemon/CLI headless PipeWire (2,1–2,6 MB PSS, 0 libs GTK)
│   ├── soberano-audiod-rs        # GUI GTK4 + CLI do Gestor de Áudio Soberano
│   ├── soberano-sysup-rs         # Central unificada de atualização, agendamento e compilação nativa
│   ├── soberano-theme-rs         # Motor nativo + Studio GTK4 6 abas (Temas, Barras, Menu, Bloqueio, Loja)
│   ├── libsoberano_lwe_mouse.so  # Shim Rust LD_PRELOAD (125 Hz + eglSwapInterval(0))
│   └── ...                       # 25 binários nativos Rust no total + shims de compatibilidade
├── tools/                  # 25 crates Rust (25 binários + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Migrações versionadas, idempotentes, com estado por máquina (0001–0010)
├── sounds/
│   └── themes/             # 23 packs × 10 eventos (.opus 48 kHz mono, loudnorm)
├── wallpapers/             # Biblioteca curada de papéis de parede dinâmicos (.webp)
└── install.sh              # Instalador TUI Gentoo-Style com autoprobing
```

---

## Licença

O código deste repositório está sob a **MIT** — use, modifique e redistribua, inclusive comercialmente, mantendo o aviso de copyright. O texto completo está em [`LICENSE`](../../LICENSE).

As imagens em `wallpapers/` são de terceiros e não fazem parte da licença: continuam pertencendo a quem as criou.

---

<p align="center">
  <b>Soberano</b> • Desktop Wayland em Rust para Arch Linux & CachyOS
</p>
