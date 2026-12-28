# Spike de topologia — `soberano-audiod` (Fase 0)

**Data:** 2026-12-20
**Ambiente:** CachyOS, kernel `7.3.9-2-cachyos`, PipeWire `1.6.12`, WirePlumber `0.5.21`,
`pipewire-pulse` ativo, `pactl 15.0.0`, `pw-play`/`pw-record`/`pw-cli`/`pw-dump`.
**Isolamento:** todo o spike rodou em um PipeWire próprio dentro de
`dbus-run-session` com `XDG_RUNTIME_DIR=/tmp/soberano-audio-dev/pw-spike/...` e
`PIPEWIRE_REMOTE`/`PIPEWIRE_RUNTIME_DIR` removidos. A sessão gráfica ativa
(`wayland-1`, `XDG_RUNTIME_DIR=/run/user/1000`) não foi tocada.

## Receita do ambiente isolado

```bash
export XDG_RUNTIME_DIR=/tmp/soberano-audio-dev/pw-spike/run
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
unset PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR
dbus-run-session -- bash -c '
  pipewire &          # espera $XDG_RUNTIME_DIR/pipewire-0
  wireplumber &
  pipewire-pulse &
  # sink estável no lugar do dispositivo físico:
  pactl load-module module-null-sink sink_name=test.hw.sink \
    sink_properties=device.description="TestHW"
'
```

> `fusermount3: failed to access mountpoint /run/user/1000/gvfs` e
> `A connection to the bus can't be made` são ruído do `dbus-run-session`/GVFS,
> não do PipeWire.

## Topologia validada

Canal virtual = nó `adapter` com `factory.name=support.null-audio-sink`:

| Propriedade | Valor |
| :--- | :--- |
| `factory.name` | `support.null-audio-sink` |
| `media.class` | `Audio/Sink` |
| `node.name` | `soberano.channel.<id>` |
| `node.description` | `Soberano — <nome>` |
| `node.virtual` | `true` |
| `node.always-process` | `false` (ver correção pós-v2.6.1 abaixo) |
| `node.driver` | `false` |
| `node.group` | `soberano-audiod` |
| `node.force-rate` | `48000` |
| `audio.channels` / `audio.position` | `2` / `FL,FR` |
| `monitor.channel-volumes` | `true` |
| `object.linger` | `false` |
| `priority.session` | `5` |

Rota canal → hardware por **links nativos** (`link-factory`), porta de saída
`monitor_FL`/`monitor_FR` do canal → `playback_FL`/`playback_FR` do sink alvo.
Os proxies dos nós e dos links ficam vivos no cliente; `object.linger=false`
garante que tudo some quando o cliente/daemon morre.

Evidência (PipeWire isolado + daemon real):

```
$ pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Node")
    | [.id, .info.props["media.class"], .info.props["node.name"],
       .info.props["factory.name"]] | @tsv'
...
58  Audio/Sink  soberano.channel.mix  support.null-audio-sink
64  Audio/Sink  test.hw.sink          support.null-audio-sink

$ pw-dump | jq -r '.[] | select(.type=="PipeWire:Interface:Link")
    | [.id, .info["output-node-id"], .info["input-node-id"], .info.state] | @tsv'
69  58  64  active
70  58  64  active
```

Volume/mute: `Props` SPA no nó (`SPA_PROP_channelVolumes` com array Float
`[v, v]` e `SPA_PROP_mute`), com `v = ratio³` (ratio 0–1.5) e leitura via
`subscribe_params`/`enum_params` + `PodDeserializer`. `monitor.channel-volumes=true`
faz o volume do canal valer na saída do monitor.

Mover app: metadata `default`, chave `target.node` no subject do nó do stream
(`set_property(stream_id, "target.node", None, Some(target_id))`). Para devolver
ao padrão: `set_property(stream_id, "target.node", None, None)`. Funciona para
streams novos e vivos; testado com `pw-play` (stream de saída).

## Decisão A vs B

| | A — links `link-factory` | B — `module-loopback` |
| :--- | :--- | :--- |
| Adiciona nó/processamento | não | sim (loopback + clock) |
| Volume/mute do canal | `Props` direto no nó | precisa coordenar loopback |
| Controle da rota | 1 link por par de portas, removível | módulo global, mais difícil de reconciliar |
| Latência | sem bloco extra (medido abaixo) | adiciona buffers do loopback |
| **Decisão** | **escolhida** | descartada para o MVP |

## Latência extra da rota (medida)

Método: burst de 1 kHz (0,25 s, 48 kHz estéreo, 0,5 s de silêncio antes) tocado
com `pw-play --target=<direto|soberano.channel.mix>` e capturado no monitor do
sink com `pw-record --target=test.hw.sink -P stream.capture.sink=true`, 10 pares
alternando a ordem; comparação do onset (primeiro sample > 0,01) entre rota
direta e rota via canal.

```
run  1: direct=  990.9ms chan=  980.2ms delta= -10.7ms
run  2: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  3: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  4: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  5: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  6: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  7: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run  8: direct=  980.2ms chan=  990.9ms delta= +10.7ms
run  9: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
run 10: direct=  980.2ms chan=  980.2ms delta=  +0.0ms
extra latency channel route: median=+0.0 ms  min=-10.7  max=+10.7  n=10
```

**Resultado:** a rota nativa não adiciona latência mensurável além da
quantização de bloco; os deltas são 0 ou ±1 quantum (512 frames / 48 kHz =
**10,67 ms**). O jitter de ±1 bloco vem do agendamento entre os dois streams
(`pw-play` e `pw-record`), não da rota.

## Limpeza em crash / shutdown

- `object.linger=false` nos nós e links: ao matar o daemon com `SIGTERM`
  (ou `SIGKILL`), `pw-dump` mostra **0** nós `soberano.channel.*` e **0** links
  órfãos; os streams voltam ao sink padrão.
- No `SIGTERM` o daemon ainda restaura o sink padrão físico se a cena ativa
  estava em `default_sink_mode = "channel"`, salva `state.json` atomicamente e
  fecha o socket IPC.
- O `probe` inicial em Rust (base do backend) tinha segfault no shutdown ao
  destruir os proxies depois de `mainloop.run()`; a solução foi não derrubar o
  grafo `Rc` no fim da thread (`std::mem::forget(state)` / `forget(attached)`,
  sem esquecer o `reg_listener`). O processo termina em seguida e o PipeWire
  remove os objetos do cliente.

## Achados operacionais

1. **WirePlumber reseta o volume de nó novo.** Logo após o global do nó
   `soberano.channel.*` aparecer, o WirePlumber aplica o volume padrão (100%)
   por cima do `Props` enviado na criação. O backend tenta aplicar o volume no
   global e de novo quando a primeira porta do nó chega; o coordenador mantém
   uma janela curta (`recent_channels`, 2 s) que reaplica o volume/mute da cena
   se o nó divergir. Depois dessa janela o daemon não briga com ajustes
   externos.
2. **`auto_null` some quando surge um sink.** O sink de fallback do WirePlumber
   pode desaparecer quando o primeiro sink real/teste é criado; os testes de
   integração usam um `module-null-sink` estável (`test.hw.sink`) como sink
   físico de mentira.
3. **`pw-record --target=<sink>` sem `-P stream.capture.sink=true`** grava do
   microfone padrão, não do monitor do sink. Para capturar o monitor é preciso
   a propriedade `stream.capture.sink=true` (ou `parec -d <sink>.monitor`,
   que não funcionou de forma confiável neste ambiente).
4. **`adapter` + `support.null-audio-sink`** funciona no PipeWire 1.6.12 sem
   `module-null-sink`; a criação via `core.create_object::<Node>("adapter", props)`
   é assíncrona — o nó interno e as portas só aparecem em globals subsequentes.
5. **`Props` antes do nó existir é descartado**; por isso o coordenador aplica
   o volume/mute da cena depois que o nó aparece no snapshot, e não confia
   apenas no `set_param` da criação.
6. **`target.node` em metadata `default`** funciona para mover `pw-play`/
   streams de saída; `pactl move-sink-input` não foi necessário e não é usado
   pelo backend nativo.
7. **`module-filter-chain`/`module-parametric-equalizer`** existem no PipeWire
   1.6.12; ficam para a Fase 4 (EQ), sem impacto no MVP.

## Critérios de aceite do spike

| Critério | Resultado |
| :--- | :--- |
| Tom roteado por canal virtual com volume/mute | OK (`pw-play` no canal; `wpctl get-volume` reflete 0.50/0.80 e mute) |
| App movido nativamente | OK (metadata `default`/`target.node`; `streams.list` mostra canal/target) |
| Limpeza automática em crash | OK (`object.linger=false`; 0 nós/links após `SIGTERM`) |
| Decisão A vs B documentada | OK (A; latência extra medida: mediana 0 ms, ±1 quantum) |

## Validação headless na VM (2026-12-20)

Ambiente: overlay `~/VMs/soberano-test/soberano-disk.qcow2` (Arch Linux, kernel
7.3.6-arch1-2) iniciado com `./start-vm.sh --headless` (QEMU `-nographic`, sem
dispositivo de áudio, SSH em `127.0.0.1:2222`). Dentro da VM: PipeWire 1.6.12,
WirePlumber 0.5.19, `pipewire-pulse` ativos no manager do usuário, GTK 4.24.2,
Rust 1.100.1, sem sessão gráfica (`WAYLAND_DISPLAY`/`DISPLAY` ausentes).

- **Build limpo a partir do código**: `cargo test --lib --test daemon_fake`
  (9 + 8 OK), `cargo clippy --all-targets` limpo,
  `scripts/pw-isolated-test.sh` 3/3 e
  `./tools/build.sh --only soberano-audiod-rs --portable --no-sudo` →
  `scripts/soberano-audiod-rs` 3,4 MB, 0 instruções AVX-512, symlinks em
  `~/.local/bin`.
- **Achado de dependência**: a VM limpa não tinha `clang`/`libclang` e o
  `bindgen` do `pipewire-sys` panicava no build. `tools/build.sh` passou a
  checar `clang` junto de `pkgconf`/`libpipewire` para `soberano-audiod-rs`;
  após `pacman -Sy clang` o build completou.
- **E2E no PipeWire real da sessão headless** (21/21 verificações):
  canal `mix` criado e roteado com 2 links ao `test.hw.sink`; guarda de volume
  do WirePlumber manteve 40% após 1,6 s; `midia` 50% muted permaneceu estável;
  `pw-play` apareceu em `apps`, `app assign pw-play mix` criou 2 links do stream
  ao canal; volume/mute do stream (30% MUTED); `scene save/load/delete`
  preservou canais, volumes e regra de app; `watch` recebeu `state.changed`;
  `SIGTERM` deixou 0 canais virtuais, manteve o sink físico e restaurou o sink
  padrão; `state.json` salvo.
- **Cena com `default_sink_mode = "channel"`**: `scene load canal` fez
  `pactl get-default-sink` virar `soberano.channel.mix` (status `[modo channel]`);
  `scene load default` voltou ao sink físico. Em modo `hardware`, pedir canal
  como padrão é revertido pelo reconcile (fail-safe documentado); `default.set`
  usa `node.name` (`soberano.channel.mix`), não o id curto do canal.
- **Unidade systemd**: `systemctl --user enable --now soberano-audiod.service`
  → `active`/`enabled`, socket criado, canal roteado; `restart` recria tudo;
  `stop` limpa os canais; journal sem erros.
- **GUI headless**: `gtk4-broadwayd -p 8085 :5` +
  `GDK_BACKEND=broadway BROADWAY_DISPLAY=:5 soberano-audio` ficou viva >4 s,
  Broadway respondeu HTTP 200 na porta 8085, sem crash/panic.
- **Correção de serialização**: `toml 0.8` serializa `f32` via `f64` e gravava
  `volume = 0.4000000059604645` nas cenas salvas; `ChannelConfig.volume` agora
  usa `serialize_volume` (arredonda para 3 casas, `volume = 0.4`), com teste
  unitário `scene_volume_serializes_cleanly`.
- **Ruído do ambiente**: `pactl load-module module-null-sink` feito por um SSH
  é descarregado quando aquele cliente desconecta; os scripts de teste carregam
  e descarregam o sink dentro da mesma sessão.

## Validação na máquina real (2026-12-20)

Ambiente: CachyOS, Hyprland 0.57.2 (Lua), PipeWire 1.6.12, WirePlumber 0.5.21,
saída padrão `alsa_output.pci-0000_01_00.1.hdmi-stereo` (GA104 HDMI / VG270),
fonte padrão `alsa_input.usb-3142_fifine_Microphone-00.analog-stereo`, sinks
físicos HDMI (priority 696) e fifine (priority 1109), Discord/parecord/cava
ativos. Serviço instalado replicando o `install.sh` (unit com `%h/dotfiles`
substituído, seed de `config.toml` e `scenes/default.toml`, `systemctl --user
enable --now soberano-audiod.service`).

- **E2E real**: canal `mix` criado e roteado com 2 links ao HDMI; guarda do
  WirePlumber segurou 40% após 1,6 s; canal `midia` 25% com 2 links; `pw-play`
  apareceu em `apps`, `app assign pw-play mix` criou 2 links stream→mix, volume
  30% + mute aplicados no stream; `scene save/load/delete` restaurou canal,
  volume e regra; streams existentes (Discord/parecord) e sink/fonte padrão
  ficaram intactos; `SIGTERM`/stop removeu os canais virtuais.
- **Cena `default_sink_mode = "channel"`**: `pactl get-default-sink` virou
  `soberano.channel.mix`; ao voltar para `default` (hardware), voltou ao HDMI.
- **GUI na sessão viva**: janela GTK4 mapeada (939×973), tema aplicado, faders
  e apps ao vivo; sobreviveu a `systemctl --user restart` (watcher reconecta);
  `hyprctl reload` carregou o bind `Super + Alt + O` (modmask 72, key O).
- **Achados corrigidos nesta rodada**:
  1. **Default configurado obsoleto**: o WirePlumber mantinha
     `default.configured.audio.sink` apontando para um dispositivo USB
     desconectado (`usb-0c76_USB_PnP_Audio_Device...`) enquanto o efetivo
     (`default.audio.sink`) era o HDMI. O coordenador lia o configurado primeiro,
     deixava `last_hardware_sink` nulo e, ao sair do modo canal, poderia restaurar
     o fifine (maior prioridade) em vez do HDMI. Novo `current_default_sink()`
     prefere o nome efetivo que resolve para um nó conhecido; teste
     `stale_configured_sink_does_not_hide_hardware_default`.
  2. **`auto` no modo canal**: com o sink efetivo sendo o próprio canal,
     `resolve_target_node("auto")` caía no sink físico de maior prioridade
     (fifine). Agora usa `last_hardware_sink` antes do fallback por prioridade;
     teste `channel_mode_auto_target_prefers_last_hardware_sink`.
  3. **GUI sem janela**: `build_ui` não chamava `window.present()`; o GTK4 não
     mapeia `ApplicationWindow` sozinho e o processo ficava vivo no loop sem
     janela (o teste headless via broadway só verificava o processo). Corrigido
     com `window.present()`.
- **Rollback**: `systemctl --user disable --now soberano-audiod.service` +
  `pkill -f '(^|/)soberano-audiod(-rs)?([[:space:]]|$)'`; o sink padrão original está registrado em
  `/tmp/soberano-audio-dev/live-audio-backup.txt` (e o serviço restaura o hardware ao
  parar).

## Spike do microfone virtual e Fase 3 (2026-12-21)

- **Topologia validada em PipeWire 1.6.12 isolado:** `adapter` +
  `factory.name=support.null-audio-sink`, `media.class=Audio/Source/Virtual`,
  `node.name=soberano.mic.<id>`, `node.virtual=true`,
  `node.always-process=true`, `node.driver=false`,
  `node.group=soberano-audiod`, `node.force-rate=48000`, `audio.channels=2`,
  `audio.position=FL,FR`, `monitor.passthrough=true`, `object.linger=false`,
  `priority.session=5`. O nó expõe `input_FL/FR` (direction `in`) e
  `capture_FL/FR` (direction `out`, `port.monitor=true`); apps gravam das portas
  `capture_*`. (No `pw-cli` não-interativo o nó só sobrevive enquanto o cliente
  está vivo; `object.linger=false` derruba o nó ao sair, como esperado.)
- **Portas e links:** `create-link` usa IDs numéricos de nó e porta (não nomes);
  ligar `capture_FL/FR` de uma fonte física (ou `monitor_FL/FR` de um canal) a
  `input_FL/FR` do mic ativa o transporte. Fonte mono (uma porta `capture_MONO`)
  faz fan-out para `input_FL` e `input_FR`.
- **Volume/mute efetivos:** sem `monitor.channel-volumes=true` o passthrough
  saía sempre em nível cheio e ignorava `channelVolumes`/`mute`. Com a prop,
  volume `0.8` (`ratio³ = 0.512`) sobre tom de pico `12000` capturou pico
  `6144`; mute capturou `0`. O backend Rust usa o mesmo `Node::set_param`
  (`SPA_PROP_channelVolumes`/`SPA_PROP_mute`) dos canais.
- **Mix de fontes:** várias portas de saída ligadas ao mesmo `input_FL/FR`
  são somadas pelo PipeWire. Validado no teste de integração: além do monitor
  do sink de teste, o monitor de um canal `soberano.channel.auxmix` foi ligado
  aos mesmos inputs do mic; tom tocado só no canal saiu no mic com pico `6144`.
  O coordenador resolve `source`/`mix` para fonte física (`Audio/Source`) ou
  canal (`Audio/Sink`, usando `monitor_*`), deduplica por id e reconcilia links
  obsoletos em troca/hotplug.
- **Achado do fake/isolado:** `support.null-audio-sink` com `Audio/Source`
  (sem `/Virtual`) criou só uma porta `capture_FR` e falhou ao iniciar em alguns
  casos; `Audio/Source/Virtual` + `monitor.passthrough=true` foi a topologia
  estável. Em sessão isolada fria, `pw-play`/`pw-record` podem levar ~1 s para
  conectar; os testes usam tom de 6 s e margem de 700 ms para não depender de
  timing. `pw-record --target=<mic>` grava das portas `capture_*`.
- **Perfis/regras:** primeira reconciliação só grava o âncora
  `(sink físico, source física)` para não sobrescrever a cena restaurada;
  mudanças posteriores disparam `match_profile` (maior `priority`, empate pela
  ordem) e carregam a cena. `physical_default_sink_name` em modo canal usa o
  hardware alvo do canal default; `physical_default_source_name` cai para a
  fonte física de maior prioridade quando a default some. Overrides manuais
  persistem em `state.json` (`app_overrides`, valor `"default"` = hardware);
  `app.assign` limpa o override; `remember_last_channel` é opt-in.
- **Testes Fase 3:** `cargo test --lib` 17/17, `cargo test --test daemon_fake`
  20/20 (mics, mix/canal, perfis sink/source + unplug/replug, prioridade/
  override/lembrar, suspend/resume, eventos ricos), `cargo clippy --all-targets`
  limpo, `./scripts/pw-isolated-test.sh` 2/2 (canal + mic virtual com captura
  real, mix, mute e destroy).

## Correção pós-v2.6.1 — `start node error -22` e fail-safe (2026-12-24)

- **Causa raiz do `-22`:** `node.always-process=true` faz o PipeWire marcar
  `node->want_driver=true` (`impl-node.c`). O adapter é então iniciado como
  driver antes de os links negociarem formato; o `audioconvert` interno falha o
  comando Start com `-EINVAL` (`setup_convert`: `!in->have_format ||
  !out->have_format`), gerando `spa.audioadapter: can't send command 2` +
  `pw.node: (...) start node error -22`. Reproduzido no PipeWire 1.6.12
  isolado criando o canal com alvo explícito ausente no boot. Com
  `node.always-process=false`, o nó fica `suspended` sem hardware e sobe
  sozinho quando o sink aparece (links ativos; tom de 440 Hz capturado no
  monitor do sink fake com pico 9344).
- **Fail-safe no coordenador:** `channel_usable()` só considera canal utilizável
  se o nó existe na cena ativa, não está em estado `error` e tem link ativo para
  o hardware. Streams ligados/roteados para canal falho, sem rota ou com alvo
  persistido órfão são movidos para o sink físico de fallback e têm o alvo
  limpo (`clear_stream_target`), evitando que o WirePlumber persista a rota
  morta. Em `default_sink_mode="channel"`, canal falho/sem rota devolve o
  padrão ao hardware. Nós virtuais em `error` são recriados após 1 s de graça
  (cooldown de 3 s); `status --json` expõe `degraded` e `failed` para o doctor.
- **Rota persistida pelo WirePlumber:** o restore de `stream-properties` grava
  `target.object` (`object.serial`), que tem precedência sobre `target.node` no
  linking policy do WirePlumber 0.5. O backend agora expõe os dois mapas,
  `move_stream` define ambos e `clear_stream_target` remove ambos; o coordenador
  checa as duas chaves, então um app restaurado para canal morto/sem rota cai no
  hardware e o `"target"` antigo sai do `stream-properties` sem tocar nas rotas
  saudáveis.
- **Recuperação no update:** `migrations/0010-audiod-recovery.sh` reabilita o
  `soberano-audiod.service` desativado como workaround, reinicia se o processo
  ainda mapeia um binário antigo e limpa `failed`/estado degradado. O updater
  também detecta PipeWire por unidade systemd, socket ou processo e compara o
  inode de `/proc/<pid>/exe` com o binário em disco.
- **Testes:** `tests/daemon_fake.rs` cobre falha + fallback + auto-cura
  (`failed_channel_fails_over_stream_and_self_heals`), alvo persistido para
  canal falho, modo canal caindo para hardware, canal sem alvo não capturando
  streams e `target.object` restaurado (`restored_target_object_to_unrouted_channel_falls_back_and_clears_both`);
  `scripts/pw-isolated-test.sh` 3/3.
