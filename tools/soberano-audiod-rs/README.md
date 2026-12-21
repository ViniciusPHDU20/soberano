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

## Estado (MVP — Fases 0–2)

- Daemon nativo PipeWire: registro, metadados `default`, `Props` (volume/mute),
  nós virtuais `adapter` + `support.null-audio-sink`, links nativos
  `link-factory`, reconciliação de canais/rotas/streams/defaults.
- Canais virtuais de saída (`soberano.channel.<id>`) roteados ao sink físico
  (`target = "auto"` segue o sink padrão; um `node.name` fixa o destino).
- Mixer por app: lista streams vivos, atribui a um canal, volume/mute por
  stream, regras persistentes na cena (binário/nome/glob), respeito a movimento
  manual feito fora do daemon (`wpctl` etc.; o daemon não briga com o usuário).
- Cenas TOML (`scene.list/load/save/delete/duplicate`), modo de sink padrão
  `hardware` (fail-safe) ou `channel` (opt-in por cena), estado atômico.
- IPC JSON-RPC 2.0 newline-delimited em `$XDG_RUNTIME_DIR/soberano-audiod.sock`
  (`0600`, checagem de `SO_PEERCRED`) com stream de eventos `state.changed`.
- CLI completa (humana e `--json`), `watch` de eventos.
- GUI GTK4 (`soberano-audio`): header com status/saída padrão/cena/salvar/
  iniciar daemon, aba Saída (canais + apps) e aba Cenas; tema ativo do Soberano.
- Backend `FakeBackend` em memória para testes do daemon sem PipeWire.
- Testes: unitários, integração do daemon via socket real + fake (11) e
  integração PipeWire real (`#[ignore]`, roda em PipeWire isolado).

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

Fora do MVP (Fase 3+): canais de entrada/microfone virtual, perfis automáticos
por dispositivo, EQ/medidores (módulos nativos do PipeWire), DSP próprio.

## Arquitetura

```
CLI / GUI GTK4 / watch
        │  JSON-RPC 2.0 (Unix socket, newline-delimited)
        ▼
┌───────────────────────────────────────────────────────────┐
│ soberano-audiod (tokio)                                   │
│  ipc.rs ──► Coordinator (único escritor)                  │
│              ├─ model.rs (Config, Scene, AppRule, canais) │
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
- **Fail-safe:** `object.linger=false` em nós e links; se o daemon cair, os
  canais somem e os apps voltam ao sink padrão do WirePlumber. Por default o
  sink padrão continua sendo o hardware (`default_sink_mode = "hardware"`).
- **Thread PipeWire:** o backend usa `pipewire` 0.10 (`MainLoopRc`, `CoreRc`,
  `RegistryRc`) e recebe comandos por um canal próprio; snapshots e eventos
  (`Changed`) vão para o tokio por canais `std`/`tokio`.
- **Reconciliação:** a cada comando/evento o coordenador reavalia canais
  faltantes, links, regras de app e default; há debounce de 50 ms e retry de
  250 ms para operações pendentes (TTL de 3 s).
- **Volume:** ratios 0–1.5; `SPA_PROP_channelVolumes` recebe `ratio³` em array
  Float `[v, v]`; mute em `SPA_PROP_mute`. Leitura por `subscribe_params` +
  `enum_params` + `PodDeserializer`.
- **Apps:** metadata `default`, chave `target.node` no subject do stream.
  Regras casam `match_binary`/`match_name` (glob suportado) e são aplicadas a
  streams novos; movimento manual é detectado e respeitado até um novo
  `app.assign`.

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
soberano-audio app assign firefox midia         # binário/nome/glob, ou --stream <id>
soberano-audio app unassign firefox
soberano-audio app set-volume <stream-id> 60
soberano-audio app set-mute <stream-id> on
soberano-audio default set-sink alsa_output.pci-0000_01_00.1.hdmi-stereo
soberano-audio default set-source alsa_input.usb-...
soberano-audio scene list
soberano-audio scene save jogos --name "Jogos"
soberano-audio scene load default
soberano-audio scene duplicate default backup
soberano-audio scene delete backup
soberano-audio watch                             # eventos state.changed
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
  `autosave_scene`, `default_sink_mode`, `sample_rate`, e `ui.window_width/height`.
- Cenas: `~/.config/soberano/audio/scenes/<id>.toml` (exemplo em
  `scenes/default.toml`); o nome do arquivo deve casar com `id`.
  `[[channels]]` define `id`, `name`, `target`, `volume`, `mute`;
  `[[apps]]` define `match_binary`/`match_name`/`channel`. Uma cena pode
  escolher `default_sink_mode = "channel"` e `default_channel = "<id>"`.
- Estado: `~/.local/state/soberano/audio/state.json` (escrita atômica
  tmp+fsync+rename): `active_scene`, `last_hardware_sink` e o último
  `volume`/`mute`/`target` por canal.
- O `install.sh` instala `config.toml` e `scenes/default.toml` se ausentes
  (nunca sobrescreve).

## IPC (JSON-RPC 2.0)

Socket Unix em `$XDG_RUNTIME_DIR/soberano-audiod.sock`, uma mensagem JSON por
linha. Requisição: `{"jsonrpc":"2.0","id":1,"method":"...","params":{...}}`.
Resposta: `{"jsonrpc":"2.0","id":1,"result":...}` ou
`{"jsonrpc":"2.0","id":1,"error":{"code":...,"message":...}}`.

Métodos: `status.get`, `devices.list`, `streams.list`, `snapshot.get` (status +
devices + streams + scenes numa chamada), `channel.{list,create,update,remove,
set_volume,set_mute,set_target}`, `app.{assign,unassign,set_volume,set_mute}`,
`default.set`, `scene.{list,load,save,delete,duplicate}`, `events.subscribe`
(stream de notificações `state.changed` com `revision` e `active_scene`).

## GUI GTK4

`soberano-audio` (ou `soberano-audio gui`) abre a janela `org.soberano.audiod`
(980×640 por default, configurável). Usa `soberano-theme-style` para o CSS
Matugen ativo. O header mostra status do daemon, seletor de saída padrão,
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
cargo test --lib                    # 14 unitários (modelo, store, volume, glob, guarda do fader, assinatura de devices)
cargo test --test daemon_fake       # 11 integrações: Coordinator + IPC + FakeBackend (inclui snapshot.get)
cargo clippy --all-targets          # limpo
./scripts/pw-isolated-test.sh       # teste #[ignore] em PipeWire/WirePlumber isolado
```

`scripts/pw-isolated-test.sh` sobe um PipeWire + WirePlumber + pipewire-pulse
próprios em `/tmp/soberano-audiod-pw-$$` (nunca toca a sessão viva), cria um
`module-null-sink` estável como hardware de mentira e roda
`cargo test --test pipewire_integration -- --ignored --nocapture`. O teste cria
um canal, confere portas, cria os links de rota, ajusta volume/mute via `Props`
e destrói o canal conferindo que nó e links sumiram.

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
