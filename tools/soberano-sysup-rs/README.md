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
- **Modo Autônomo Headless (Opt-in, 1× senha na ativação):** quando o cliente ativa explicitamente no painel (ou via `sudo soberano-sysup-rs --install-auto-helper`), instala um helper root-owned imutável em `/usr/local/libexec/soberano-sysup-helper` (`0:0:755`), uma regra `/etc/sudoers.d/50-soberano-sysup` validada com `visudo -cf` e **zero wildcards** (apenas `--helper-pacman-syu`, `--helper-trigger-now` e `--helper-sync-schedule`) e o timer de sistema `soberano-sysup-auto.timer`. Cada ciclo headless verifica GameMode/jogos/tela cheia, bateria descarregando, conectividade e `/var/lib/pacman/db.lck` (adiando sem atrapalhar), executa `pacman -Syu --noconfirm` nos repositórios oficiais assinados, faz drop de privilégio via `runuser` para sincronizar o Soberano e compilar ferramentas Rust no perfil escolhido, avisa se houver AUR pendente ou upgrade de kernel/NVIDIA (nunca reinicia sozinho) e pode ser revogado por completo com 1 clique (`--uninstall-auto-helper`).
- **Acesso rápido:** clique esquerdo no botão de updates da barra Wayle/Cockpit, atalho **`Super + Alt + U`**, entrada **`Soberano Update`** no Fuzzel (`~/.local/share/applications/soberano-sysup.desktop`) ou `soberano-sysup` no terminal.
- **Limpeza segura de legados:** detecta `pavucontrol`, `hyprlock` e `quickshell` via `soberano-cleanup-legacy.sh --list` somente quando o substituto Rust correspondente já está validado e sem dependentes.
- Suporta `--cli` (TTY), `--auto-status`, `--install-auto-helper`, `--uninstall-auto-helper`, `--helper-run-auto [--dry-run]`, `--help` e `--version`.
