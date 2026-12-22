# `soberano-session-rs`

Overlay visual de Sessão, Energia e Hibernação S4 do Soberano em Rust + GTK4 + `gtk4-layer-shell`, adaptado aos **48 temas** via `soberano-theme-style`.

## Ações & Atalhos

- `L` — Bloquear (`soberano-lock-rs`)
- `S` — Suspender em RAM (`systemctl suspend`)
- `H` — Hibernar em disco S4 (`systemctl hibernate`, habilitado automaticamente apenas quando `/sys/power/state`, swap em disco e `resume=` estão prontos)
- `R` — Reiniciar (confirmação em 2 passos)
- `P` — Desligar (confirmação em 2 passos)
- `E` — Encerrar sessão Hyprland (confirmação em 2 passos)
