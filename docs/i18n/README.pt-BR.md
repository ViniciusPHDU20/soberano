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
  <img src="../../assets/screenshots/soberano-desktop.webp" alt="Desktop Soberano: Hyprland, barra Wayle e Matugen" width="100%">
</p>

Arquitetura enxuta, modular e de altíssimo desempenho para **Arch Linux** e **CachyOS**, construída do zero sobre **Hyprland (Lua Nativo)**, **Wayle Shell (`wayle-bin` em Rust/GTK4)**, **Matugen (Material Design 3)**, **Fuzzel** e **awww**. O overview de workspaces também é nativo: GTK4 + `wlr-layer-shell`, escrito em Rust neste repositório.

---

## Galeria Visual & Presets

O **Soberano** foi desenvolvido com um motor de temas responsivo integrado ao Material Design 3. Ao trocar o tema, todos os componentes do sistema (Barra Wayle, Dashboard, Hyprland, Kitty, Fuzzel, Btop, GTK, o cursor dual e o pack de sons de interação) se adaptam harmonicamente em milissegundos.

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

> [!TIP]
> **São 23 bundles nativos + Loja GitHub oficial (`ViniciusPHDU20/soberano-themes` · `v3.2.1`) com 25 arquiteturas multi-edge sob demanda verificadas por SHA-256 — 48 fontes oficiais distintas do Arch, 48 pacotes de cursor vetorial exclusivos (`Hyprcursor` + `Xcursor`) e zero asset reaproveitado; todas as capturas são da sessão real, sem mockup.**
> Alterne com **`Super + Ctrl + B`** ou **`soberano-theme`** no terminal (estúdio GTK4 nativo `soberano-theme-rs`, abas **Temas**, **Barras · 26** e **Loja · GitHub**). Cada tema aplica wallpaper, geometria da barra Wayle (26 presets + bordas customizadas), tipografia própria sincronizada em barra/GTK4/HUD/Fuzzel/Kitty, dashboard e esquema Matugen, shaders GLSL 300 es adaptativos, curva de animação, cursor vetorial (`Hyprcursor` + `Xcursor`), emblema SVG e pack de 10 sons DSP em Opus — de uma vez, sem Python residente.

### Som interativo por tema

Cada bundle traz um conjunto próprio de 10 sons sintetizados — não é o mesmo arquivo transposto, é outro instrumento. Um sino de templo, um square distorcido e um pad lento diferem pelas parciais harmônicas e pelo envelope, não só pelo pitch.

| Evento | Dispara em |
| :--- | :--- |
| `theme` | troca de bundle |
| `open` / `close` | janela aberta / fechada |
| `workspace` | troca de workspace |
| `notify` | notificação do Wayle |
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

| HUD de Atalhos (`soberano-keybinds-rs`) | Overview de Workspaces (`soberano-overview-rs`) |
| :---: | :---: |
| <img src="../../assets/screenshots/ferramenta-atalhos.webp" width="100%"> | <img src="../../assets/screenshots/soberano-overview.webp" width="100%"> |

### Guia Rápido de Demonstração (para explorar ou gravar vídeo)

| Recurso | Como abrir | O que mostrar |
| :--- | :--- | :--- |
| **48 Temas + 26 Barras + Bloqueio + Loja** | `Super + Ctrl + B` | Troque entre temas escuros, claros (`Yamanote Shinjuku`, `E-Ink Broadsheet`) e de jogos; barra, fonte, cursor, shader GLSL, sons, painéis abertos mudam juntos — e a aba **`Bloqueio · 23`** permite escolher um tema independente para a tela de bloqueio |
| **Gestor de Áudio PipeWire** | `Super + Alt + O` | Crie canais virtuais (`Jogos`, `Música`, `Voz`), roteie apps por regra/override, crie microfones virtuais com mix e salve cenas TOML — aposenta o `pavucontrol` |
| **Central de Updates & Autônomo** | `Super + Alt + U` ou clique na barra | Escolha perfil (`fast`/`aur`/`source`), atualize **Só Soberano** sem senha ou ative o **Modo Autônomo** (1× senha, `visudo` sem wildcards, adia em jogos/bateria) |
| **Lockscreen Nativo** | `Super + L` | Bloqueio real via `ext-session-lock-v1` (`wgpu` + `glyphon`), **23 arquiteturas vivas a 60 FPS com áudio DSP `.opus` por tema** (12 camadas WGSL, paralaxe 3D + luz ao cursor `wl_pointer`, barra de carga ao digitar, Wallpaper Engine automático), blur 32-tap e PAM fail-closed — aposenta o `hyprlock` |
| **Wallpapers & Oficina Steam** | `Super + W` | Cofre local + aba **Oficina Steam** com login via QR Code, filtros `SFW`/`18+`/resolução e Wallpaper Engine cravado a `165 fps` em monitor `165 Hz` |
| **Overview Ao Vivo** | `Super + A` | Miniaturas em tempo real via `ext-image-copy-capture` e arraste janelas entre workspaces com o mouse |
| **GameMode & Hibernação S4** | `Super + G` / Dashboard | Tearing `immediate`, PipeWire `256` frames, restauração automática do Wallpaper Engine e grade `3×2` com `Hibernar` / `Dormir Híbrido` |
| **Atalhos & Telemetria** | `Super + K` / Clique CPU-RAM | Busca instantânea de atalhos e leitura direta de `/proc` e `statvfs` com 0% de RAM quando fechados |

---

## Destaques da Arquitetura

- **Instalador TUI (`dialog`) com autodetecção de hardware**: identifica GPU (NVIDIA híbrida/dedicada, AMD, Intel ou VM), microarquitetura real da CPU (`znver5`, `alderlake`, `skylake`, etc.), extensões vetoriais e chassi (ativa gestos de touchpad em notebooks). Calibra `CFLAGS="-march=native -O3 -pipe -fno-plt"` e `MAKEFLAGS` com proteção anti-OOM em `/etc/makepkg.conf.d/`.
- **Central de Updates & Modo Autônomo (`soberano-sysup-rs`)**: unifica o perfil escolhido na instalação (`fast` binário, `aur` parcial ou `source` Gentoo-style), sincroniza o Soberano sem `sudo`, oferece agendamento (`Manual`, `Auto 2h`, `Diário HH:MM`) e um **Modo Autônomo Headless** opt-in que atualiza o sistema oficial + Soberano sem pedir senha toda hora, adiando durante jogos, tela cheia ou bateria.
- **Wayle Shell + 48 Temas Completos**: 23 bundles nativos + 25 pacotes na Loja GitHub verificados por SHA-256, 26 presets de barra com pré-visualização Cairo, 48 fontes oficiais do Arch, 48 cursores duais (`Hyprcursor` + `Xcursor`) e 480 sons DSP em `.opus`.
- **Áudio PipeWire & Lockscreen Nativos**: `soberano-audiod` (daemon headless, `2,6 MB PSS`, 0 libs GTK) + GUI temática substituem `pavucontrol`; `soberano-lock-rs` (`ext-session-lock-v1`, `wgpu`, PAM fail-closed) substitui `hyprlock`; `soberano-cleanup-legacy.sh` remove os pacotes antigos somente depois de validar os substitutos.
- **Paleta Matugen & Shaders GLSL**: extração Material Design 3 em tempo real (`Super + Alt + B`) com fallback neutro para wallpapers monocromáticos, sincronismo de temas claros (`matugen_light`) e 19 shaders `#version 300 es` (`Super + Alt + S`).

---

## Por que Rust em vez de Electron ou JavaScript

Shells baseados em JavaScript, GJS ou Electron (como AGS, Noctalia ou painéis web) mantêm uma VM inteira rodando na sessão o tempo todo. No Soberano, a barra (Wayle) e todas as 19 ferramentas próprias são binários nativos em Rust falando direto com Wayland, Hyprland, PipeWire, D-Bus, `/sys` e `/proc`.

### 1. Wayle Shell (`wayle` em Rust)

O Wayle é um projeto upstream — [`wayle-rs/wayle`](https://github.com/wayle-rs/wayle) — adotado aqui como barra do desktop; os utilitários da seção seguinte são deste repositório.
- **Sem pausas de Garbage Collector**: código nativo sem V8/SpiderMonkey evita micro-stutters em monitores de 144Hz–360Hz.
- **Memória contida**: a barra inteira (com notificações, OSD, CAVA, clima, áudio e rede no mesmo processo) fica em torno de **~56 MB privados (~154 MB PSS)**, contra 300–800 MB em shells baseados em JS/Electron.
- **Protocolos diretos**: comunicação direta com `wlr-layer-shell`, `xdg-shell`, PipeWire e D-Bus.

### 2. Utilitários Nativos Soberano (`tools/` em Rust + GTK4)
- **`soberano-overview-rs` (Super + A)**: Overview de workspaces em GTK4 + `wlr-layer-shell`, com miniaturas ao vivo via `ext-image-copy-capture`, arrasto de janelas entre workspaces e retorno automático ao lugar de origem quando o solto acontece fora da grade.
- **`wallpaper-picker-rs` (Super + W)**: Cofre e motor nativo para papéis de parede estáticos (`awww`), **Oficina Steam (`AppID 431960`) integrada com login via QR Code do Steam Mobile**, filtros multi-critério combináveis (`SFW` / `18+` / período / resolução do monitor / gênero / exclusão de `.exe`), aba **Inscritos** (conta + ACF), busca/inscrição direta e pipeline enxuto de miniaturas HTTP/2 com despejo por viewport, além de motores animados (`linux-wallpaperengine` / `mpvpaper`) com transição instantânea sem janela piscando, overlay de shaders (`v3-hardlink` com `_rt_FullDepthBuffer`), scanner `PKGV`, deduplicação canônica da Workshop, painel de `project.json` e Matugen.
- **`libsoberano_lwe_mouse.so` (`soberano-lwe-mouse-shim`, 125 Hz)**: Shared library (`cdylib`) em Rust puro (`libc` mínimo) carregada via `LD_PRELOAD` em todo `linux-wallpaperengine` para sincronizar o ponteiro global do Hyprland direto pelo `.socket.sock` em cenas/partículas reativas ao mouse e aplicar `eglSwapInterval(display, 0)` (pacing EGL no NVIDIA Wayland, evita o bloqueio de vblank que limitava 120/144/165/240 Hz a ~82,5 fps em painel 165 Hz).
- **`display-picker-rs` (Super + M)**: Gerenciador gráfico de monitores, resoluções, taxas de atualização (Hz) e escala HiDPI. Utiliza `gtk4::WindowHandle` integrado à GPU do Hyprland, eliminando qualquer atraso de arrasto do cursor (movimentação 1:1 com latência zero).
- **`soberano-cockpit-bar-rs` (Preset 18)**: Barra inferior GTK4 `layer-shell` do bundle Cockpit Split Dual-Surface — relógio com calendário, notificações, volume e rede em ilhas. Sobe e desce junto com o preset 18 e herda a paleta do Matugen via `~/.config/gtk-4.0/gtk.css`, sem extração de cor própria.
- **`soberano-draft-ruler-rs` (Preset 19 — Blueprint Cyanotype)**: Régua vetorial em GTK4 `layer-shell` + Cairo no topo da tela (com pass-through de ponteiro e stream `--watch-geo`) que desenha escala calibrada em pixels e cotas CAD vivas para a janela em foco via `.socket.sock`/`.socket2.sock`.
- **`soberano-theme-rs` (Super + Ctrl + B — Motor de Temas, Matugen, Animações, Bloqueio & Soberano Studio)**: Motor nativo em Rust + GTK4 para aplicar os 23 temas oficiais, pacotes externos da Loja (`.tar.zst` com verificação SHA-256), 26 presets de barra Wayle, esquemas Matugen (`scheme`), perfis de animação Hyprland (`animations`), configuração cirúrgica do lockscreen (`lock`) e shaders GLSL ES 300 adaptativos — zero `jq` em runtime; inclui o estúdio visual `Soberano Studio` com **4 abas** (`Temas`, `Barras · 26`, `Bloqueio · 23` com pré-visualizações Cairo e botão `Testar agora`, e `Loja`), que muta cantos, bordas, texturas e emblema SVG conforme o tema ativo.
- **`soberano-theme-hud-rs` (Motor Cairo por Tema)**: Binário unificado `--hud <modo>` / `--watch <modo>` para os decks vetoriais, selo *Hanko* flutuante, linha TTY mainframe, cabeçalho editorial suíço, asas corona e os HUDs horológico, sonar, origami, VU PipeWire e bioluminescente.
- **`soberano-soundd-rs` (Daemon + CLI de Som)**: Daemon residente em Rust puro (`0,6 MB` privados / `2,6 MB` RSS, `0` wakeups em idle via `.socket2.sock` + D-Bus) e utilitário integrado (`--play`, `--boot`, `--ctl`, `--menu`) sem dependência de Bash pesado ou `which`, com fallback para temas da Loja GitHub.
- **`soberano-power-rs` (Super + G / F2 / Shift + Q — Energia, GameMode & Kill Ativo)**: Motor zero-deps para perfis (`eco`/`balanced`/`compute`), GameMode Extreme com trava `flock`, helper root endurecido (`/usr/local/libexec/soberano-power-helper`) e encerramento seguro da janela ativa (`--kill-active` lendo `.socket.sock` em Rust puro, sem `jq`).
- **`soberano-lock-rs` (Super + L / Ctrl + Alt + L — Lockscreen Nativo)**: Lockscreen em Rust sobre `ext-session-lock-v1` (wgpu + glyphon) com **23 layouts, materiais, animações reativas na GPU a 60 FPS e áudio DSP `.opus` exclusivo por tema** (`lock`/`key`/`error`/`open` via `pw-play -P` seguindo o próprio tema da tela de bloqueio, + 9 presets de material da Loja GitHub: 12 camadas WGSL com esporos + cáusticas, pétalas 3D, cortinas Aurora + EQ 9 bandas, chuva neon, fósforo CRT + VU/carretéis, vórtice dimensional, brasas + selo rotativo, corona solar, vidro líquido, vagalumes, névoa seda, radar com blips e laser/glint arquitetural), **paralaxe 3D + luz reativa ao cursor via `wl_pointer`**, halo + barra de carga ao digitar, onda de scanner PAM e choque carmim em erro — tudo 100% colorido pelo papel de parede via Matugen (zero hex hardcoded), **blur 32-tap em disco de Vogel**, integração automática com **Wallpaper Engine** (`soberano_livewallpaper.state`: vídeo em loop via `ffmpeg` ou frame real capturado para cenas 3D/Web), seletor independente em `soberano-theme-rs lock`, relógio localizado, Caps Lock ao vivo e PAM em thread dedicada (`/etc/pam.d/soberano-lock`), fail-closed. Substitui o `hyprlock` e também é o alvo do `vlock`/PAM e do botão de lock do Wayle.
- **`soberano-audiod-rs` (Super + Alt + O / `soberano-audio` — Gestor de Áudio)**: Control plane nativo sobre PipeWire/WirePlumber com canais e microfones virtuais (`soberano.channel.*`, `soberano.mic.*` com mix), mixer por aplicativo (regras com prioridade, override persistente e último canal opt-in), perfis automáticos por sink/source padrão, roteamento por links nativos, cenas TOML, daemon JSON-RPC em systemd user, `watch --json` e GUI GTK4 temática; substitui o `pavucontrol` e é a superfície de áudio do cockpit/Wayle.
- **`soberano-keybinds-rs` (Super + K / H / ?)**: HUD interativo de atalhos em Rust + GTK4 + `gtk4-layer-shell`, substituindo a antiga camada PyQt6 + Chromium WebEngine com busca instantânea, abas por categoria e fechamento por `Esc` ou clique fora.
- **`soberano-hardware-menu-rs` (Popover CPU/RAM/Disco)**: Popover de telemetria em Rust + GTK4 que lê `/proc` e `statvfs` diretamente sem forks de subprocesso, com toggle via socket Unix e paleta do Matugen.
- **`soberano-wallpaper-watcher-rs` (Auto-Mute Live Wallpaper)**: Daemon enxuto em Rust que monitora foco/fullscreen do Hyprland via `.socket.sock`/`.socket2.sock` e streams de áudio externos via `pactl` (ignorando o próprio wallpaper e chats ociosos), silencia/retoma o áudio do live wallpaper e pausa/retoma `mpvpaper` em fullscreen real sem polling de `hyprctl`.
- **`soberano-dashboard-rs` (Dashboard Adaptativo)**: Menu interno do dashboard em Rust + GTK4 que muda o emblema da barra, o arquétipo visual interno (Cyber HUD, Apple Control Center, Glass Crystal, Zen Editorial, Retro Mainframe, Drafting Sheet, Portal Lab C-137, Occult Sanctum, Horology, Sonar PPI, Origami Bauhaus, Mastering Deck e Biolum Sanctuary), sliders de volume/player e atalhos conforme o tema ativo.
- **`soberano-cursors-gen-rs` (Motor de Cursores por Tema)**: Compilador paralelo em Rust (`librsvg` + Cairo + ZIP Deflate `.hlc`) que gera e aplica em milissegundos os 48 pacotes duais (23 nativos + 25 da Loja: `Hyprcursor` vetorial + `Xcursor` multi-DPI) adaptados a cada tema.
- **`soberano-sysup-rs` (Central de Atualização, Agendamento, Compilação Nativa & Modo Autônomo)**: Central gráfica GTK4 (`layer-shell`, paridade visual total com os 48 temas via `soberano-theme-style` + `gio::FileMonitor` ao vivo; acesso via clique esquerdo no botão de updates da barra, `Super + Alt + U` ou Fuzzel) e `--cli` que unifica o perfil de compilação em `~/.config/soberano/system.conf` (`fast`/`binary`, `aur`/`partial`, `source` via `pkgctl`/`makepkg -march=native`), permite atualizar **Só Soberano** (sem `sudo`) ou **Atualizar Tudo**, configura agendamento (`Manual`, `Auto (2h)` ou `Diário HH:MM`), oferece **Modo Autônomo Headless** opt-in (1× senha na ativação para instalar `/usr/local/libexec/soberano-sysup-helper` + regra `visudo` sem wildcards + timer `soberano-sysup-auto.timer`, com guarda de jogos/tela cheia/bateria e revogação em 1 clique) e aposentadoria segura de pacotes legados (`pavucontrol`/`hyprlock`/`quickshell`).
- **Compilação Otimizada no Cliente (`target-cpu=native` + `mold`/`lld` + Anti-OOM)**: Durante a instalação via `install.sh` (perfis **Completo** ou **`--minimal`**, modo binário ou **`--source`**), os pacotes e as ferramentas são calibrados para a arquitetura/CPU real do usuário (`x86_64`, Zen 1–5, Intel, VMs ou `aarch64`) com limite seguro de threads por RAM.
- **Organização Modular da Suíte Nativa**: Todo o código-fonte das **20 crates em Rust** (**19 binários**: `soberano-theme-rs`, `display-picker-rs`, `wallpaper-picker-rs`, `soberano-cockpit-bar-rs`, `soberano-draft-ruler-rs`, `soberano-theme-hud-rs`, `soberano-overview-rs`, `soberano-soundd-rs`, `soberano-sounds-gen-rs`, `soberano-power-rs`, `soberano-lock-rs`, `soberano-audiod-rs`, `soberano-audiod`, `soberano-keybinds-rs`, `soberano-hardware-menu-rs`, `soberano-wallpaper-watcher-rs`, `soberano-dashboard-rs`, `soberano-cursors-gen-rs` e `soberano-sysup-rs`; biblioteca interna `soberano-theme-style`; e shared library `soberano-lwe-mouse-shim`) é mantido unificado em `tools/`, com `build.sh` único e um README por crate — o índice completo está em [`tools/README.md`](../../tools/README.md). Zero `jq` nos scripts ou atalhos de runtime.
- **Benchmarks Locais Reprodutíveis**: Rode `./bench/run.sh` (ou `./bench/run.sh --markdown`) para medir em tempo real Privado/PSS/RSS via `smaps_rollup`, CPU%, latência IPC do socket do Hyprland e tamanho dos binários na própria máquina.

| Métrica | Tecnologias Obsoletas (Noctalia / AGS / Electron) | Arquitetura Soberano (Wayle + Rust Nativo) |
| :--- | :--- | :--- |
| **Linguagem & Runtime** | JavaScript / GJS / V8 Engine | **Rust (Código Nativo LLVM)** |
| **Uso de Memória RAM** | 350 MB – 850 MB | **~56 MB privados / ~154 MB de PSS** (redução de >55%) |
| **Latência de Entrada (Frame Drops)** | Alta (Pausas de GC e serialização JSON) | **Zero (Determinístico / Frame Pacing 144Hz+)** |
| **Arrasto de Janela & UI** | Atraso perceptível no ponteiro | **Hardware Accelerated via GPU (`WindowHandle`)** |
| **Otimização de Hardware** | Genérica (Bytecode interpretado) | **Nativa (`-C target-cpu=native`, AVX-512)** |
| **Estabilidade** | Crashes por runtime/node_modules | **Memory Safe, sem Null Pointers, Binários Estáticos** |

---

## Stack de Componentes

| Componente | Binário | Função Principal |
| :--- | :--- | :--- |
| **Compositor** | `Hyprland` (`hyprland.lua`) | Gerenciador de janelas Wayland configurado 100% em Lua nativo (`144Hz`, VRR, Direct Scanout) |
| **Desktop Shell** | `wayle` (`wayle-bin`) | Barra, Central de Notificações, OSD, CAVA, Áudio, Rede, Clima e Integração Nativa Matugen |
| **Overview** | `soberano-overview-rs` | Grid de workspaces com miniaturas ao vivo, arrasto entre workspaces e navegação por teclado (GTK4 + layer-shell) |
| **Motor de Cores** | `matugen` (`matugen-bin`) | Harmonização Material Design 3 sincronizando Wayle, Hyprland, Kitty, Fuzzel, Btop e GTK3/4 |
| **App Launcher** | `fuzzel` | Launcher Wayland ultraleve em C estilizado dinamicamente pelo Matugen |
| **Wallpaper Engine** | `awww` (`awww-daemon`) | Transições fluidas a 144 FPS controladas diretamente pelo Wayle (~2.7 MB RAM) |
| **Terminal & Monitor** | `kitty` + `btop` | Sincronizados em tempo real via templates Matugen |
| **Auto-Updater** | `soberano-update` | Sincronizador contínuo com repositório remoto via git e systemd timer + `soberano-doctor` (`--fix`/`--report`) |

---

## Fluxo do Projeto (Arquitetura v2.3.2)

Apenas **5 processos** permanecem residentes durante toda a sessão (`Hyprland`, `wayle`, `soberano-soundd-rs`, `soberano-wallpaper-watcher-rs` e `soberano-audiod`). Todo o restante (estúdio de temas, live wallpapers, overview, energia, lockscreen, GUI de áudio, menus e atualizações) sobe em binários nativos Rust sob demanda e devolve 100% da RAM ao fechar:

```mermaid
flowchart LR
  subgraph S["01 - Boot e Sessao Residente"]
    Boot["greetd + start-hyprland"] --> Hypr["Hyprland (Lua Nativo)"]
    Hypr --> Wayle["wayle (Barra, OSD, Notificacoes)"]
    Hypr --> Sound["soberano-soundd-rs (.socket2.sock + D-Bus)"]
    Hypr --> Watch["soberano-wallpaper-watcher-rs (Auto-Mute)"]
    Hypr --> Audiod["soberano-audiod (Control Plane PipeWire · 2,6 MB PSS)"]
  end

  subgraph T["02 - Temas, Live Wallpaper e Shaders"]
    Matugen["matugen + soberano-cursors-gen-rs"] --> Targets["Wayle SCSS, Kitty, Fuzzel, Btop, GTK, Cursores"]
    Theme["soberano-theme-rs (23 Temas, 26 Barras, Loja 25 SHA-256)"] --> Matugen
    Theme --> Shaders["GLSL ES 300 + soberano-theme-hud-rs (Cairo)"]
    WP["wallpaper-picker-rs (awww + Oficina Steam QR + LWE 165 fps)"] --> Overlay["Overlay v3-hardlink + PKGV + Shim 125 Hz + EGL(0)"]
    WP --> Matugen
  end

  subgraph O["03 - Utilitarios Sob Demanda (0% RAM parados)"]
    Ondemand["lock-rs, audiod-rs, sysup-rs, overview-rs, keybinds-rs, hardware-menu-rs, dashboard-rs, display-picker-rs"] --> Release["Troca de tema ao vivo (inotify) e 0 MB ao fechar"]
    Power["soberano-power-rs (--gamemode, --eco, --hibernate, --kill-active)"] --> Root["soberano-power-helper (root:root, 6 acoes literais)"]
  end

  subgraph M["04 - Instalacao Fixada, Autonomo e QA"]
    BootInstall["curl install | bash (TAG + COMMIT_PIN) -> install.sh"] --> SysUpd["soberano-sysup-rs + soberano-sysup-helper (visudo opt-in)"]
    SysUpd --> Builds["Perfis binary/partial/source + Guarda Jogos/Bateria + QA Arch/CachyOS"]
  end

  Hypr -->|Super + Ctrl + B / Super + W| T
  Hypr -->|Super + A / K / G / L / Alt+O / Alt+U| O
  BootInstall --> Boot
```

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
O repositório inclui um harness descartável em KVM (`tools/qa-vm.sh`) que valida invariantes estáticas, instalação limpa, sessão real `greetd` → `start-hyprland` → Wayle, todos os 23 temas (0 erros GLSL) e adaptação Matugen tanto em **Arch Linux puro** quanto em **CachyOS real** (`cachyos-v3` + `jack2` + `fish`):

```bash
./tools/qa-vm.sh --static-only        # validações estáticas locais (sem VM)
./tools/qa-vm.sh --distro arch        # VM descartável Arch Linux puro
./tools/qa-vm.sh --distro cachyos     # VM descartável CachyOS real
./tools/qa-vm.sh --distro both        # suíte completa nas duas distros
```

---

## Central de Atualizações & Modo Autônomo

O **Soberano Update** (`Super + Alt + U`, clique esquerdo no botão de updates da barra ou `Soberano Update` no Fuzzel) reúne atualização do sistema e do projeto em um único painel GTK4 (`soberano-sysup-rs`):

- **Perfis unificados (`~/.config/soberano/system.conf`)**: respeita o que o cliente escolheu na instalação — `fast` (binários portáteis), `aur` (AUR + 19 ferramentas Rust compiladas nativamente) ou `source` (pacotes oficiais via `pkgctl`/`makepkg -march=native`).
- **Só Soberano (sem `sudo`) vs Atualizar Tudo**: atualiza só o projeto Soberano sem pedir senha, ou executa o ciclo completo (Arch/CachyOS + AUR + Soberano).
- **Agendamento configurável**: **Manual**, **Auto (2h)** (`soberano-autoupdate.timer`) ou **Diário em `HH:MM`** via drop-in systemd, sempre sem pedir senha para o projeto Soberano e com notificação discreta de pacotes Arch/AUR pendentes.
- **Modo Autônomo Headless (opt-in, 1× senha)**: desativado por padrão; se o cliente quiser delegar também os updates oficiais do sistema ao agendador sem digitar senha toda hora, clica em **Ativar (1× senha)** no painel. Isso instala `/usr/local/libexec/soberano-sysup-helper` (`root:root 0755`), regra `/etc/sudoers.d/50-soberano-sysup` validada por `visudo -cf` sem wildcards e `soberano-sysup-auto.timer`. O ciclo headless adia automaticamente durante jogos/GameMode/tela cheia ou bateria, nunca usa `--overwrite`, nunca reinicia o PC sozinho e pode ser revogado em 1 clique (**Revogar**).
- **Manual via Terminal**: a qualquer momento, o usuário pode rodar:
  ```bash
  soberano-update              # atualiza apenas o projeto Soberano (sem sudo)
  soberano-sysup --cli         # menu interativo completo no TTY
  soberano-sysup --auto-status # verifica o estado do modo autônomo
  ```

### Garantias de atualização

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
| `Super + D` | Lançador de Aplicativos (Fuzzel) |
| `Super + Espaço` | Alternar Janela Flutuante / Tiling |
| `Super + Shift + S` / `Print` | **Captura de Região com Swappy** *(Otimizado para teclados 60% e edição com setas/blur)* |
| `Super + Print` | Captura de Tela Inteira com Swappy |
| `Super + Shift + Print` | Cópia Instantânea de Área para o Clipboard (Sem editor) |
| `Super + A` | Overview de Workspaces (miniaturas ao vivo, arrasto entre workspaces) |
| `Super + Tab` | Próximo Workspace Ocupado (com apps abertos) |
| `Alt + Tab` | Ciclar entre todas as Janelas Abertas |
| `Super + W` | Galeria de Wallpapers GTK4 (Cinema Studio / Wallpaper Animator IA) |
| `Super + Shift + W` | Seletor de Wallpapers Animados (Steam Wallpaper Engine + Matugen) |
| `Super + Alt + W` | Wallpaper Aleatório com Transição + Matugen |
| `Super + Ctrl + B` | Soberano Studio (`soberano-theme-rs` — 23 bundles completos e 26 barras Wayle) |
| `Super + Alt + M` | Controle dos Sons do Sistema (volume, mudo, desligar, testar) |
| `Super + Alt + O` | Gestor de Áudio Soberano (`soberano-audio` — canais, microfones virtuais, apps e cenas PipeWire) |
| `Super + Alt + U` | Central de Atualizações Soberano (`soberano-sysup-rs` — sistema, projeto, perfis e modo autônomo) |
| `Super + Alt + B` | Seletor de Esquemas de Cores Material You |
| `Super + Alt + S` | Alternar Shaders GLSL de Tela (Cyberpunk, CRT, etc.) |
| `Super + Alt + A` | Seletor de Perfis de Animação do Hyprland |
| `Super + V` | Histórico da Área de Transferência (`cliphist` + `fuzzel`) |
| `Super + G` / `Super + F1` | GameMode Competitivo (Clocks GPU Travados + CPU Performance + Zero Overhead) |
| `Super + Shift + P` / `Super + F2` | Menu de Perfis de Energia (Eco Silencioso, Balanceado, Computação, Game) |
| `Super + Shift + E` | Alternar Modo Eco Rápido (Menor Clock & TDP) |
| `Super + M` | Gerenciador de Monitores, Resolução & Taxa Hz (Nativo em Rust) |
| `Super + H` / `Super + K` / `Super + ?` | HUD Visual de Atalhos do Sistema (Soberano) |
| `Super + S` | Alternar Scratchpad Especial (Workspace Oculto) |
| `Super + Ctrl + S` | Mover Janela para o Scratchpad Especial |
| `Super + C` | Abrir Calculadora |
| `Super + E` | Abrir Gerenciador de Arquivos |
| `Super + B` | Abrir Navegador Web |
| `Super + L` | Bloquear Sessão |

### Como Personalizar os Atalhos

- **`config/hypr/config/binds.lua`**: arquivo principal das teclas de atalho (`hl.bind(...)`) e da tecla modificadora `mainMod` (`"SUPER"`). Basta editar e salvar (ou rodar `hyprctl reload` caso o reload automático não dispare):
  ```lua
  hl.bind(mainMod .. " + Q", hl.dsp.window.close())
  hl.bind(mainMod .. " + SHIFT + S", hl.dsp.exec_cmd(scriptsDir .. "/ScreenShot.sh --swappy"))
  ```
- **Overrides à prova de atualização (`config/hypr/config/user_binds.lua`, `user_variables.lua`, `user_rules.lua`)**: arquivos opcionais ignorados pelo Git e carregados pelo `hyprland.lua` após os padrões. Ideal para clientes personalizarem atalhos ou apps sem risco de conflito no `soberano-update`.
- **`config/hypr/config/variables.lua`**: define os programas padrão abertos pelos atalhos (`TERMINAL`, `FILE_MANAGER`, `BROWSER`, `EDITOR`, `CALCULATOR`, `LAUNCHER`) e `NUM_WPM`.
- **`config/hypr/config/inputs.lua`**: layout do teclado (`kb_layout`), perfil de mouse (`accel_profile`) e gestos de touchpad (`hl.gesture`).
- **`tools/soberano-keybinds-rs`**: o HUD visual (`Super + H` / `Super + K`) é um binário nativo em Rust + GTK4 (`gtk4-layer-shell`); ao alterar combinações em `binds.lua`, atualize também o catálogo em `tools/soberano-keybinds-rs/src/main.rs` (e a tabela acima).

---

## Perfis de Energia (CPU + GPU)

O motor `scripts/soberano-power-profile.sh` resolve o perfil pelo hardware real, não por uma lista fixa de modelos.

```bash
soberano-power-profile.sh --menu          # fuzzel (Super + F2 / Super + Shift + P)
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

## Estrutura do Projeto

```text
soberano/
├── assets/
│   └── screenshots/        # Capturas reais do desktop, do overview e das ferramentas
├── bench/
│   └── run.sh              # Benchmark local reprodutível (PSS/RSS/Privado + latência IPC)
├── config/
│   ├── hypr/               # Configuração modular em Lua nativo (hyprland.lua)
│   ├── wayle/              # Configuração do Wayle Shell (schema 0.7.0) + ícones custom (Beastie)
│   ├── matugen/            # Templates Material Design 3
│   ├── fuzzel/             # Launcher Wayland ultraleve
│   ├── kitty/              # Terminal acelerado por GPU
│   ├── btop/               # Monitor de recursos com tema dinâmico
│   ├── systemd/user/       # Units do timer de auto-atualização contínua
│   ├── fastfetch/
│   └── fish/
├── scripts/
│   ├── soberano-update.sh        # Motor de sincronização contínua Git
│   ├── soberano-migrate.sh       # Executor das migrações versionadas (--list, --dry-run, --retry)
│   ├── soberano-overview.sh      # Launcher do overview nativo (auto-recupera o binário)
│   ├── soberano-cleanup-legacy.sh # Remoção segura de legados (pavucontrol, hyprlock, quickshell)
│   ├── soberano-cleanup-quickshell.sh # Remoção assistida do pacote Quickshell
│   ├── soberano-lock-rs          # Lockscreen nativo ext-session-lock-v1 (wgpu + glyphon + PAM)
│   ├── soberano-audiod           # Daemon/CLI headless PipeWire (0 libs GTK)
│   ├── soberano-audiod-rs        # GUI GTK4 + CLI do Gestor de Áudio Soberano
│   ├── soberano-sysup-rs         # Central unificada de atualização, agendamento e compilação nativa
│   ├── soberano-livewallpaper.sh # Shim compatível → wallpaper-picker-rs (Live Wallpapers + Matugen)
│   ├── soberano-power-rs         # Motor nativo Rust de perfis de energia + GameMode + helper root
│   ├── soberano-power-profile.sh # Shim compatível → soberano-power-rs (eco / balanced / compute / game)
│   ├── soberano-sounds-gen-rs    # Sintetizador DSP paralelo em Rust puro (230 sons Opus 48 kHz + loudnorm)
│   ├── soberano-sounds-gen.sh    # Shim compatível → soberano-sounds-gen-rs
│   ├── soberano-sound.sh         # Shim compatível → soberano-soundd-rs --play
│   ├── soberano-soundd-rs        # Daemon + CLI nativa em Rust (.socket2.sock + D-Bus + --boot/--ctl/--menu)
│   ├── soberano-boot-sound.sh    # Shim compatível → soberano-soundd-rs --boot (incl. Loja GitHub)
│   ├── soberano-sound-ctl.sh     # Shim compatível → soberano-soundd-rs --ctl
│   ├── soberano-sound-menu.sh    # Shim compatível → soberano-soundd-rs --menu
│   ├── WallpaperSelect.sh        # Shim compatível → wallpaper-picker-rs (Estático + Matugen + Fuzzel)
│   ├── MatugenSchemeSelect.sh    # Shim compatível → soberano-theme-rs scheme (sem jq + shader refresh)
│   ├── soberano-theme-rs         # Motor nativo de 23 temas, 26 presets Wayle, scheme/animations, shaders GLSL + Studio GTK4
│   ├── WayleBarPresetSelect.sh   # Shim compatível → soberano-theme-rs (26 presets de barra)
│   ├── HyprAnimationsSelector.sh # Shim compatível → soberano-theme-rs animations
│   ├── libsoberano_lwe_mouse.so  # Shim Rust LD_PRELOAD (125 Hz) p/ cursor global no linux-wallpaperengine
│   ├── KillActiveProcess.sh      # Shim compatível → soberano-power-rs --kill-active (sem jq)
│   ├── GameMode.sh               # Shim compatível → soberano-power-rs --gamemode
│   └── KeyBinds.sh               # HUD de atalhos interativo
├── tools/                  # 20 crates Rust (19 binários + lib + cdylib, 0% Python) + tools/README.md
├── migrations/             # Migrações versionadas, idempotentes, com estado por máquina (0001–0006)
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
