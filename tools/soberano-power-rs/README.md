# Soberano Power & GameMode Engine (`soberano-power-rs`)

Motor nativo em Rust puro (zero dependências externas) que unifica perfis de energia (`eco`, `balanced`, `compute`, `game`), **GameMode Extreme** (`Super + G` / `Super + F1` / `Super + F2`) e encerramento seguro do processo em foco (`--kill-active` em `Super + Shift + Q`), substituindo `GameMode.sh`, `soberano-power-profile.sh`, `soberano-hw-lib.sh` e `KillActiveProcess.sh`.

- **Zero `sudo` interativo**: usa o helper root dedicado `/usr/local/libexec/soberano-power-helper` (instalado pelo `install.sh` como `root:root 0755` com regra `sudoers.d` sem curingas restrita apenas às 5 ações literais `--apply-hw <eco|balanced|compute|game-on|game-off>`), ou fallback `timeout 5 sudo -n`. Nunca trava em `SIGTTIN` nem dispara bloqueio `pam_faillock`.
- **Visual primeiro**: o corte e a restauração do Hyprland, Wayle e wallpaper executam antes de qualquer ajuste de kernel/sysfs.
- **Trava nativa `flock(LOCK_EX | LOCK_NB)`**: impede corrida em cliques duplos rápidos no `Super + G`.
- **Probe direto em `/sys` e `/proc`**: resolve `intel_pstate` / `amd-pstate` vs `acpi-cpufreq` por núcleo (CPUs híbridas P+E), EPP, boost/no_turbo, NVIDIA (`nvidia-smi`) e AMD DPM (`power_dpm_force_performance_level`).

## Uso

```bash
soberano-power-rs --gamemode        # alterna GameMode (Super + G / Super + F1)
soberano-power-rs --menu            # menu Fuzzel de perfis (Super + F2)
soberano-power-rs --eco | --balanced | --compute | --game | --toggle-eco
soberano-power-rs --status | --kill-active | --probe | --dry-run
```

## Build

```bash
./tools/build.sh --only soberano-power-rs
```
