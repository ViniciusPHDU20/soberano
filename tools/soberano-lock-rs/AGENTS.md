# AGENTS.md — Soberano Lock (`soberano-lock-rs`)

Handoff para qualquer agente que for continuar este crate (melhorias, temas,
efeitos, shaders, vídeo nativo). Leia inteiro antes de mexer.

Estado deste documento: **2026-12-20**, commits `549b574` (crate + integração) e
`84a7d76` (fix do caminho absoluto no bind/Wayle). Push pendente.

---

## 1. Regras do projeto (não negociar)

- **Licença MIT** (Soberano). O `qylock` (Darkkal44, GPL-3.0) é **só referência de
  layout/comportamento** — nunca copiar QML, fontes, vídeos, imagens ou scripts dele.
  Tudo aqui é implementação original.
- **Zero Python / Qt / Quickshell / Electron no runtime.** Rust puro + Wayland
  (`smithay-client-toolkit`), `wgpu`, `glyphon`/`cosmic-text`, PAM, `image`.
  `ffmpeg` só como processo filho enquanto o decode nativo não existir.
- **Fail-closed é sagrado.** O único caminho para `unlock_and_destroy` é
  `AuthOutcome::Authenticated` vindo da thread PAM. Nunca criar atalho de unlock,
  tecla de debug, "unlock se a config falhar", etc. Config quebrada cai em
  `theme::minimal()` e **ainda bloqueia**. `panic = "abort"` no release.
  `finished` inesperado do compositor sai com código 2.
- **NUNCA rodar o locker na sessão viva do operador** (`wayland-1`). Testar só em
  Hyprland aninhado (receita na seção 5), VM ou TTY.
- **Commits só com código/binários.** Config de runtime local fica fora do repo:
  `~/.config/soberano-lock/config.toml`, caches em `~/.cache/`, temas instalados em
  `~/.local/share/soberano/themes/`. O repo `dotfiles` costuma ter alterações locais
  de tema/runtime no working tree — **não stagear nada além dos seus arquivos**
  (`git add <caminhos>` explícitos, nunca `git add -A`).
- **Push/remote é exclusividade do agy.** Enquanto o operador não mudar isso, tudo
  fica local: os outros agentes só commitam localmente (ou deixam o working tree
  pronto) e **não fazem push** para o `origin`.
- Anotar toda alteração relevante em `/home/viniciusphdu/opencode_changes.md`.
- Toda chave TOML nova entra em `Config` (`src/theme.rs`) com
  `#[serde(default, deny_unknown_fields)]`, default sensato e validação em
  `Config::validate()` quando houver faixa. Atualizar junto:
  `config.example.toml`, `README.md` e os testes de `src/theme.rs`.
- Sem stubs/TODO no núcleo. Se não puder testar algo visualmente, diga exatamente
  o que não foi verificado.
- O `install.sh` mexe em `/etc/pam.d/soberano-lock` (sudo) — não rodar sem o
  operador pedir; nesta máquina ele ainda **não foi executado**.

---

## 2. Estado atual

MVP funcional e validado ponta a ponta em Hyprland 0.57.2 **aninhado**:

- `ext-session-lock-v1` via `smithay-client-toolkit 0.21` (feature `"system"`),
  uma lock surface por output, hotplug, `buffer_scale` inteiro.
- Render `wgpu 30` + `glyphon 0.12`/`cosmic-text 0.19`: fundo imagem / vídeo
  (`ffmpeg` pipe RGBA 1280×720@30 em thread "último frame vence") / cor sólida;
  shader de fundo com blur gaussiano 25-tap, `dim`, `grayscale`, `tint`,
  `cover`/`stretch`; shader SDF de retângulos arredondados (campo pílula + pílula
  de Caps Lock); texto centralizado.
- UI: relógio/data localizados (`pt_BR`/`en_US`), nome do usuário, senha mascarada,
  placeholder, dica, linha de status, Caps Lock em tempo real, shake em senha
  errada, lockout opcional, `Esc` limpa, `Enter` envia, `Backspace`/`Ctrl+U`.
- PAM em thread dedicada (`pam 0.8`), senha em `Zeroizing<String>`, default
  `service = "vlock"`.
- Tema automático pelos caches do Soberano (`soberano_active_ext_theme.txt`,
  `soberano_active_theme.txt`, `soberano_active_font.txt`,
  `soberano_wallpaper.txt`, `wayle/matugen-colors.json`).
- Integração no repo `dotfiles`:
  - `config/hypr/config/binds.lua`: `Super+L` / `Ctrl+Alt+L` chamam
    `$HOME/dotfiles/scripts/soberano-lock-rs` por **caminho absoluto** (fallback
    `hyprlock` → `loginctl lock-session`), mantendo o som de lock.
  - `config/wayle/config.toml`: `dropdown-lock-command` idem.
  - `tools/build.sh`: `soberano-lock-rs` em `ALL_CRATES`, checagem de `pam`/`pkgconf`,
    symlink `~/.local/bin/soberano-lock`.
  - `install.sh`: remove `hyprlock` do `SYSTEM_STACK` (minimal e full), instala
    `pam`, cria `/etc/pam.d/soberano-lock` (`pam_faillock` + `pam_unix`, sem
    `pam_systemd_home`) e `~/.config/soberano-lock/config.toml` inicial com
    `service = "soberano-lock"` se não existir.
- Binário portátil em `dotfiles/scripts/soberano-lock-rs` (build
  `./tools/build.sh --only soberano-lock-rs --portable --no-sudo`), symlinks
  `~/.local/bin/soberano-lock` e `soberano-lock-rs`.
- `cargo test`: 11/11. CLI `--check`, `--print-theme`, `--print-default-config`,
  `--version`, `--help` validados contra os caches reais.
- Unlock real validado com a senha do operador no Hyprland aninhado
  (`sessão desbloqueada`, saída 0, compositor destravou).

Pendências operacionais (fora do crate): rodar o `install.sh` na máquina (sudo,
para instalar `/etc/pam.d/soberano-lock` e a config inicial), aposentar o
`config/hypr/hyprlock.conf` antigo e fazer push dos commits.

---

## 3. Mapa dos arquivos

| arquivo | linhas | papel |
|---|---:|---|
| `src/main.rs` | ~160 | CLI (`--config`, `--check`, `--print-theme`, `--print-default-config`, `--version`, `--help`); carrega tema ou cai em `theme::minimal()`; monta `LockApp` |
| `src/app.rs` | ~1007 | Wayland: `ext-session-lock-v1`, lock surfaces por output, hotplug, configure/escala, teclado (`xkbcommon`, repeat via calloop), worker PAM + mpsc, estados (idle/typing/verifying/denied/lockout), shake, unlock só após `Authenticated` → `roundtrip()` → saída |
| `src/render.rs` | ~1172 | `GpuState` wgpu 30: shaders WGSL (fundo + SDF de retângulos), glyphon, upload de textura, alvo sRGB, projeção world→screen, layout de todos os elementos |
| `src/theme.rs` | ~1182 | Schema TOML, defaults, merge em camadas, resolução do tema automático (externo/embutido), tokens Matugen/hex, `Palette`, `ResolvedTheme`, validação, testes |
| `src/auth.rs` | ~39 | Worker PAM (`pam::Client::with_password`, `set_credentials`, `authenticate` = auth + acct_mgmt) → `AuthOutcome` |
| `src/clock.rs` | ~184 | Formatação de data/hora localizada (`pt_BR`/`en_US`) |
| `src/video.rs` | ~187 | Spawn do `ffmpeg` e pipe de frames RGBA; thread de leitura |
| `config.example.toml` | 112 | Config comentada canônica (todas as chaves) |
| `README.md` | ~240 | Docs técnicas, arquitetura, schema, PAM, inventário qylock, roadmap |

Dependências fixadas: `wgpu 30` é preso pelo range do `glyphon 0.12` — **não
atualize um sem o outro**. `sctk 0.21.1` precisa da feature `"system"` para
`conn.backend().display_ptr()`. `Cargo.lock` é versionado (o `.gitignore` do
dotfiles tem `!tools/*/Cargo.lock`).

---

## 4. Build e testes

```bash
cd /home/viniciusphdu/dotfiles/tools/soberano-lock-rs

# build de desenvolvimento (mesmo target dir do repo)
CARGO_TARGET_DIR=/home/viniciusphdu/dotfiles/tools/.target cargo build --release

# testes (não tocam na sessão gráfica)
CARGO_TARGET_DIR=/home/viniciusphdu/dotfiles/tools/.target cargo test

# CLI sem bloquear a sessão
BIN=/home/viniciusphdu/dotfiles/tools/.target/release/soberano-lock-rs
$BIN --check
$BIN --print-theme
$BIN --config /caminho/qualquer.toml --check

# build portátil oficial (instala em scripts/soberano-lock-rs + symlink)
cd /home/viniciusphdu/dotfiles
./tools/build.sh --only soberano-lock-rs --portable --no-sudo
```

Dependências de sistema (Arch): `rust`, `pam`, `pkgconf`, `libxkbcommon`,
`vulkan-icd-loader` (ou GLES), `ffmpeg` (opcional, só para fundo em vídeo).

---

## 5. Como testar de verdade sem travar a sessão real

Só existe um jeito seguro: **Hyprland aninhado**. O Hyprland 0.57.2 exige config
Lua (`hl.config`), não `.conf`.

1. Crie `/tmp/opencode/lock-nested/hyprland.lua`:

```lua
hl.config({
    misc = {
        disable_hyprland_logo = true,
        disable_splash_rendering = true,
        force_default_wallpaper = 0,
        background_color = 0x101418,
        vrr = 0,
    },
    general = { gaps_in = 0, gaps_out = 0, border_size = 0 },
    decoration = { rounding = 0 },
    animations = { enabled = false },
})
hl.on("hyprland.start", function()
    hl.exec_cmd("sh -c '/home/viniciusphdu/dotfiles/tools/.target/release/soberano-lock-rs --config /tmp/opencode/lock-nested/lock.toml > /tmp/opencode/lock-nested/locker.log 2>&1'")
end)
```

2. Suba o aninhado **sem** herdar a sessão do parent:

```bash
cd /tmp/opencode/lock-nested
env -u HYPRLAND_INSTANCE_SIGNATURE -u HYPRLAND_CONFIG \
    Hyprland --config /tmp/opencode/lock-nested/hyprland.lua > hypr.out 2>&1 &
```

Ele cria `wayland-2` (o parent fica em `wayland-1`, intocado). O locker sobe
sozinho pelo `hyprland.start`; aguarde `sessão bloqueada` no `locker.log`.

3. **Screenshot** (`grim` no socket aninhado). O `grim` só entrega frame se a
   janela aninhada (`class=aquamarine`) estiver visível no workspace **ativo do
   parent** — o parent às vezes troca de workspace sozinho:

```bash
export HYPRLAND_INSTANCE_SIGNATURE=<sig da sessão real>
WS=$(WAYLAND_DISPLAY=wayland-1 hyprctl clients -j \
     | jq -r '.[] | select(.class=="aquamarine") | .workspace.name' | head -1)
WAYLAND_DISPLAY=wayland-1 hyprctl dispatch "hl.dsp.focus({ workspace = $WS })"
WAYLAND_DISPLAY=wayland-2 timeout 5 grim -t png out.png
```

4. **Input** sem depender de foco do parent (teclado virtual no socket nested):

```bash
WAYLAND_DISPLAY=wayland-2 wtype 'senhaerrada'
WAYLAND_DISPLAY=wayland-2 wtype -k Return     # envia
WAYLAND_DISPLAY=wayland-2 wtype -k Escape     # limpa
```

Nunca coloque a senha real do operador em script/log; para testar o caminho de
sucesso, peça para o operador digitar na janela aninhada. O caminho de erro
(`Auth_Err (7)` → "Senha incorreta") pode ser testado com string qualquer.

5. **Encerrar**: `kill <pid do Hyprland aninhado>`. O `wayland-2` some, o locker
   morre junto e loga `Broken pipe` — é esperado. O log de cada execução fica em
   `/tmp/opencode/lock-nested/locker.log`.

Exemplo de `lock.toml` de teste (vídeo + layout):

```toml
[profile]
theme = "auto"
[background]
source = "/tmp/opencode/lock-nested/test.mp4"
mode = "video"
fit = "cover"
blur = 3.0
dim = 0.25
[clock]
y = 0.26
size = 190.0
[date]
y = 0.385
[hint]
y = 0.955
```

Vídeo de teste: `ffmpeg -y -f lavfi -i testsrc2=size=1280x720:rate=30 -t 3 \
-pix_fmt yuv420p -c:v libx264 -preset ultrafast test.mp4`.

---

## 6. Pegadinhas já encontradas (não repetir)

- **PATH do Hyprland não inclui `~/.local/bin`.** O bind precisa chamar
  `$HOME/dotfiles/scripts/soberano-lock-rs` direto (foi exatamente por isso que o
  `Super+L` "não fazia nada" na primeira versão). Não voltar para `command -v`.
- **PAM `login` tem `pam_systemd_home.so`** — com `systemd-homed` instalado e
  inativo (padrão Arch/CachyOS), cada tentativa espera ~30 s de timeout D-Bus.
  Por isso o default do crate é `service = "vlock"` (`/etc/pam.d/vlock` =
  `pam_unix.so` puro, negação em ~2–3 s) e o `install.sh` instala o serviço
  dedicado `soberano-lock` com `pam_faillock`. Se a config do usuário apontar
  para `"soberano-lock"` sem o arquivo em `/etc/pam.d/`, o PAM falha.
- **Chaves desconhecidas são rejeitadas** (`deny_unknown_fields`): um typo em
  `lock.toml`/`config.toml` faz `load_effective` falhar → `theme::minimal()` no
  boot (fail-closed) e `--check` sai com código 1 mostrando o campo.
- **`--check` só resolve tema externo se o diretório existir** em
  `~/.local/share/soberano/themes/<slug>/`. Para testar um `lock.toml` novo de
  tema externo ainda não instalado, copie o `lock.toml` para o diretório
  instalado (os 15 temas atuais estão lá) ou instale o pacote via
  `soberano-theme-rs store install <slug>`.
- **`calloop` WARN ocasional** `Received an event for non-existent source
  reg_token=...` ao digitar (repetição de teclado) — cosmético, mas vale
  investigar se incomodar.
- **Sem mouse/pointer no MVP** (o protocolo já bloqueia o ponteiro; não há
  cursor desenhado).
- **`wl_surface.set_buffer_scale(escala_inteira)`** e `RenderTarget` em
  `lógico × scale` — não remover.
- **Aspect ratio do `cover`** foi corrigido no shader (fórmula
  `if vp_aspect > img_aspect { (1, img/aspect) } else { (vp/img_aspect, 1) }`);
  não regredir.
- **Matar o Hyprland aninhado** derruba o locker com `Broken pipe` no log; não é
  bug do locker.
- **`pam_faillock`**: o serviço dedicado grava em `/var/run/faillock/`; em teste
  de senha errada repetida pode trancar a conta conforme a política do sistema.

---

## 7. Sistema de tema — como funciona hoje

Camadas de merge (`src/theme.rs::load_effective`):

```
defaults internos (Config::default)
  < <tema-externo>/lock.toml        (só quando o perfil é um tema externo)
    < ~/.config/soberano-lock/config.toml  (ou --config / SOBERANO_LOCK_CONFIG)
```

- `profile.theme = "auto"`:
  1. se `~/.cache/soberano_active_ext_theme.txt` tem slug válido e
     `~/.local/share/soberano/themes/<slug>/` existe → tema externo;
  2. senão lê `~/.cache/soberano_active_theme.txt` (`1..=23`) → tema embutido
     (`ThemeUiStyle::for_theme(id)` do crate `soberano-theme-style`).
- Também aceita id `1..=23`, slug embutido (`nordic`, `cyberpunk`, `catppuccin`,
  `japanese`, `everforest`, `crimson`, `aurora`, `sakura`, `glass`, `rog`,
  `swiss`, `retro`, `archipelago`, `macos`, `stealth`, `blueprint`, `portal`,
  `baphomet`, `chronos`, `sonar`, `origami`, `tape`, `biolum`) ou slug externo.
- **Tema externo** (`inspect_external`): nome de `theme.toml`; wallpaper do campo
  `wallpaper` (ou `wallpaper.webp`); fonte de `[ui] font_preset` (via
  `map_font_preset`) ou `base_theme_id`; `lock.toml` opcional no diretório do tema.
- **Tema embutido**: fonte de `soberano_active_font.txt` (se `auto`) ou
  `ThemeUiStyle`; wallpaper de `~/.cache/soberano_wallpaper.txt`. **Não existe
  camada de override por tema embutido hoje** — ver tarefa 2.
- **Paleta** (`Palette::resolve`): cada slot aceita token Matugen
  (`on_surface`, `primary`, `surface_container`, ...), `token@alpha`
  (`surface@0.72`) ou hex (`#rrggbb`, `#rrggbbaa`, `#rgb`, `#rgba`). Tokens vêm
  de `~/.cache/wayle/matugen-colors.json`; variante `mode` (`light`/`dark`),
  fallback `default`/`dark`. Prefira **sempre tokens** em `lock.toml` para a
  paleta acompanhar o wallpaper.
- **Fundo**: `background.source` (`auto` = wallpaper do tema/cache; `none` =
  cor; caminho `~/...` ou absoluto), `mode` (`auto|image|video|color`), `fit`,
  `blur` 0..=64, `dim`/`grayscale`/`tint` 0..=1.
- Posições `x,y` são normalizadas 0..=1 (centro do elemento). Tamanhos em px
  lógicos na referência 1080p lógica; escala por `altura_lógica/1080` e pelo
  `buffer_scale`.

Slots de `[palette]`: `canvas`, `clock`, `date`, `user`, `field_bg`,
`field_border`, `field_border_focus`, `input`, `placeholder`, `accent`, `error`,
`warning`, `hint`, `overlay`.

Tabelas: `[profile]`, `[background]`, `[palette]`, `[typography]`, `[clock]`,
`[date]`, `[user]`, `[password]`, `[status]`, `[hint]`, `[auth]`, `[motion]` —
lista completa e comentada em `config.example.toml`.

---

## 8. Próximas tarefas (em ordem sugerida)

### 8.1 `lock.toml` para os 25 temas externos (Loja `soberano-themes`)

Repo: `/home/viniciusphdu/WORKSPACE_CORE/2_Projetos_e_Bots/soberano-themes`

- Cada tema fica em `themes/<slug>/` com `theme.toml`, `wallpaper.webp`,
  `bar.scss`, `shader.glsl`, `emblem.svg`, `sounds/`. O pacote instalado pelo
  `soberano-theme-rs store install` vai para `~/.local/share/soberano/themes/<slug>/`.
- **Adicionar `themes/<slug>/lock.toml`** em cada um dos 25 temas. O
  `soberano-lock-rs` já lê esse arquivo automaticamente (camada entre defaults e
  config do usuário) e o `pack-theme.sh` empacota o diretório inteiro, então o
  arquivo viaja no `.tar.zst` sem mudança no store.
- Temas (25): `acrylic-studio-clean`, `aero-cockpit`, `alpine-sunlit`,
  `amber-vfd-rack`, `aperture-overgrown`, `arctic-sonar`, `black-mesa-hev`,
  `cassette-80s`, `celadon-porcelain`, `city17-combine`, `copper-astrolabe`,
  `counter-strike-tactical`, `cyanotype-cad-pro`, `dota-ancients`,
  `eink-broadsheet`, `kyoto-mirror`, `mannco-tf2`, `neon-gridline`,
  `obsidian-pillars`, `phosphor-matrix`, `ruled-looseleaf`, `solaris-frame`,
  `teenage-field`, `terracotta-clay`, `yamanote-shinjuku`.
  Instalados localmente hoje (15): todos menos `alpine-sunlit`, `arctic-sonar`,
  `black-mesa-hev`, `cassette-80s`, `celadon-porcelain`, `city17-combine`,
  `copper-astrolabe`, `counter-strike-tactical`, `cyanotype-cad-pro`,
  `eink-broadsheet`.
- O que colocar em cada `lock.toml` (só overrides; não repetir o wallpaper):
  - `[background]` `blur`/`dim`/`grayscale`/`tint` conforme a polaridade
    (temas claros → `dim` baixo; HUDs escuros → `dim` maior, `tint` leve).
  - `[palette]` só se algum slot precisar de token diferente do default.
  - `[typography]` tracking/peso para casar com a tipografia do tema (a fonte já
    vem do `theme.toml`).
  - `[clock]`/`[date]`/`[password]`/`[user]`/`[hint]` posições/tamanhos quando
    o layout pedir (ex.: temas HUD com relógio menor e tracking maior; temas
    claros tipo broadsheet com data em cima).
  - Não usar hex fixo; usar tokens Matugen.
- **Empacotar**: `dotfiles/tools/pack-theme.sh <dir_tema> <out_dir>` gera
  `packages/<slug>.tar.zst` determinístico, `previews/<slug>.webp` e
  `registry.json`. Atenção: os `theme.toml` não têm campo `preview`, então o
  script **sobrescreve** `previews/<slug>.webp` com um resize do wallpaper. Para
  não perder os previews atuais: rode o pack em um `out_dir` temporário, copie
  só `packages/<slug>.tar.zst` para o repo e atualize `registry.json`
  (`sha256`, `size_bytes`, `version`, `updated_at`) a partir do registry gerado
  — sem tocar nos outros temas nem nos previews. Bumpar `version` no
  `theme.toml` (o store detecta update por `is_version_newer`).
- **Validar sem bloquear**: copiar o `lock.toml` para
  `~/.local/share/soberano/themes/<slug>/lock.toml` e rodar
  `soberano-lock-rs --config <tmp com profile.theme="<slug>"> --check` (ou
  `--print-theme`), conferindo `perfil`, `fundo`, `fonte` e `paleta`. Validar
  visualmente no Hyprland aninhado com `theme = "<slug>"`.
- Ao terminar: commit no repo `soberano-themes` (código/assets do tema; não
  commitar caches locais) e, se o operador pedir, push.

### 8.2 Camada de `lock.toml` para os 23 temas embutidos (GAP atual)

Hoje só tema externo tem `lock.toml`. Para os 23 embutidos, implementar em
`src/theme.rs` uma camada intermediária entre defaults e config do usuário,
indexada pelo slug do `ThemeUiStyle::for_theme(id)` (ex.:
`include_str!("../themes/<slug>.toml")` ou um `match` para
`toml::Value` embutido), com precedência:

```
defaults < builtin/<slug>.toml < (externo lock.toml) < user config
```

- `resolve_profile` já devolve `ProfileKind::Builtin { id }`; basta mapear
  `id → slug` via `ThemeUiStyle::for_theme(id).slug` e aplicar o merge em
  `load_effective` (mesmo `deep_merge`).
- Adicionar teste em `theme.rs` cobrindo a camada embutida + override do usuário.
- Criar os 23 arquivos (podem ser enxutos, só o que difere do default; o
  inventário de famílias do qylock no `README.md` serve de guia: minimal,
  HUD/scanlines mono, glass, cinematic).
- Validar com `--check` usando `profile.theme = "<slug>"` e
  `SOBERANO_LOCK_CONFIG`/`--config` apontando para configs temporárias.

### 8.3 Presets de layout e efeitos inspirados no qylock

- Adicionar `[theme]`/`layout` ao schema (ex.: `layout = "minimal" | "hud" |
  "glass" | "cinematic"`) ou um mecanismo de preset que só preencha defaults
  antes do merge, para não obrigar cada `lock.toml` a repetir dezenas de chaves.
- Efeitos visuais no shader de fundo (WGSL) ligados por config:
  scanlines (CRT/HUD), grão, aberração cromática, vinheta, glass blur —
  inspirados nas famílias do qylock sem copiar shader de ninguém.
- Se entrar shader customizado, seguir o padrão do `soberano-theme-rs`
  (`shader.glsl` `#version 300 es` adaptativo) ou expor WGSL próprio; validar
  compilação em `--check`/testes.

### 8.4 Vídeo nativo

- Trocar o processo `ffmpeg` por decode in-process (`ffmpeg-next` ou similar +
  VAAPI/CUDA), pausar em oclusão/DPMS e retomar no `configure`. Hoje o pipe
  funciona e é suficiente para o MVP.

### 8.5 Outros itens do roadmap

- Avatar/emblema do tema (o `soberano-theme-rs` tem `emblem.svg` por tema).
- Indicador de layout de teclado, DPMS/suspend explícitos, teste de segurança
  com 2 outputs + resume em VM/headless.
- Rodar `install.sh` na máquina do operador (sudo) para instalar
  `/etc/pam.d/soberano-lock` e trocar a config para `service = "soberano-lock"`.
- Aposentar `config/hypr/hyprlock.conf` antigo quando o `soberano-lock` estiver
  validado na sessão real.
- Fase 2 (não iniciar sem pedido): greeter Rust sobre `greetd` (não mexer no SDDM).

---

## 9. Checklist antes de commitar

- [ ] `cargo test` verde; `cargo check` sem warnings novos.
- [ ] `--check`, `--print-theme`, `--print-default-config` ok contra os caches reais.
- [ ] Teste visual/input no Hyprland aninhado (se mexeu em render/input/app).
- [ ] Nenhum atalho de unlock/debug adicionado; `theme::minimal()` ainda bloqueia.
- [ ] `config.example.toml`, `README.md` e testes atualizados com qualquer chave nova.
- [ ] `git status` limpo dos seus arquivos; só eles staged (não incluir
      alterações locais de tema/runtime do working tree).
- [ ] `opencode_changes.md` atualizado (pedido, arquivos, verificação, observações).
- [ ] Push/remote **não é seu** — só o agy publica (regra atual do operador).
