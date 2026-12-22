# Soberano Lock (`soberano-lock-rs`)

Lockscreen nativo em Rust para o stack Wayland do Soberano, escrito do zero sobre
`ext-session-lock-v1`. Substitui o `hyprlock` na fase de integração e gera o visual
a partir dos 23 temas embutidos + temas externos e da paleta Matugen ativa — sem
QML, sem Qt/Quickshell, sem Python.

> Licença: MIT (Soberano). O `qylock` (Darkkal44, GPL-3.0) foi usado **apenas como
> referência de layout/comportamento** — nenhum QML, fonte, vídeo ou asset foi
> copiado. Este crate é implementação original.

## Estado

MVP funcional (monitor único ou múltiplos, saída lógica):

- `ext-session-lock-v1` via `smithay-client-toolkit 0.21` (uma lock surface por output, hotplug, buffer scale inteiro)
- render `wgpu 30` + texto `glyphon 0.12`/`cosmic-text 0.19` (com remoção de fontes Emoji do banco interno e snap de peso para evitar fallback de dígitos `0–9`)
- **23 layouts estruturais + 9 presets de material da Loja (`24..=32`)**: vidro fosco, chanfro 45°, sidebar editorial, folha CAD, anéis concêntricos/tracejados, janela CRT, deck cassete, divisão vertical shoji e domo bioluminescente — todos 100% dirigidos por tokens Matugen (zero hex hardcoded)
- fundo automático: segue `soberano_livewallpaper.state` (vídeo em loop via `ffmpeg` 1280x720@30 com fallback estático para itens de vídeo do Wallpaper Engine, ou frame real `palette_<id>.png` para cenas 3D/Web) → `soberano_wallpaper.txt` → wallpaper do tema da Loja → cor sólida
- shader de fundo com **blur 32-tap em disco de Vogel**, `dim`, `grayscale`, `tint`, vinheta e 8 materiais procedurais WGSL (`clean`, `frost`, `scanlines`, `grid`, `hatch`, `washi`, `aurora`, `vignette`)
- shader SDF instanciado (11 primitivas: retângulo, chanfro 45°, vidro fosco com brilho ao cursor, faixa estrutural, moldura dupla gravada, scanlines/grade, anel/círculo giratório tracejado, sublinhado minimalista, halo radial pulsante, feixe giratório de sonar e arco de eclipse solar)
- **animações reativas na GPU a 60 FPS em todos os 23 temas** (`motion.ambient`, `motion.entrance_ms = 520`, `motion.fps = 60`): **12 camadas WGSL dedicadas** (esporos + cáusticas abissais, pétalas sakura em 3 camadas, cortinas de aurora boreal + EQ 9 bandas, chuva neon + scanner tático, fósforo CRT + VU/carretéis, vórtice espiral dimensional, brasas + selo rotativo, corona solar, vidro líquido reativo, vagalumes/bokeh, névoa seda e glint arquitetural/laser), **paralaxe 3D + spotlight ao cursor via `wl_pointer`**, halo expansivo + barra de carga ao digitar, onda de scanner PAM e choque carmim em erro
- **áudio DSP nativo por tema (`[audio]`)**: toca `lock.opus` ao travar, **`key.opus` exclusivo do tema ao digitar a senha** (debounce anti-flood `38 ms`, volume suave `0.68×`, opcional via `key_sound`), `error.opus` em senha incorreta e `open.opus` (fallback `theme.opus`) ao desbloquear usando o pacote de som do **próprio tema escolhido para a tela de bloqueio** (23 packs em `sounds/themes/<slug>/` ou `sounds/` de tema externo da Loja) via `pw-play -P` com `state.restore-props=false`, respeitando mute global (`~/.config/soberano/sound.conf`) e `[audio] enabled`
- seletor independente no **Soberano Studio** (`soberano-theme-rs lock` → aba `Bloqueio · 23`), permitindo escolher um tema de bloqueio separado do desktop (ou `auto`) com miniaturas vetoriais Cairo 1:1 de cada arquitetura, alternar GPU/FPS/Fundo/Som e testar em 1 clique sem alterar `[auth]`
- relógio/data localizados (`pt_BR`/`en_US`), alinhamento `left`/`center`/`right`, nome do usuário, máscara de senha, dica, status
- autenticação PAM em thread dedicada (`pam 0.8`), senha zerada com `zeroize`
- `Caps Lock` em tempo real, shake em senha errada, lockout opcional por tentativas
- tema automático: `soberano_active_theme.txt` / `soberano_active_ext_theme.txt`,
  `matugen-colors.json`, `soberano_livewallpaper.state`, `soberano_wallpaper.txt`, `soberano_active_font.txt`
- overrides por tema externo em `<tema>/lock.toml` (camada entre preset do tema e config do usuário, sem permitir sobrescrever `[auth]` ou `[profile]`)

Integrado ao repo: `tools/build.sh` (`ALL_CRATES` + pacotes `pam`/`pkgconf` + symlinks
`soberano-lock` e `soberano-greeter`), bind `Super+L` / `Ctrl+Alt+L` em `config/hypr/config/binds.lua`,
botão de lock do Wayle (`config/wayle/config.toml`), `install.sh` (pacote `pam` no lugar
do `hyprlock`, `/etc/pam.d/soberano-lock`, config inicial com `service = "soberano-lock"`,
e modo **Greeter `greetd`** via `--greeter` / `/usr/local/bin/soberano-greeter` sobre `wlr-layer-shell`
reutilizando o mesmo motor 60 FPS WGSL + cache sincronizado em `/var/cache/soberano-greeter`).

Ainda fora do MVP (roadmap abaixo): decode de vídeo in-process (`ffmpeg-next`/VAAPI),
efeitos por tema (scanlines/partículas do qylock), avatar, shaders GLSL do pipeline
do Soberano, seletor de layout.

## Arquitetura

```
Wayland (ext-session-lock-v1)          teclado (wl_seat)             PAM thread
        │                                     │                          │
        ▼                                     ▼                          │
┌──────────────────────────────────────────────────────────┐            │
│ LockApp (calloop + sctk)                                 │◄── mpsc ───┘
│  outputs: Vec<OutputEntry>  (lock_surface + wgpu target) │
│  estado: senha (Zeroizing<String>), status, caps, shake  │
└───────────────┬──────────────────────────────────────────┘
                ▼
┌──────────────────────────────────────────────────────────┐
│ GpuState (um device/queue wgpu para todos os outputs)    │
│  bg shader (WGSL) → textura do wallpaper/vídeo           │
│  rect shader (SDF) → campo/pílulas                       │
│  glyphon/cosmic-text → relógio, data, usuário, senha     │
└──────────────────────────────────────────────────────────┘
```

- **Fail-closed**: só existe um caminho para `unlock_and_destroy` — `AuthOutcome::Authenticated`
  vindo do PAM. Qualquer erro de config/tema cai em `theme::minimal()` e ainda bloqueia;
  crash/panic (`panic = "abort"`) encerra o cliente sem desbloquear e o compositor mantém
  a sessão travada. `finished` inesperado do compositor encerra com código 2.
- **Input grab**: garantido pelo protocolo — enquanto a sessão está bloqueada o compositor
  só entrega teclado e ponteiro (`wl_pointer`) às lock surfaces (ponteiro usado apenas para
  paralaxe 3D suave e foco de luz reativo nos shaders, sem jamais enfraquecer o bloqueio).
- **Foco de teclado**: as lock surfaces recebem foco automaticamente; `Enter`/`KP_Enter`
  envia, `Esc` limpa, `Backspace` apaga (com repeat via calloop), `Ctrl+U` limpa.
  `Ctrl`/`Alt` seguram caracteres imprimíveis; caracteres de controle são filtrados.
- **Multi-monitor**: uma lock surface por output; cada configure reconstrói o swapchain
  no tamanho lógico × `buffer_scale` inteiro do output. Novos outputs ganham lock surface
  em `new_output`; outputs removidos são descartados.
- **Senha**: `Zeroizing<String>` no estado; no envio o buffer atual é zerado e uma cópia
  `Zeroizing` vai para a thread PAM, que a destrói (zerada) ao terminar. Nunca é logada.
- **Sem rede, sem clipboard, sem D-Bus**: o binário só fala Wayland, PAM e (se vídeo) spawna
  `ffmpeg` local. Nenhum estado sai da máquina.

## Compilação

Dependências de sistema (Arch): `rust`, `pkgconf`, `pam` (headers), `libxkbcommon`,
`vulkan-icd-loader` (ou GLES), `ffmpeg` (opcional, só para fundo em vídeo).

```bash
cd tools/soberano-lock-rs
cargo build --release
# ou, no padrão do repo (após adicionar o crate ao build.sh):
./tools/build.sh --portable --no-sudo --only soberano-lock-rs
```

O `wgpu 30` é fixado pelo range do `glyphon 0.12`; não atualize um sem o outro.
`pam 0.8` exige `pkg-config pam` e `/etc/pam.d/<serviço>`.

Testes (não tocam na sessão gráfica):

```bash
cargo test
./target/release/soberano-lock-rs --check
./target/release/soberano-lock-rs --print-theme
./target/release/soberano-lock-rs --print-default-config
```

## Uso

```bash
soberano-lock-rs                       # bloqueia a sessão Wayland atual
soberano-lock-rs --config /caminho.toml
soberano-lock-rs --check               # valida config e resolve tema (sem bloquear)
soberano-lock-rs --print-theme
```

> Não rode o locker na sua sessão gráfica de trabalho durante o desenvolvimento; use
> TTY separada/VM/compositor aninhado. Se o binário falhar antes do PAM, a sessão fica
> bloqueada (fail-closed) e só sai por TTY (`pkill soberano-lock-rs` — o compositor
> continua bloqueado) ou pelo compositor.

### PAM

O padrão é `service = "vlock"` (`/etc/pam.d/vlock` → `pam_unix.so` puro, resposta
imediata). Evite `service = "login"` no desktop: em sistemas com `pam_systemd_home`
instalado e `systemd-homed` inativo (caso padrão do Arch/CachyOS), cada tentativa
espera o timeout de ativação D-Bus do homed (~30 s) antes de cair no `pam_unix`.

Para produção o `install.sh` deve instalar um serviço dedicado:

```
# /etc/pam.d/soberano-lock
auth       required                    pam_faillock.so  preauth
auth       [success=1 default=bad]     pam_unix.so      try_first_pass nullok
auth       [default=die]               pam_faillock.so  authfail
auth       optional                    pam_permit.so
auth       required                    pam_faillock.so  authsucc
account    required                    pam_unix.so
```

e o config usa `[auth] service = "soberano-lock"`. O serviço dedicado traz
`pam_faillock` de verdade, sem o custo do `pam_systemd_home`.

## Configuração (`~/.config/soberano-lock/config.toml`)

Arquivo completo comentado: [`config.example.toml`](config.example.toml)
(`soberano-lock-rs --print-default-config`). Todas as chaves são opcionais e chaves
desconhecidas são rejeitadas (proteção contra erro de digitação).

Camadas de merge: **defaults internos** → **`<tema-externo>/lock.toml`** (se o perfil for um
tema externo) → **`config.toml` do usuário**. A config do usuário sempre vence; o
`lock.toml` vence os defaults.

### Tabelas

| tabela | chaves principais | função |
|---|---|---|
| `[profile]` | `theme = "auto"` | `auto`, id `1..=23`, slug embutido ou slug externo |
| `[background]` | `source`, `mode`, `fit`, `blur`, `dim`, `grayscale`, `tint` | fonte do fundo e pós-processamento no shader |
| `[palette]` | `canvas`, `clock`, `date`, `user`, `field_bg`, `field_border`, `field_border_focus`, `input`, `placeholder`, `accent`, `error`, `warning`, `hint`, `overlay` | slots semânticos → token Matugen, `token@alpha` ou hex |
| `[typography]` | `font`, `clock_font`, weights, trackings (em) | fontes e peso/tracking |
| `[clock]` / `[date]` | `x`, `y`, `size`, `format`, (`date`: `uppercase`, `locale`) | relógio e data |
| `[user]` | `show`, `x`, `y`, `size` | nome do usuário |
| `[password]` | `x`, `y`, `width`, `height`, `radius`, `input_size`, `mask`, `show_mask`, `border_width`, `placeholder` | campo de senha |
| `[status]` | `x`, `y`, `size` | linha de status (Verificando/Senha incorreta/lockout/PAM) |
| `[hint]` | `show`, `x`, `y`, `size`, `text` | dica inferior |
| `[auth]` | `service`, `lockout_after`, `lockout_ms`, `max_length` | PAM e política de tentativas |
| `[motion]` | `shake`, `shake_amp`, `shake_ms`, `ambient`, `entrance_ms`, `fps` | shake em senha errada + animações procedurais WGSL a 60 FPS e transição de entrada |
| `[audio]` | `enabled`, `key_sound`, `volume` | sons DSP `.opus` exclusivos do tema da tela de bloqueio (travar, tecla, erro, desbloquear) |

Posições são normalizadas `0.0..=1.0` (o `x,y` é o **centro** do elemento). Tamanhos
são px lógicos na referência 1080p lógica: em 2560×1440 lógico tudo escala por
`altura_lógica / 1080`, e em HiDPI multiplica pelo `buffer_scale` do output.

### Resolução automática do tema (`theme = "auto"`)

1. **Tema externo ativo** (`~/.cache/soberano_active_ext_theme.txt` + diretório em
   `~/.local/share/soberano/themes/<slug>/`):
   - wallpaper = campo `wallpaper` do `theme.toml` (ou `wallpaper.webp`);
   - fonte = `[ui] font_preset` (via `soberano-theme-style::map_font_preset`), fallback
     `base_theme_id`;
   - overrides opcionais em `<tema>/lock.toml` (ex.: blur/dim/cores daquele tema).
2. **Tema embutido** (`~/.cache/soberano_active_theme.txt`, `1..=23`):
   - fonte = `soberano_active_font.txt` (override do usuário) ou
     `ThemeUiStyle::for_theme(id).font_family` de `soberano-theme-style`;
   - wallpaper = `~/.cache/soberano_wallpaper.txt` (wallpaper ativo atual);
   - rótulo = `display_name (built-in #id)`.
3. **Paleta**: `~/.cache/wayle/matugen-colors.json` (variante `mode` = `light`/`dark`,
   fallback `default`/`dark`; slots ausentes usam tokens neutros embutidos).
4. **Fundo**: `mode = "auto"` decide vídeo por extensão; arquivo ausente cai em cor sólida
   (`palette.canvas`) e imprime aviso — nunca impede o lock.

### Formato de cor

- `token` → token Matugen (`on_surface`, `primary`, `surface_container`, ...)
- `token@0.7` → mesma cor com alpha multiplicado (0.0..=1.0)
- `#rrggbb`, `#rrggbbaa`, `#rgb`, `#rgba` → literal

## Inventário do qylock (referência de design)

42 bundles em `themes/`: **24 com vídeo** (`bg.mp4`, incluindo toda a família `pixel-*`),
**17 estáticos** (imagem `bg.png` + `type=color` nos `material-you*`), **1 pasta composta**
(`clockwork/` com `neo-orbital`, `orbital`, `tape`, sem `Main.qml` próprio). 41 têm `Main.qml`
(134–1827 linhas); todos os 41 têm campo de senha, lista de usuário/sessão e animações;
39 importam `QtGraphicalEffects` (blur/glow/sombra); 1 usa `ShaderEffect` (`forest`);
todos carregam fonte local via `FontLoader`.

Famílias de layout observadas → como o Soberano Lock cobre:

| família qylock | exemplos | no Soberano Lock |
|---|---|---|
| relógio gigante topo-centro + campo em pílula + data uppercase | `winter`, `last-of-us`, `star-rail`, `wuwa`, `Genshin` | layout padrão do schema (`[clock] y≈0.27`, `[password]` pílula, `[date] uppercase`) |
| HUD/scanlines com moldura e tipografia mono | `nier-automata`, `R1999_*`, `nothing`, `enfield`, `dog-samurai` | tema embutido #15 (Retro Synth, Fira Mono) via `[typography]` + `[palette]`; efeitos HUD ficam para a fase de shaders GLSL |
| minimalista chapado (Material You / claro) | `material-you`, `material-you-dark`, `field`, `windows_7`, `pixel-coffee` | fundo `mode=color` ou wallpaper + `dim`/`tint` via tokens Matugen |
| cena pixel-art animada (vídeo) | 16 temas `pixel-*` + `paper-mario` | `[background] mode="video"` (ffmpeg pipe 720p) + tema automático |
| blur/glass sobre wallpaper | `bioshock-infinite`, `forest`, `girl-coffee` | `[background] blur/dim/grayscale/tint` no shader de fundo |

O que **não** veio do qylock: código QML, shims SDDM/Quickshell, fontes proprietárias,
vídeos/imagens, scripts. O Soberano Lock não é um pacote de 42 temas bespoke; ele gera o
lockscreen a partir dos temas/tokens que o Soberano já tem, com override por tema.

## Segurança (checklist do MVP)

- [x] fail-closed: sem unlock fora do PAM; config quebrada → `theme::minimal()`; panic aborta
- [x] `ext-session-lock-v1` (o compositor mantém a sessão travada se o cliente morrer)
- [x] senha em `Zeroizing<String>`, zerada no envio/limpeza/drop; nunca logada
- [x] input grab pelo protocolo; teclado via `xkbcommon` do compositor (layout atual do usuário)
- [x] indicador de Caps Lock (`wl_keyboard.modifiers`)
- [x] lockout opcional por tentativas (`auth.lockout_after`/`lockout_ms`)
- [x] mensagem genérica de senha incorreta; erro de PAM não vaza detalhe na UI
- [x] multi-monitor + hotplug + reconfigure + resume (redraw periódico de 100 ms)
- [x] `service` PAM dedicado `/etc/pam.d/soberano-lock` instalado pelo `install.sh` (ainda precisa rodar o instalador na máquina)
- [ ] DPMS/suspend explícitos (hoje delegated ao compositor; redraw no resume)
- [ ] teste de segurança em VM/headless com 2 outputs e resume
- [ ] polimento de acessibilidade (indicador de layout de teclado, etc.)

## Roadmap

1. **Integração no Soberano (feito no repo)**: `install.sh` (binário + `/etc/pam.d/soberano-lock`
   + config inicial), `tools/build.sh` (`ALL_CRATES` + symlink `soberano-lock`), bind
   `Super+L`/`Ctrl+Alt+L` em `config/hypr/config/binds.lua`, botão de lock do Wayle.
   Falta rodar o `install.sh` na máquina (precisa de sudo para o PAM) e aposentar o
   `hyprlock.conf` antigo.
2. **Vídeo nativo**: trocar o pipe do ffmpeg por `ffmpeg-next` + upload direto (VAAPI/CUDA),
   pausa em oclusão/DPMS.
3. **Shaders do Soberano**: portar os GLSL do pipeline atual para WGSL/GLSL-in do wgpu como
   `[theme.shader]` (scanlines HUD, grão, aberração cromática, blur de vidro).
4. **Temas por layout**: campos `[theme.layout]`/presets (minimal, hud, glass, cinematic)
   derivados dos 23 temas + `lock.toml` nos temas externos.
5. **Login gráfico (fase 2)**: greeter Rust sobre `greetd`, sem mexer no SDDM ainda.
