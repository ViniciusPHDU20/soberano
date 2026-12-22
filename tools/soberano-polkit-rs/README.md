# `soberano-polkit-rs`

Agente de autenticação Polkit nativo do Soberano em Rust + GTK4 + `gtk4-layer-shell` + GIO System D-Bus (zero crates D-Bus extras, 0 wakeups em idle). Substitui o `hyprpolkitagent` com diálogo modal adaptado aos **48 temas** via `soberano-theme-style`.

## Uso

- Serviço systemd do usuário: `soberano-polkit.service`
- Demonstração visual sem privilégios: `soberano-polkit-rs --preview`
