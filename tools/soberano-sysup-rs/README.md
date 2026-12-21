# soberano-sysup-rs

Central nativa em Rust + GTK4 + `gtk4-layer-shell` para atualização do sistema Arch/AUR, upgrade do projeto Soberano, perfil de compilação nativa e agendamento automático (`soberano-sysup-run.sh` + `soberano-autoupdate.timer`).

## Recursos
- **100% integrado aos 48 temas do Soberano (`soberano-theme-style` + Matugen + inotify live reload):** herda cores, fonte, bordas, raios e texturas do tema ativo, sem cores fixas hardcoded.
- **Perfis unificados (`~/.config/soberano/system.conf`):** respeita e sincroniza o modo escolhido na instalação entre `soberano-sysup-rs`, `soberano-sysup-run.sh` e `soberano-update.sh`:
  - **Pré-compilado (`fast` / `binary`)**: `pacman -Syu` + AUR + sync do Soberano com binários portáteis.
  - **Parcial / Híbrido (`aur` / `partial`)**: `pacman -Syu` + recompila AUR e todas as 19 ferramentas Rust do Soberano nativamente (`-C target-cpu=native`).
  - **Compilação Máxima (`source`)**: baixa PKGBUILDs oficiais (`pkgctl`/GitLab) e compila via `makepkg -march=native` + AUR + toda a suíte Rust.
- **Projeto Soberano integrado:** exibe versão/tag local e commits pendentes, com botão dedicado **"Só Soberano"** (atualiza dotfiles + compila ferramentas Rust conforme o perfil, sem `pacman`/`sudo`) e **"Atualizar Tudo"**.
- **Automação & Horário:** alterna entre **Manual**, **Auto (2h)** ou **Diário em `HH:MM`** via drop-in `~/.config/systemd/user/soberano-autoupdate.timer.d/schedule.conf`, além de notificação opcional (sem `sudo` em segundo plano) para pacotes Arch/AUR pendentes.
- **Limpeza segura de legados:** detecta `pavucontrol`, `hyprlock` e `quickshell` via `soberano-cleanup-legacy.sh --list` somente quando o substituto Rust correspondente já está validado e sem dependentes.
- Suporta `--cli` para TTY headless, `--help` e `--version`.
