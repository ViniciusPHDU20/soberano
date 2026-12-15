# Soberano Theme Craft Standard (Anti-Reskin Engineering Contract)

Todo novo tema do **Soberano** (*Desktop Wayland em Rust*) — seja built-in ou publicado na Loja GitHub (`ViniciusPHDU20/soberano-themes`) — deve obedecer rigorosamente a este padrão. **Reembalar um preset existente trocando apenas wallpaper, shader e cor de borda é proibido.**

---

## 1. Regra de Silhueta Original (Zero Reskin)

Cada tema novo precisa ser reconhecível **em 1 segundo apenas pela silhueta** (mesmo em escala de cinza ou com o wallpaper trocado):

- **Layout Wayle próprio (`wayle_layout` + `[wayle.bar]` + `[wayle.modules.*]`)**: definir combinação própria de módulos, geometria da barra (`bg`, `inset-edge`, `inset-ends`, `scale`, `button-variant`, `button-group-*`), notação de workspaces e hierarquia visual. Nunca herdar silenciosamente o layout inteiro de um `base_preset` sem transformação estrutural real.
- **Borda secundária / HUD exclusivo (`hud_mode`)**: nunca reciclar um instrumento visual de outro tema (ex.: reutilizar fita de losangos do Origami, coroa GMST do Chronos, régua `SOB-016` do Blueprint ou rodapé `禅 // CHAMBER` do Zen em temas com outra identidade). Se o tema pede um instrumento novo — gráfico sparkline ao vivo, torre vertical de gauges radiais, moldura de 4 cantos flutuantes, cápsula lateral centralizada ou espinha L-frame — **implementar o modo dedicado no `soberano-theme-hud-rs` ou criar uma nova ferramenta nativa em Rust**.
- **Composição espacial variada e zero obstrução de janelas**: explorar todas as geometrias possíveis no Wayland/Hyprland — quad-corner sem barra inteiriça, L-frame topo+esquerda, cápsulas flutuantes centralizadas, torres duplas verticais, faixas ferroviárias em esmalte, cabeçalho editorial flutuante ou osciloscópio sem caixa. Todo widget/estampa não-exclusiva (`exclusive_zone = 0`) DEVE rodar em `Layer::Bottom` (janelas abertas ficam sempre por cima e `fullscreen` suprime o desenho); `Layer::Top` com `auto_exclusive_zone_enable()` fica restrito a faixas contínuas finas reservadas em bordas extremas (`24–42px`).
- **Suporte nativo a polaridade clara (`matugen_light`)**: temas de papel pautado, esmalte ferroviário, porcelana, E-Ink ou acrílico fosco devem declarar `matugen_light = true` (`matugen -m light`, `adw-gtk3`, `Papirus-Light`), mantendo contraste real de leitura em GTK3/4, Kitty, Fuzzel, Btop e Wayle.
- **Tipografia exclusiva por tema (48/48 fontes oficiais Arch)**: cada tema (23 built-in ou 25 da Loja) usa uma família tipográfica distinta de pacote oficial `extra` do Arch Linux, sincronizada automaticamente em Wayle (`_theme_font.scss`), ferramentas GTK4 (`soberano-theme-style`), Cairo HUDs (`~/.cache/soberano_active_font.txt`), Fuzzel e Kitty (fontes monoespaçadas).
- **Identidade sensorial completa (0 ativos reciclados na Loja)**: todo tema da Loja deve embutir seus próprios 10 eventos de áudio DSP em `sounds/*.opus` (normalizados em EBU R128 `loudnorm`, lidos com prioridade pelo `soberano-soundd-rs`), emblema vetorial próprio (`emblem.svg`), curva declarativa `[animation]` em `theme.toml` e cursor vetorial dedicado (`Hyprcursor` + `Xcursor`) em `soberano-cursors-gen-rs`.
- **Invariante GTK4 para ícones simbólicos (`emblem.svg` / `*-symbolic.svg`)**: desenhar apenas formas fechadas com `fill="currentColor"` (usando `fill-rule="evenodd"` para anéis e recortes vazados); nunca depender de `fill="none" stroke="currentColor"`, pois o recolorimento simbólico do GTK4 descarta ou distorce traços abertos.

## 2. Adaptação 100% Dinâmica ao Papel de Parede

Qualquer tema (built-in ou Loja) deve continuar coerente se o usuário trocar o wallpaper depois com `Super + W`:

- **Zero hex hardcoded em `bar.scss`**: usar apenas tokens do Wayle/Matugen (`var(--bg-base)`, `var(--bg-surface)`, `var(--fg-default)`, `var(--accent)`, `color-mix(in srgb, ...)`), com exceção única de preto/branco neutros para sombras/transparências (`rgba(0,0,0,...)` / `rgba(255,255,255,...)`).
- **Shader GLSL ES 300 adaptativo (`#version 300 es`)**: declarar `const vec3 SOBERANO_ACCENT` e `const vec3 SOBERANO_HIGHLIGHT` para retintagem automática via `WallpaperSelect.sh` / `soberano-theme-rs` quando o wallpaper muda.
- **HUDs Cairo em Rust**: sempre recarregar a paleta viva de `~/.config/gtk-4.0/colors.css` (`accent_color`, `window_fg_color`, `destructive_color`).
- **Suíte GTK4 adaptativa**: definir a seção `[ui]` completa em `theme.toml` (`shell_radius`, `card_radius`, `control_radius`, `pill_radius`, `shell_bw`, `font_preset`, `title_transform`, `letter_spacing`, `studio_title`) para que Studio, Keybinds, Hardware Menu, Wallpaper Picker, Display Picker, Overview e Sysup mutem de acordo com o tema ativo.

## 3. Segurança, Portabilidade e QA Obrigatório na VM Limpa

- **Portabilidade x86-64**: todo binário Rust em `scripts/*-rs` deve compilar com `RUSTFLAGS="-C target-cpu=x86-64"` (`0` instruções AVX-512 `%zmm`).
- **Invariante Wayle 0.7.1**: `systray` sempre no nível raiz de `left`/`center`/`right`, nunca dentro de um `button-group`.
- **Invariante `matugen_scheme`**: sempre sem prefixo `"scheme-"` (`fidelity`, `tonal-spot`, `vibrant`, `rainbow`, `neutral`, `content`, `expressive`).
- **Invariantes de instalador, keybinds e processos (Arch + CachyOS)**:
  - Proteger provedores conflitantes no `install.sh` via `pacman -T` (`jack` para respeitar `jack2` no CachyOS, `rust` para `rustup`, `NVIDIA-MODULE` para variantes `linux-cachyos-*-nvidia*`) e pré-migrar legados (`pulseaudio`, `pipewire-media-session`).
  - Nunca usar `sudo` interativo (sem `-n` + `timeout`) em scripts/binários disparados por keybind (`GameMode.sh`, `soberano-power-profile.sh`, `soberano-power-rs`); ações privilegiadas de energia passam exclusivamente pelo helper root-owned `/usr/local/libexec/soberano-power-helper` + regra sudoers sem wildcards.
  - Nunca usar `pgrep -x` / `pkill -x` para processos com nome >15 caracteres (`linux-wallpaperengine`, `soberano-soundd-rs`); usar `/proc/<pid>/cmdline`, `pidof` ou `pgrep -f` ancorado.
- **Verificação real obrigatória antes de publicar**:
  1. Gates estáticos (`./tools/qa-vm.sh --static-only`, incluindo 0 arquivos Python) e `cargo clippy --locked --release --all-targets -- -D warnings` + `cargo test --locked --release` nas 17 crates.
  2. Instalação limpa em VM KVM descartável (`porta 2224`, nunca `2222`) nas **duas distros** (`./tools/qa-vm.sh --distro both`: **Arch Linux puro** + **CachyOS real** com repositórios `cachyos-v3`, `jack2`, `fish` e `ID=cachyos`).
  3. Teste real em sessão `greetd` → `start-hyprland` verificando `hyprctl layers`, `hyprctl configerrors` vazio (`0` erros GLSL), `decoration:screen_shader` ativo após `hyprctl reload`, adaptação dinâmica de cores ao trocar wallpaper e `GameMode.sh` sem `NOPASSWD`.
  4. Inspeção visual obrigatória de **todos** os prints `1920x1080` capturados via `grim` antes de commitar ou publicar.
