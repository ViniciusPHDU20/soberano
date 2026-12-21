# Soberano Audio (`soberano-audiod-rs`)

Gestor de áudio nativo do Soberano: **control plane** em Rust sobre PipeWire e
WirePlumber, com canais virtuais, mixer por aplicativo, roteamento persistente,
cenas TOML, CLI, IPC JSON-RPC em Unix socket e UI GTK4 temática (Matugen via
`soberano-theme-style`). O plano de dados continua 100% no PipeWire: este crate
não toca samples, não cria engine RT e não substitui o WirePlumber.

> Licença: MIT (Soberano). Nenhum código de `orion` (GPL-3.0) ou `cross`
> (AGPL-3.0) foi usado. Do `pipeweaver` (MIT) foram aproveitadas apenas ideias
> (topologia `adapter`/`support.null-audio-sink`, regras de app, reconciliação);
> a implementação é original. Veja `PLAN.md` e `docs/spike-notes.md`.

## Estado (Fases 0–3)

- Daemon nativo PipeWire: registro, metadados `default`, `Props` (volume/mute),
  nós virtuais `adapter` + `support.null-audio-sink`, links nativos
  `link-factory`, reconciliação de canais/rotas/streams/defaults/mics/perfis.
- Canais virtuais de saída (`soberano.channel.<id>`) roteados ao sink físico
  (`target = "auto"` segue o sink padrão; um `node.name` fixa o destino).
- Microfones virtuais (`soberano.mic.<id>`, `Audio/Source/Virtual` +
  `monitor.passthrough=true`): fonte física padrão (`auto`), fonte fixa ou canal,
  mix de fontes extras (`mix`), volume/mute cúbicos efetivos no capture
  (`monitor.channel-volumes=true`), múltiplos mics por cena.
- Perfis automáticos por par (sink físico, source física) padrão: globs
  case-insensitive em `sink`/`source`, prioridade, persistidos em `config.toml`;
  troca de default/hotplug carrega a cena correspondente e emite `profile.applied`.
- Regras de app com glob, `priority`, `enabled`; override manual persistente
  (movimento fora do daemon ou `app override`); opção opt-in de lembrar o último
  canal por app (`general.remember_last_channel`).
- Cenas TOML (`scene.list/load/save/delete/duplicate`), modo de sink padrão
  `hardware` (fail-safe) ou `channel` (opt-in por cena), estado atômico.
- IPC JSON-RPC 2.0 newline-delimited em `$XDG_RUNTIME_DIR/soberano-audiod.sock`
  (`0600`, checagem de `SO_PEERCRED`) com stream de eventos `state.changed`
  enriquecido (`changes`, `scene_name`, `default_sink`, `default_source`,
  `timestamp_ms`) e `profile.applied`.
- CLI completa (humana e `--json`), `watch --json` de eventos.
- GUI GTK4 (`soberano-audio`): header com status/saída padrão/cena/salvar/
  iniciar daemon, aba Saída (canais + apps) e aba Cenas; tema ativo do Soberano.
  (Mic/perfis/override da Fase 3 são controlados por CLI/IPC; a aba Microfone
  da GUI fica para o polimento da Fase 4.)
- Backend `FakeBackend` em memória para testes do daemon sem PipeWire.
- Testes: 18 unitários (incluindo guarda de zero hex hardcoded no CSS), 20 integrações do daemon via socket real + fake e 2
  integrações PipeWire real (`#[ignore]`, rodam em PipeWire isolado).

### Consumo e latência (2026-12-21)

- **Dois binários**: `soberano-audiod` (daemon/CLI headless, compilado com
  `--no-default-features`, sem GTK4/GLib/EGL no `ldd`) e `soberano-audiod-rs`
  (GUI GTK4 + CLI). O systemd usa o headless; `soberano-audio` aponta para a GUI.
- **Daemon**: runtime tokio `current_thread` (o loop do PipeWire roda em thread
  própria). Medido na sessão real: **PSS ~4,0 MB** (antes 33,9 MB), **2–3
  threads** (antes 34). Em `--fake`: 3,2 MB / 1 thread.
- **GUI**: uma única thread de RPC persistente (um runtime `current_thread`)
  para todas as ações e refreshes; o pump da thread principal usa
  `async-channel` + `MainContext::spawn_local` (sem timer de 40 ms). Medido em
  idle: **0,03% CPU**, 4 trocas de contexto em 4 s.
- **IPC**: `snapshot.get` devolve `status`, `devices`, `streams` e `scenes` numa
  única chamada (p50 ~0,07 ms); a GUI faz 1 RPC por refresh em vez de 4.
- **Criação de canal**: `wait_for_channel_node` faz polling de 2 ms nos
  primeiros 40 ms (nó aparece no próximo ciclo do registry) e só depois 20 ms.

### Fase 3 — microfone virtual, perfis e regras (2026-12-21)

- **Microfone virtual:** `adapter` + `support.null-audio-sink` com
  `media.class=Audio/Source/Virtual` e `monitor.passthrough=true` expõe
  `input_FL/FR` (alimentação por links) e `capture_FL/FR` (`port.monitor=true`,
  consumido por apps de captura). `node.name=soberano.mic.<id>`,
  `node.group=soberano-audiod`, `node.force-rate`, `object.linger=false`.
- **Volume/mute do mic:** `monitor.channel-volumes=true` faz os outputs de
  captura seguirem `channelVolumes`/`mute` (sem isso o passthrough saía sempre
  em nível cheio). Ratio `0–1.5`, curva cúbica; em volume `0.8` um tom de pico
  `12000` foi capturado com pico `6144` (`12000 × 0.8³`); mute → pico `0`.
- **Roteamento/mix:** o coordenador liga `capture_*` de fontes físicas ou
  `monitor_*` de canais (`soberano.channel.<id>`) aos `input_*` do mic; fonte
  mono faz fan-out para FL/FR; várias fontes ligadas ao mesmo input são somadas
  pelo PipeWire (`mix`). Links obsoletos são removidos na troca/hotplug; o nó
  virtual permanece disponível sem fonte (`linked=false`).
- **Perfis:** `[[profiles]]` em `config.toml` (`scene`, `sink`/`source` globs,
  `priority`). A primeira reconciliação só registra o âncora (não sobrescreve a
  cena restaurada); mudanças de default físico disparam a cena mais prioritária
  que casar. Funciona também em `default_sink_mode = "channel"` (usa o hardware
  alvo do canal default) e faz fallback para a fonte física de maior prioridade
  quando a default some.
- **Regras/override:** `match_app` escolhe a regra habilitada de maior
  `priority` (empate pela ordem da cena). Movimento manual do stream vira
  override persistente (`state.json: app_overrides`, inclusive `"default"` para
  hardware); `app.assign` explícito limpa o override; `remember_last_channel`
  reutiliza o último canal em streams novos quando não há regra/override.
- **Eventos:** `state.changed` traz `changes` (ex.: `channels`, `mics`,
  `overrides`, `profiles`, `devices`, `streams`, `default_sink`), `scene_name`,
  defaults atuais e `timestamp_ms`; troca de perfil emite `profile.applied`.
- **Testes:** FakeBackend cobre criação/hotplug/mono/mix de mic, perfis por
  sink/source com unplug/replug, prioridade/override/lembrar último canal e
  suspend/resume; PipeWire isolado cobre canal e mic (captura real, volume,
  mix de canal, mute e destruição).

Fora do escopo (Fase 4): EQ 3 bandas, medidores peak/RMS, delay/sync, mute
groups, balanço L/R, DSP próprio.

## Arquitetura

```
CLI / GUI GTK4 / watch
        │  JSON-RPC 2.0 (Unix socket, newline-delimited)
        ▼
┌───────────────────────────────────────────────────────────┐
│ soberano-audiod (tokio)                                   │
│  ipc.rs ──► Coordinator (único escritor)                  │
│              ├─ model.rs (Config, Scene, AppRule, canais/mics/perfis) │
│              ├─ store.rs (TOML + state.json atômico)      │
│              └─ backend::AudioBackend                     │
│                    ├─ FakeBackend (testes)                │
│                    └─ PipeWireBackend                     │
└───────────────────────────┬───────────────────────────────┘
                            ▼
              thread PipeWire (MainLoopRc)
              registry / metadata / Props / links
                            ▼
                 PipeWire 1.6 + WirePlumber 0.5
```

- **Um único escritor:** o `Coordinator` valida RPCs, muta a cena ativa, chama
  o backend e reconcilia o grafo (canais, links, streams, default). Nenhum
  lock atravessa `await`.
- **Fail-safe:** `object.linger=false` em nós e links; se o daemon cair, canais
  e mics virtuais somem e os apps voltam ao sink/fonte padrão do WirePlumber.
  Por default o sink padrão continua sendo o hardware
  (`default_sink_mode = "hardware"`).
- **Thread PipeWire:** o backend usa `pipewire` 0.10 (`MainLoopRc`, `CoreRc`,
  `RegistryRc`) e recebe comandos por um canal próprio; snapshots e eventos
  (`Changed`) vão para o tokio por canais `std`/`tokio`.
- **Reconciliação:** a cada comando/evento o coordenador reavalia canais/mics
  faltantes ou órfãos, links (rotas de canais e alimentação/mix de mics), regras
  de app/overrides, defaults e perfis; há debounce de 50 ms e retry de 250 ms
  para operações pendentes (TTL de 3 s).
- **Volume:** ratios 0–1.5; `SPA_PROP_channelVolumes` recebe `ratio³` em array
  Float `[v, v]`; mute em `SPA_PROP_mute`. Leitura por `subscribe_params` +
  `enum_params` + `PodDeserializer`. Canais e mics usam
  `monitor.channel-volumes=true` para o volume/mute valer no monitor/capture.
- **Apps:** metadata `default`, chave `target.node` no subject do stream.
  Regras casam `match_binary`/`match_name` (glob suportado) com `priority` e
  `enabled`; movimento manual vira override persistente por app e é respeitado
  até um `app.assign`/`app.clear-override`.

Detalhes de topologia, latência e achados do spike: `docs/spike-notes.md`.

## Compilação

Dependências de sistema (Arch): `rust`, `pkgconf`, `libpipewire` (headers
`libpipewire-0.3` para `pkg-config`), `clang` (libclang, usado pelo `bindgen` do
`pipewire-sys` em tempo de build), `gtk4` (para a feature `gui`).

```bash
cd tools/soberano-audiod-rs
cargo build --release --bin soberano-audiod-rs                          # GUI + CLI (GTK4)
cargo build --release --no-default-features --bin soberano-audiod      # daemon/CLI sem GTK
# ou, no stack:
./tools/build.sh --only soberano-audiod-rs --portable --no-sudo
```

O `build.sh` gera dois binários em `scripts/`: `soberano-audiod-rs` (GUI/CLI) e
`soberano-audiod` (headless, usado pelo systemd); cria os symlinks
`soberano-audiod` → headless, `soberano-audio` → GUI e `soberano-audiod-rs` → GUI.
Sem a feature `gui` (`--no-default-features`) o daemon/CLI compilam sem GTK4.

## Uso

```bash
soberano-audio                                  # abre a GUI
soberano-audio status
soberano-audio devices
soberano-audio apps
soberano-audio channel list
soberano-audio channel create midia --name "Mídia" --volume 80
soberano-audio channel set-volume midia 80      # 80, 80% ou 0.8; máx. 150%
soberano-audio channel set-mute midia on        # on|off|toggle
soberano-audio channel set-target midia auto    # ou node.name do sink
soberano-audio app assign firefox midia         # binário/nome/glob, ou --stream <id>; --priority N
soberano-audio app override firefox midia       # override manual persistente (ou `default`)
soberano-audio app clear-override firefox
soberano-audio app unassign firefox
soberano-audio app set-volume <stream-id> 60
soberano-audio app set-mute <stream-id> on
soberano-audio mic list
soberano-audio mic create call --name "Chamada" --source auto --mix soberano.channel.mix
soberano-audio mic update mic --mix soberano.channel.mix --volume 90
soberano-audio mic update mic --clear-mix
soberano-audio mic set-source mic auto          # ou node.name físico / canal
soberano-audio mic set-volume mic 80
soberano-audio mic set-mute mic toggle
soberano-audio mic remove call
soberano-audio profile list
soberano-audio profile add fone --sink "*usb*" --priority 10
soberano-audio profile add hdmi --sink "*hdmi*" --source "*fifine*" --priority 5
soberano-audio profile remove 0
soberano-audio default set-sink alsa_output.pci-0000_01_00.1.hdmi-stereo
soberano-audio default set-source alsa_input.usb-...
soberano-audio scene list
soberano-audio scene save jogos --name "Jogos"
soberano-audio scene load default
soberano-audio scene duplicate default backup
soberano-audio scene delete backup
soberano-audio watch                             # eventos state.changed
soberano-audio watch --json                      # eventos crus para Wayle/scripts
soberano-audiod-rs daemon                       # usado pelo systemd
```

Opções globais: `--socket <path>` (ou `SOBERANO_AUDIOD_SOCKET`) e `--json` em
qualquer comando de leitura. O prefixo opcional `ctl` é aceito
(`soberano-audiod-rs ctl status`).

Modo de teste sem PipeWire:

```bash
soberano-audiod-rs daemon --fake \
  --config-dir /tmp/audio/config --state-dir /tmp/audio/state \
  --runtime-dir /tmp/audio/run &
soberano-audiod-rs --socket /tmp/audio/run/soberano-audiod.sock status
```

## Configuração, cenas e estado

- Config: `~/.config/soberano/audio/config.toml` (exemplo em
  `config.example.toml`): `general.default_scene`, `restore_last_scene`,
  `autosave_scene`, `default_sink_mode`, `sample_rate`,
  `remember_last_channel`, `ui.window_width/height` e `[[profiles]]` (`scene`,
  `sink`, `source`, `priority`).
- Cenas: `~/.config/soberano/audio/scenes/<id>.toml` (exemplo em
  `scenes/default.toml`); o nome do arquivo deve casar com `id`.
  `[[channels]]` define `id`, `name`, `target`, `volume`, `mute`;
  `[[mics]]` define `id`, `name`, `source` (`auto`, node.name físico ou canal),
  `mix` (fontes extras somadas), `volume`, `mute`; `[[apps]]` define
  `match_binary`/`match_name`/`channel`/`priority`/`enabled`. Uma cena pode
  escolher `default_sink_mode = "channel"` e `default_channel = "<id>"`.
- Estado: `~/.local/state/soberano/audio/state.json` (escrita atômica
  tmp+fsync+rename): `active_scene`, `last_hardware_sink`, o último
  `volume`/`mute`/`target` por canal, `app_overrides` (pins manuais por app,
  incluindo `"default"`) e `app_last_channel` (memória opt-in).
- O `install.sh` instala `config.toml` e `scenes/default.toml` se ausentes
  (nunca sobrescreve).

## IPC (JSON-RPC 2.0)

Socket Unix em `$XDG_RUNTIME_DIR/soberano-audiod.sock`, uma mensagem JSON por
linha. Requisição: `{"jsonrpc":"2.0","id":1,"method":"...","params":{...}}`.
Resposta: `{"jsonrpc":"2.0","id":1,"result":...}` ou
`{"jsonrpc":"2.0","id":1,"error":{"code":...,"message":...}}`.

Métodos: `status.get`, `devices.list`, `streams.list`, `snapshot.get` (status +
devices + streams + scenes + mics numa chamada), `channel.{list,create,update,
remove,set_volume,set_mute,set_target}`, `mic.{list,create,update,remove,
set_volume,set_mute,set_source,set_mix}`, `profile.{list,add,remove}`,
`app.{assign,override,clear_override,unassign,set_volume,set_mute}`,
`default.set`, `scene.{list,load,save,delete,duplicate}`, `events.subscribe`
(stream de notificações `state.changed` com `revision`, `active_scene`,
`changes`, `scene_name`, `default_sink`, `default_source`, `timestamp_ms`, além
de `profile.applied`).

## GUI GTK4

`soberano-audio` (ou `soberano-audio gui`) abre a janela `org.soberano.audiod`
(980×640 por default, configurável). Usa `soberano-theme-style` para paridade
total com os 48 temas (paleta Matugen, raios, bordas, texturas de superfície e
zero hex hardcoded) com recarga ao vivo via `gio::FileMonitor` (inotify, zero
polling). O header mostra status do daemon, seletor de saída padrão,
seletor de cena, **Salvar cena** e **Iniciar daemon**; a aba **Saída** lista
canais (fader 0–150%, mute, alvo, remover) com criação de canal e os apps
tocados (volume, mute, seletor de canal); a aba **Cenas** carrega, duplica,
remove e salva a cena atual como uma nova. A UI fala só pelo socket IPC, ouve
`events.subscribe` em thread própria e atualiza os widgets na thread principal
via `glib::MainContext::spawn_local` (canal `async-channel`, sem timer de
polling); as ações e refreshes passam por uma única thread de RPC persistente
(`snapshot.get` = 1 RPC por refresh). Linhas são reconstruídas só quando a
estrutura muda (faders atualizam no lugar para não interromper o arrasto).

## Testes

```bash
cargo test --lib                    # 18 unitários (modelo, store, volume, glob, perfis, mics, guarda do fader, devices, CSS sem hex)
cargo test --test daemon_fake       # 20 integrações: Coordinator + IPC + FakeBackend (mics, perfis, regras/override, hotplug/suspend, eventos)
cargo clippy --all-targets          # limpo
./scripts/pw-isolated-test.sh       # 2 testes #[ignore] em PipeWire/WirePlumber isolado (canal + mic virtual)
```

`scripts/pw-isolated-test.sh` sobe um PipeWire + WirePlumber + pipewire-pulse
próprios em `/tmp/soberano-audiod-pw-$$` (nunca toca a sessão viva), cria um
`module-null-sink` estável como hardware de mentira e roda
`cargo test --test pipewire_integration -- --ignored --nocapture`. Os testes
criam um canal (portas, links de rota, volume/mute via `Props`, destroy) e um
mic virtual (portas `input_*`/`capture_*`, links de alimentação, captura real de
um tom 1 kHz via `pw-record`, mix de canal nos mesmos inputs, mute e destroy).

## Integração no stack

- `tools/build.sh`: crate em `ALL_CRATES`; checagem de `pkgconf`, `clang`
  (libclang) + `pkg-config --exists libpipewire-0.3` quando selecionado;
  symlinks `soberano-audiod`/`soberano-audio` em `link_crate_binaries`.
- `config/systemd/user/soberano-audiod.service`: sobe após
  `pipewire`/`pipewire-pulse`/`wireplumber`; `Restart=on-failure`.
- `install.sh`: symlinks em `~/.local/bin`, seed de config/cena, enable do
  serviço junto ao `soberano-soundd`.
- `scripts/soberano-update.sh`: binário em `LOCAL_BINARIES`, symlinks e
  restart/enable do serviço.
- `config/hypr/config/binds.lua`: `Super + Alt + O` abre a GUI. Os binds
  `XF86Audio*` continuam via `wpctl` (master do hardware; funcionam mesmo com o
  daemon parado).

Não altera: `soberano-soundd-rs`, `soberano-wallpaper-watcher-rs`,
`50-soberano-lowlatency.conf` nem o módulo de volume da Wayle. O `pavucontrol`
deixou de ser dependência do `install.sh`; o clique do módulo `tape` da Wayle e
o duplo clique do volume na cockpit bar abrem a GUI do `soberano-audio`.
