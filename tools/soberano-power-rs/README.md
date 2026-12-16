# Soberano Power & GameMode Engine (`soberano-power-rs`)

Motor nativo em Rust puro (zero dependências externas) que unifica perfis de energia (`eco`, `balanced`, `compute`, `game`), **GameMode Extreme** (`Super + G` / `Super + F1` / `Super + F2`), **Hibernação & Dormir Híbrido** multi-hardware (`--hibernate`, `--suspend-then-hibernate`, `--hibernate-status`, `--hibernate-setup`) e encerramento seguro do processo em foco (`--kill-active` em `Super + Shift + Q`), substituindo `GameMode.sh`, `soberano-power-profile.sh`, `soberano-hw-lib.sh` e `KillActiveProcess.sh`.

- **Zero `sudo` interativo**: usa o helper root dedicado `/usr/local/libexec/soberano-power-helper` (instalado pelo `install.sh` como `root:root 0755` com regra `sudoers.d` sem curingas restrita apenas às 6 ações literais `--apply-hw <eco|balanced|compute|game-on|game-off|game-off-eco>`), ou fallback `timeout 5 sudo -n`. Nunca trava em `SIGTTIN` nem dispara bloqueio `pam_faillock`.
- **Visual e áudio primeiro (`v2.2.0`)**: ao sair do GameMode, restaura `hyprctl reload`, reabre o Wallpaper Engine ativo via `wallpaper-picker-rs --live-restore` (sem duplicar Matugen ou Wayle) antes de iniciar a barra Wayle — caindo no `awww` estático se o alvo não existir — e ajusta dinamicamente `clock.force-quantum` (`256` em jogo, `0` na saída) no PipeWire.
- **Trava nativa `flock(LOCK_EX | LOCK_NB)`**: impede corrida em cliques duplos rápidos no `Super + G`.
- **Hibernação segura multi-hardware (`v2.2.0`)**: valida `/sys/power/state`, lockdown (`[none]`), swap persistente em disco (ignorando `/dev/zram*`), parâmetros `resume=`/`resume_offset=` e VRAM NVIDIA (`NVreg_PreserveVideoMemoryAllocations=1`, `/var/tmp` em disco e serviços `nvidia-hibernate`/`nvidia-resume`); `--hibernate-setup` configura `Limine` (preservando entradas manuais e `limine-enroll-config`), `systemd-boot` (pula `lockdown`), `GRUB`, `ext4`/`xfs`/`Btrfs` (`pri=10` abaixo do ZRAM) e NVIDIA.
- **Probe direto em `/sys` e `/proc`**: resolve `intel_pstate` / `amd-pstate` vs `acpi-cpufreq` por núcleo (CPUs híbridas P+E), EPP, boost/no_turbo, NVIDIA (`nvidia-smi`) e AMD DPM (`power_dpm_force_performance_level`).

## Uso

```bash
soberano-power-rs --gamemode                # alterna GameMode (Super + G / Super + F1)
soberano-power-rs --menu                    # menu Fuzzel de perfis + hibernar (Super + F2)
soberano-power-rs --eco | --balanced | --compute | --game | --toggle-eco
soberano-power-rs --hibernate               # hiberna em disco se validado (ou abre setup seguro)
soberano-power-rs --suspend-then-hibernate  # dorme na RAM (~1s) e hiberna após 30 min (0W)
soberano-power-rs --hibernate-status [--json]
soberano-power-rs --hibernate-setup         # configurador interativo de hibernação
soberano-power-rs --status | --kill-active | --probe | --dry-run
```

## Build

```bash
./tools/build.sh --only soberano-power-rs
```
