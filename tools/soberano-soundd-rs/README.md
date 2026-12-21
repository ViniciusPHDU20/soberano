# Soberano Sound Daemon (`soberano-soundd-rs`)

Daemon e utilitário CLI nativo em Rust para sons interativos do Soberano (substitui `soberano-soundd.py` e toda a lógica dos scripts `soberano-sound*.sh` e `soberano-boot-sound.sh`, reduzidos a shims).

- **Consumo típico**: ~2,6 MB RSS (~0,6 MB privados), `0` wakeups em idle
- **IPC direto**: event-push via `.socket2.sock` + consulta `.socket.sock` do Hyprland sem `fork/exec` de `hyprctl` ou `jq`
- **Reprodução imune ao stream-restore**: `pw-play -P '{"application.name":"soberano-soundd","state.restore-props":"false"}'` — nome próprio e opt-out do stream-restore do WirePlumber; mutar um stream transitório em um mixer não silencia mais todos os sons, e o volume do `sound.conf` sempre vence
- **Comandos integrados**: `--play <evento>`, `--boot` (chime de login aguardando PipeWire, inclusive fallback de temas da Loja), `--ctl <status|on|off|toggle|volume|test|list>`, `--menu` (Fuzzel) e `--bench-ipc`
- **Notificações**: monitora `org.freedesktop.Notifications.Notify` no D-Bus em thread dedicada
- **Fullscreen guard**: silencia eventos ambientes (`open`, `close`, `workspace`, `notify`) sobre jogos/vídeos em tela cheia
- **Compatibilidade**: mesmo `daemon.lock` (`flock`) e `~/.config/soberano/sound.conf` usados pelo `soberano-sound-ctl.sh`

## Build

```bash
./tools/build.sh --only soberano-soundd-rs --clean
```
