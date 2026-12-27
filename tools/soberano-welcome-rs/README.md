# `soberano-welcome-rs` — Soberano Welcome

Apresentação interativa e guia de boas-vindas nativo em Rust + GTK4 para o **Soberano** (*Desktop Wayland em Rust*), ilustrado em 9 páginas por poses exclusivas do mascote FreeBSD (**Beastie**).

## O que oferece

- **9 páginas estruturadas** com navegação por barra lateral, pontos inferiores, setas `←`/`→`, teclas `1..9` e `Esc`:
  1. **Boas-vindas** — visão geral do ecossistema, métricas e filosofia.
  2. **Arquitetura de Pastas (`~/dotfiles`)** — mapa completo e comentado de `config/hypr/`, `config/matugen/`, `tools/`, `scripts/`, `assets/`, `~/.config/soberano/`, `~/.cache/soberano_*` e `~/.local/bin/`.
  3. **Soberano Studio & Temas** — 23 temas + Loja GitHub, 26 barras, 20 menus, 23 telas de bloqueio, `+ Ferramentas · 12` (120 layouts + 9 materiais).
  4. **Ferramentas Soberanas** — `soberano-files-rs`, `soberano-launcher-rs`, `soberano-audiod-rs`, `wallpaper-picker-rs`, `soberano-shot-rs` e utilitários nativos.
  5. **Atalhos Essenciais** — cartões com os atalhos reais de `config/hypr/config/binds.lua`.
  6. **Bare-Metal & Jogos** — latência zero, tearing imediato em jogos, GameMode, perfis de energia e Soberano Steam opcional.
  7. **Atualizações & Soberano Doctor** — 3 perfis de build, preservação de `user_*.lua` e diagnóstico com `--fix`.
  8. **Sobre & Aviso (Transparência)** — projeto inicial mantido por desenvolvedor solo para ajudar a comunidade, avisos honestos sobre eventuais bugs e atualizações contínuas, isenção de responsabilidade sobre apps/serviços de terceiros e futura edição corporativa paga exclusiva para empresas (**somente CNPJ**).
  9. **Tudo Pronto!** — ações rápidas para abrir o Studio, Files e site oficial.
- **100% adaptativo ao Matugen** via `soberano-theme-style` (zero cor hex fixa no CSS, hot-reload ao vivo em tema claro e escuro).
- **Controle persistente de inicialização** (`~/.config/soberano/welcome.conf`):
  - Checkbox no rodapé **"Mostrar esta apresentação ao ligar o PC"**.
  - Quando desmarcado, `soberano-welcome-rs --autostart` sai em `<1 ms` **antes** de inicializar o GTK4 (`0 MB` de RAM no boot).

## Uso

```bash
soberano-welcome                    # abre a apresentação na página 1
soberano-welcome --page 2           # abre direto na Arquitetura de Pastas
soberano-welcome --autostart        # usado no autostart.lua (respeita welcome.conf)
soberano-welcome --disable-startup  # desativa abertura automática no login
soberano-welcome --enable-startup   # reativa abertura automática no login
soberano-welcome --status           # exibe estado atual e assets
```

## Compilação

```bash
./tools/build.sh --only soberano-welcome-rs
./tools/build.sh --portable --only soberano-welcome-rs
```
