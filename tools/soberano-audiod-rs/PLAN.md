# Plano — `soberano-audiod` (gestor de áudio nativo do Soberano)

**Status:** Fases 0–2 implementadas em 2026-12-20 (spike documentado em `docs/spike-notes.md`, daemon + CLI + IPC + GUI GTK4 + integração no stack; ver `README.md`). Em 2026-12-21: daemon headless separado (`soberano-audiod`, sem GTK), tokio `current_thread`, `snapshot.get`, GUI com worker RPC persistente e pump sem polling (`async-channel`), guarda do fader por janela de quietude de 350 ms — PSS do daemon 33,9 → ~4,0 MB e 34 → 2–3 threads. Fases 3–4 seguem como roadmap.
**Crate alvo:** `tools/soberano-audiod-rs/` — binário `scripts/soberano-audiod-rs` com symlinks `soberano-audiod` e `soberano-audio`.
**Licença:** MIT (mesma do Soberano; sem código GPL/AGPL).
**Escopo:** daemon de controle + CLI + UI GTK4 sobre PipeWire/WirePlumber, com canais virtuais, mixer por app, roteamento, cenas e EQ opcional. **Não** é um servidor de áudio novo: o plano de dados continua 100% no PipeWire.

---

## 1. Decisão em uma frase

Construir um **control plane** próprio em Rust (`soberano-audiod`) que manda no PipeWire (nós virtuais, links, metadados, volumes/mutes, cenas), mantendo o **data plane** no PipeWire e a política de dispositivos no WirePlumber — em vez de reescrever engine RT, mixer ou servidor de áudio como fizeram `orion`, `cross` e `pipeweaver`.

O que isso significa na prática:

- **PipeWire** continua sendo o grafo, o relógio, o mixer RT e o dono dos dispositivos físicos.
- **WirePlumber** continua sendo a política de sessão (defaults, hotplug, Bluetooth/USB, perfis de dispositivo).
- **`soberano-audiod`** é a camada de experiência do Soberano: canais virtuais, mixer por aplicativo, roteamento persistente, cenas, integração com temas e atalhos, CLI e UI GTK4.
- Se o daemon cair, o áudio do sistema **não** para: os nós virtuais somem (fail-safe) e os apps voltam ao sink padrão do WirePlumber.

---

## 2. Estudo dos três projetos

Metadados via API do GitHub e leitura direta de README, `Cargo.toml`, árvore de arquivos e fontes-chave em 2026-12-20.

### 2.1 `pipeweaver/pipeweaver`

| Item | Valor |
| :--- | :--- |
| Licença | MIT (Copyright 2025 Craig McLure) |
| Maturidade | 278 stars; criado 2025-02-08; último push 2026-12-02; versão `0.1.9`; README diz "heavy development" (pode resetar configs) |
| Stack | Workspace Rust edition 2024: `daemon`, `client`, `ipc`, `pipewire`, `profile`, `shared`, `app` (Qt WebEngine), `web` (Vue/Vite) |
| UI | Página web em `http://localhost:14565` + wrapper Qt WebEngine opcional + cliente CLI |
| IPC | Unix socket via `interprocess` + servidor HTTP/WebSocket `actix-web` (CORS localhost) + sincronização por `json-patch` |
| Persistência | Perfil JSON (`pipeweaver-profile`) + settings JSON; mapeamento de apps por tipo de dispositivo |
| PipeWire | Fork `FrostyCoolSlug/pipewire-rs` (feature `v0_3_45`); thread dedicada com `MainLoopRc`/`CoreRc`/`RegistryRc`; store de nós gerenciados e não gerenciados; `oneshot` para respostas síncronas |

**Como funciona por dentro:**

- Canais virtuais são nós `adapter` criados com `core.create_object::<Node>("adapter", props)` usando `factory.name=support.null-audio-sink`, `media.class=Audio/Sink | Audio/Source/Virtual | Audio/Duplex`, `node.virtual=true`, `node.always-process=true`, `node.driver=false`, `node.group=pipeweaver-nodes`, `node.force-rate`, `audio.channels=2`, `audio.position=FL,FR`, `monitor.channel-volumes`, `object.linger`.
- Faz mixagem matricial (buses A/B), mute por alvo, filtros in-process (volume, meter, bridge, pass-through) e LV2 via `lilv-sys` (feature default `lv2`), com nós de filtro ligados por portas aos canais; também usa builtins RNNoise/bleep/gain.
- Roteamento por aplicativo: mantém `application_mapping` por tipo de dispositivo (processo → app → canal), lê o alvo do stream via metadados do PipeWire (`target.node`/serial), move streams vivos, e tem lógica de `application_target_ignore` para não brigar com o usuário quando ele move um stream manualmente.
- Volume/mute de apps e dispositivos via propriedades SPA (`SPA_PROP_channelVolumes`, `SPA_PROP_mute`) no nó; dispositivos físicos têm port maps e sync opcional.
- Foco declarado: streaming/broadcasting (canais virtuais, múltiplos mixes, filtros de microfone).

**O que aproveitar (conceito, não o stack):**

- Abstração de canal virtual + mapa persistente de aplicativos (regras por binário/nome).
- Reconciliação explícita de links/portas com o registro do PipeWire e tratamento de override manual do usuário.
- Persistência de cena/perfil e restauração no start.
- Propriedades exatas do nó `support.null-audio-sink` que já funcionam em PipeWire moderno (ótimo ponto de partida para o spike).
- Código é MIT e poderia ser reutilizado com atribuição — mas a arquitetura é fortemente acoplada a web/actix/LV2/fork do `pipewire-rs`; para o Soberano é mais limpo reimplementar o pouco que precisamos (o plano recomenda reescrita limpa, creditando as ideias).

**O que não usar:**

- UI web/Vue + Qt WebEngine (viola a regra 0 Electron/WebEngine do Soberano), servidor HTTP/WS exposto em porta local.
- `actix-web`, `interprocess`, `json-patch`, `ulid`, `enum-map`, `ashpd` (portal/autostart), `lilv-sys`/LV2.
- Fork do `pipewire-rs` — upstream `pipewire` 0.10 já cobre o que o MVP precisa.
- Grafo de filtros in-process para volume/mute: o próprio PipeWire já faz mixagem e volume; só faria sentido para DSP avançado (EQ/medição), e mesmo assim há módulos nativos no PipeWire 1.6.12.

### 2.2 `cross-audio/cross`

| Item | Valor |
| :--- | :--- |
| Licença | **AGPL-3.0-only** (edição comunitária) + licença comercial separada (`COMMERCIAL-LICENSE.md`, `CLA.md`) — **incompatível com MIT** |
| Maturidade | 0 stars; criado e último push em 2026-05-14 (projeto parado/jovem, ~203 KB) |
| Stack | Workspace Rust: `crossd`, `crossctl`, `cross-ui` (raylib), `cross-ui-kit`, `cross-graph`, `cross-engine`, `cross-dsp`, `cross-metering`, `cross-config`, `cross-protocol`, `cross-backend-api`, `cross-backend-pipewire` (compat + feature `native`), backends fake/CoreAudio/WASAPI, `cross-audio-io`, SDK |
| UI | Raylib (controle imediato, não GTK) |
| IPC | JSON-RPC local sobre Unix domain socket (Linux/macOS) / named pipes (Windows) |
| Persistência | Cenas TOML + estado em SQLite (com migrações e cenas recentes) |

**Como funciona por dentro:**

- `crossd` é o dono do grafo lógico, da persistência e do runtime; `crossctl` e a UI falam com ele pelo mesmo protocolo; a UI nunca toca no caminho RT.
- Backend PipeWire em duas rotas:
  - **Compat (default):** `pactl -f json` para sinks/sources e sink-inputs/source-outputs, `pactl subscribe` para mudanças, `pactl move-sink-input`/`move-source-output` para mover apps, `pactl load-module module-null-sink` (e `module-remap-source` para fonte virtual com sink de apoio), `pw-dump`/`pw-link` para grafo e links.
  - **`native` (feature):** crate `pipewire` 0.9.2 (`v0_3_44`); dispositivos virtuais como nós `adapter` com `factory.name=support.null-audio-sink`, `media.class=Audio/Sink` ou `Audio/Source/Virtual` + `monitor.passthrough=true`, removidos via registro; links via `link-factory`; streams de callback nativos; monitores de dispositivo/app via registry listeners.
- Engine RT próprio (captura/playback em callback, snapshots imutáveis do grafo, render offline determinístico, DSP, metering) — só ativo com a feature `native` e argumentos específicos.
- Backends CoreAudio/WASAPI são scaffolds que retornam "unavailable"; foco real é Linux.

**O que aproveitar (conceito):**

- Separação `AudioBackend` trait + `FakeBackend` (testes sem PipeWire) — excelente para testar o daemon headless.
- Daemon como único dono do estado, CLI primeira classe, JSON-RPC local.
- Cenas TOML + estado separado; render offline/determinístico é ótimo para testes de DSP no futuro.
- Caminho de compatibilidade via `pactl` como **fallback** documentado, não como base principal.
- Propriedades de nó para fonte virtual (`Audio/Source/Virtual` + `monitor.passthrough=true`) — referência para a Fase 3.

**O que não usar:**

- **Nada de código** (AGPL-3.0 contamina o MIT; a licença dupla não muda isso sem contrato comercial).
- UI raylib, SQLite, engine RT/offline, scaffolds Windows/macOS, complexidade de workspace com 20 crates.

### 2.3 `gardun0/orion`

| Item | Valor |
| :--- | :--- |
| Licença | **GPL-3.0** — **incompatível com MIT** |
| Maturidade | 3 stars; criado 2026-08-10, último push 2026-08-13; versão `0.1.4`; pré-release 0.x |
| Stack | Binário `orion` (GPUI do Zed, via git) + crate `crates/orion-dsp`; Linux com crate `pipewire` 0.10 (`v0_3_41`) upstream; Windows/macOS via `cpal` 0.18 (+ WASAPI loopback / CoreAudio taps) |
| UI | GPUI nativo (Wayland/X11/Windows/macOS), console de mixagem com strips, matriz de rotas, cenas, settings |
| Persistência | `settings.json` schema v2 + JSON Schema publicado, escrita atômica com backup, autosave e live reload; cenas que acompanham o mixer |

**Como funciona por dentro:**

- Arquitetura em camadas: UI GPUI → thread coordenadora `app_engine` (única escritora do `AudioGraph` de domínio) → backend (`AudioBackend` trait; `PipeWireBackend` no Linux, `CpalBackend`, `FakeBackend`) / persistência; thread do backend é dona do main loop e do ciclo de vida dos streams.
- **Engine RT in-process:** um capture engine por fonte e um mix bus por destino, `pw::stream::StreamBox` com `AUTOCONNECT | MAP_BUFFERS | RT_PROCESS`, rings pré-alocados com correção de drift entre relógios, planos imutáveis trocados atomicamente, teste com counting allocator garantindo zero alloc/lock/log/syscall no caminho de áudio.
- `orion-dsp`: EQ 3 bandas (low shelf / mid bell / high shelf), delay de sincronia 0–500 ms, saturator sempre ligado, balance, drift, medidores peak/RMS, modos de canal (stereo/mono/L/R/swap) com crossfade click-free.
- Dispositivos virtuais: nós nativos criados via `pw_context_load_module`/`pw_impl_module_destroy` (FFI `#[link(name = "pipewire-0.3")]`), com metadados `orion.virtual-device-id`/`orion.virtual-device-role`; defaults lidos/escritos no metadata `default`; relógio do grafo lido do metadata `settings`.
- Hot-plug, sleep/wake, rebinding e self-heal de rotas; medidores no rodapé; CPU do processo.

**O que aproveitar (conceito):**

- Separação domínio (grafo tipado/invariantes) × coordenador (único escritor) × backend × persistência — ótima referência para o modelo de estado do `soberano-audiod`.
- `AudioBackend` trait com `FakeBackend` e `PipeWireBackend`.
- Persistência atômica (tmp + fsync + rename) e cenas.
- Padrões de recuperação: hotplug, dispositivo que dorme, rota que cai e volta.
- Metadados para marcar nós virtuais próprios e ler defaults/relógio do PipeWire.
- Teste de contrato RT (sem alloc/lock/syscall) — referência caso exista um `soberano-dsp` no futuro.

**O que não usar:**

- **Nada de código** (GPL-3.0).
- GPUI (dependência git do Zed; o stack do Soberano é GTK4 + `soberano-theme-style`).
- Engine RT in-process no MVP: duplica o que o PipeWire já faz e traz clocking, drift, xrun, suspend/resume e hotplug para o nosso colo.
- `cpal`, backends Windows/macOS, fontes/ícones empacotados, DSP próprio para EQ simples (PipeWire 1.6.12 já tem `module-filter-chain` e `module-parametric-equalizer`).

### 2.4 Quadro comparativo

| Critério | pipeweaver | cross | orion |
| :--- | :--- | :--- | :--- |
| Licença | MIT (reutilizável com atribuição) | AGPL-3.0-only (+ comercial) | GPL-3.0 |
| Maturidade | Alta atividade, 278★, 0.1.9, "heavy development" | Parado, 0★, 0.1.0 | Jovem, 3★, 0.1.4 |
| UI | Web Vue + Qt WebEngine + CLI | Raylib + CLI | GPUI |
| Dados de áudio | Filtros in-process + grafo PipeWire | Engine RT/offline + grafo PipeWire | Engine RT in-process + streams PipeWire |
| PipeWire | Fork `pipewire-rs`, adapter/null-audio-sink, links explícitos | `pipewire` 0.9.2 nativo (feature) ou `pactl`/`pw-*` (compat) | `pipewire` 0.10 upstream, `pw_context_load_module`, metadata |
| Persistência | JSON (perfil + settings) | TOML cenas + SQLite | JSON schema v2 atômico |
| IPC | Unix socket + HTTP/WS + JSON-patch | JSON-RPC Unix socket | Interno (sem IPC externo) |
| Aproveitável no Soberano | Ideias + pequenos trechos MIT (com atribuição) | Só ideias | Só ideias |

### 2.5 Conclusão do estudo

Nenhum dos três serve como base direta:

- `pipeweaver` é o mais maduro e o único com licença compatível, mas resolve um problema diferente (streaming, mixes A/B, filtros LV2) com um stack que o Soberano rejeita (web/Qt WebEngine, actix, fork do `pipewire-rs`) e com forte risco de reescrita.
- `cross` e `orion` são **GPL/AGPL**: zero código pode entrar no Soberano MIT.
- `orion` é a melhor referência de arquitetura de estado/backend e de operação nativa do PipeWire; `cross` é a melhor referência de CLI/protocolo/testes com backend fake; `pipeweaver` é a melhor referência de canais virtuais e mapeamento de apps.

**Portanto:** crate novo, MIT, escrito do zero, com arquitetura enxuta de control plane sobre PipeWire. O valor do `soberano-audiod` não é tocar samples — é orquestrar o PipeWire com a UX, os temas e os fluxos do Soberano.

---

## 3. Arquitetura proposta

### 3.1 Princípios

1. **Control plane, não data plane.** O daemon cria/remove nós virtuais, ajusta propriedades e metadados, e liga/desliga rotas. Samples continuam passando pelo PipeWire.
2. **Fail-safe por padrão.** Se o daemon morrer, os nós virtuais criados por ele desaparecem (`object.linger=false`) e o áudio dos apps volta ao sink padrão do WirePlumber. Nada de sink "fantasma" mudo.
3. **Uma única fonte de verdade.** Um coordenador no daemon é o único escritor do estado lógico; o resto (IPC, UI, CLI, thread PipeWire) envia comandos e lê snapshots/eventos.
4. **Nativo primeiro, compat como fallback.** Tudo que der para fazer via PipeWire nativo (`pipewire` 0.10, metadata `default`, Props SPA, `link-factory`, `adapter`) é feito nativo; `pactl`/`wpctl` só como fallback documentado e testável.
5. **Sem stack proibido.** Sem Electron/Qt WebEngine/actix/HTTP/WebSocket; sem Python; sem SQLite; UI em GTK4 + `soberano-theme-style`.
6. **Licença limpa.** MIT; nada de `orion`/`cross`; ideias do `pipeweaver` podem ser creditadas no README/NOTICE, mas o código é reescrito.

### 3.2 Topologia no PipeWire

Fatos verificados nesta máquina (2026-12-20):

- PipeWire 1.6.12, WirePlumber 0.5.21, `pipewire-pulse` ativo, `pactl` 15.0.0 (compat), `pw-cli`, `pw-link`, `pw-dump`, `wpctl` presentes.
- `config/pipewire/pipewire.conf.d/50-soberano-lowlatency.conf`: 48 kHz, `allowed-rates [48000 96000]`, quantum 512, min 64, max 2048.
- `pw-metadata -n default` mostra `default.configured.audio.sink`, `default.configured.audio.source`, `default.audio.sink`, `default.audio.source` (JSON `{"name":"..."}`) e entradas por nó `id:<node> key:'target.node' value:'-1'` (ids 88, 106, 120, 75 no momento da leitura) — ou seja, o alvo por stream é metadado `target.node` indexado pelo id do nó do stream.
- Módulos PipeWire disponíveis: `libpipewire-module-adapter.so`, `libpipewire-module-loopback.so`, `libpipewire-module-filter-chain.so`, `libpipewire-module-parametric-equalizer.so` (usa `module-filter-chain` com `builtin name=eq label=param_eq` e `equalizer.filepath`), `libpipewire-module-combine-stream.so`.
- `soberano-soundd-rs` cuida de **sons de UI** (eventos do tema), não de mixagem — não será tocado.
- `pavucontrol` está instalado nesta máquina, mas não é mais o left-click do módulo custom `tape` na Wayle (agora `soberano-audio`); os binds de volume usam `wpctl`.

#### Canal de saída (virtual sink)

Cada canal de saída do Soberano é um nó virtual:

```text
factory.name              = support.null-audio-sink
media.class               = Audio/Sink
node.name                 = soberano.channel.<id>
node.description          = Soberano — <Nome>
node.virtual              = true
node.always-process       = true
node.driver               = false
node.group                = soberano-audiod
node.force-rate           = <taxa do sistema, ex. 48000>
audio.channels            = 2
audio.position            = FL,FR
monitor.channel-volumes   = true
object.linger             = false
```

- `monitor.channel-volumes=true` faz o monitor do sink seguir o volume do canal — o fader do canal controla o que sai para o hardware.
- `node.driver=false` evita que cada canal vire driver e dispute o relógio; o hardware (ou o dummy) dirige o grafo.
- `object.linger=false` + criação via cliente PipeWire do daemon: em crash/SIGKILL os nós somem junto com o cliente. O estado é recriado no próximo start.
- `node.group=soberano-audiod` agrupa os nós para depuração e reconciliação.

#### Rota canal → saída física

Duas opções, decididas por medição no spike da Fase 0:

- **A — Links nativos via `link-factory` (recomendado):** ligar as portas de saída/monitor do canal às portas de entrada do sink físico alvo. Menor latência, zero buffer extra, fácil de auditar em `pw-dump`; exige reconciliação quando o dispositivo alvo some/volta ou troca de perfil (a mesma disciplina que o `pipeweaver` já usa com sucesso).
- **B — `libpipewire-module-loopback`:** um loopback por rota, com `capture.props` apontando para o canal e `playback.props` para o hardware. Mais tolerante a conversão de formato/taxa e troca de alvo, porém adiciona nó e latência; também precisa de reconciliação se o alvo sumir (para não cair no sink padrão errado).

Critério de escolha no spike: latência medida, robustez em hotplug e comportamento com hardware suspenso. Se A passar, A é o caminho principal; B fica como fallback para dispositivos com formato exótico.

#### Roteamento de aplicativos

- Enumerar do registro PipeWire os nós `Stream/Output/Audio` (apps tocando) e `Stream/Input/Audio` (apps gravando), com `application.name`, `application.process.binary`, `media.name`, `client.id` e `node.id`.
- Regra persistente casa por binário/nome (ex.: `firefox` → canal `midia`). Ao aparecer um stream que casa, o daemon grava o metadado `default`/`target.node` com id = nó do stream e valor = id do sink do canal; o WirePlumber então liga o stream ao canal.
- Se o metadado não surtir efeito na versão instalada, fallback imediato via `pactl move-sink-input <index> <sink>` (índice compatível com o node id no `pipewire-pulse`; validar no spike).
- Movimento manual do usuário (ex.: `pavucontrol`/`wpctl`) vira override temporário, como no `pipeweaver`: a regra não re-empurra o stream até ele ser recriado ou o usuário reatribuir.
- Volume/mute por app: `Props` SPA no nó do stream (`SPA_PROP_channelVolumes`, `SPA_PROP_mute`), com curva cúbica compatível com `wpctl` (0–150%).
- Volume/mute do canal: `Props` SPA no sink virtual.
- Volume do hardware: `Props` SPA no sink físico (continua sendo o "master" que os binds `wpctl` controlam).
- Defaults: metadados `default.configured.audio.sink`/`source` (ou `wpctl set-default` como fallback).

#### Modo "tudo pelo canal" (opcional por cena)

Por padrão o sink padrão continua sendo o hardware (fail-safe + binds `wpctl` intactos). Uma cena pode declarar `default_sink_mode = "channel"` e `default_channel = "mix"`; nesse caso o daemon define o canal como sink padrão (metadado `default.configured.audio.sink`) e o devolve ao hardware ao sair da cena ou em shutdown limpo. No crash, como o sink virtual some, o WirePlumber re-promove o hardware.

#### Fonte virtual / microfone (Fase 3)

Referência: `Audio/Source/Virtual` com `factory.name=support.null-audio-sink` e `monitor.passthrough=true` (como o `cross` nativo), alimentada por loopback/link a partir de uma fonte física ou de outro canal. Usada para "microfone do Soberano" (ex.: mix de mic + áudio do sistema para chamadas). Fica fora do MVP.

### 3.3 Componentes internos e threads

```text
+--------------------------- soberano-audiod-rs ---------------------------+
| main.rs (clap): daemon | ctl ... | gui                                   |
|                                                                          |
|  [Thread PipeWire]             [Coordenador / tokio runtime]             |
|  MainLoopRc + CoreRc           estado lógico (único escritor)            |
|  Registry listener             IPC server Unix socket (JSON-RPC 2.0)     |
|  Metadata proxy (default)      broadcast de eventos/snapshots            |
|  Node Props (volume/mute)      persistência atômica (TOML/JSON)          |
|  adapter / link-factory        reconciliação de canais/rotas             |
|  canais virtuais próprios                                                |
|                                                                          |
|  [Backend trait]  PipeWireBackend  |  FakeBackend (testes headless)      |
|  [Modelo]         Channel, AppRule, Scene, Device, Stream, Route         |
|  [UI GTK4]        gui/ (opcional na mesma binário; feature default)      |
+--------------------------------------------------------------------------+
```

- **Thread PipeWire:** dona do `MainLoopRc`/`ContextRc`/`CoreRc` e do registro; recebe comandos por canal (ex.: `std::sync::mpsc`/`pipewire::channel`) e devolve resultados/eventos. Nenhum lock do coordenador é mantido dentro de callbacks do PipeWire.
- **Coordenador (tokio):** valida comandos, aplica no modelo, chama o backend, persiste quando necessário e publica eventos para assinantes IPC/UI.
- **Sem polling:** tudo é orientado a eventos do registro/metadados; meta de daemon ocioso com 0 wakeups e RSS < 15 MB.
- **Backend trait:** permite testar regras, cenas e protocolo sem PipeWire (`FakeBackend`), e testes de integração reais marcados como `#[ignore]` (como o `orion` faz).

### 3.4 Modelo de dados e configuração

Diretórios (XDG, seguindo o padrão do Soberano):

- Config: `~/.config/soberano/audio/config.toml`
- Cenas: `~/.config/soberano/audio/scenes/<id>.toml` (ex.: `default.toml`, `jogos.toml`, `stream.toml`)
- Estado: `~/.local/state/soberano/audio/state.json` (cena ativa, último snapshot)
- Socket: `$XDG_RUNTIME_DIR/soberano-audiod.sock`
- Logs: journald via systemd user unit (sem arquivo rotativo próprio)

`config.toml` (exemplo):

```toml
[general]
default_scene = "default"
restore_last_scene = true
autosave_scene = false
default_sink_mode = "hardware"   # "hardware" (fail-safe) | "channel"

[ui]
window_width = 980
window_height = 640
```

`scenes/default.toml` (exemplo):

```toml
id = "default"
name = "Padrão"
default_sink_mode = "hardware"
default_channel = "mix"

[[channels]]
id = "midia"
name = "Mídia"
target = "auto"          # "auto" = sink padrão atual; ou node.name do sink físico
volume = 0.85
mute = false

[[channels]]
id = "jogos"
name = "Jogos"
target = "alsa_output.usb-0c76_USB_PnP_Audio_Device-00.analog-stereo"
volume = 0.90
mute = false

[[apps]]
match_binary = "firefox"
match_name = "Firefox"
channel = "midia"

[[apps]]
match_binary = "steam"
channel = "jogos"
```

- `match_binary` e `match_name` são opcionais e combináveis (E lógico quando ambos presentes); comparação exata primeiro, depois glob simples (`*`) se necessário.
- IDs de canal são slugs estáveis (`[a-z0-9_-]+`) usados no `node.name` (`soberano.channel.<id>`), não em ULIDs.
- Escrita atômica: arquivo temporário no mesmo diretório + `fsync` + `rename`.
- Estado de runtime (volume atual, mute, cena ativa) persiste em `state.json`; cenas só são sobrescritas por `scene save` ou com `autosave_scene = true`.

### 3.5 IPC e CLI

- Socket Unix em `$XDG_RUNTIME_DIR/soberano-audiod.sock`, permissão `0600`, verificação de `SO_PEERCRED` (mesmo UID do daemon) via `tokio::net::UnixStream::peer_cred()`.
- Protocolo **JSON-RPC 2.0** com framing newline-delimited JSON (uma mensagem por linha). Sem HTTP, sem WebSocket, sem porta TCP.
- Métodos iniciais:

| Método | Efeito |
| :--- | :--- |
| `status.get` | versão, PipeWire, cena ativa, sink/source padrão, resumo de canais/apps |
| `devices.list` | sinks e sources físicos + canais virtuais (id, node.name, descrição, volume, mute, default) |
| `streams.list` | apps tocando/gravando (node id, app name, binário, canal atual, volume, mute) |
| `channel.create` / `channel.update` / `channel.remove` | CRUD de canal na cena ativa (persistência explícita depois) |
| `channel.set_volume` / `channel.set_mute` / `channel.set_target` | controle ao vivo |
| `app.assign` / `app.unassign` | move stream vivo + cria/remove regra na cena |
| `app.set_volume` / `app.set_mute` | volume/mute do stream |
| `default.set` | define sink/source padrão (hardware ou canal, conforme modo) |
| `scene.list` / `scene.load` / `scene.save` / `scene.delete` | gestão de cenas |
| `events.subscribe` | notificações `state.changed` / `streams.changed` / `devices.changed` (medidores na Fase 4) |

- CLI no mesmo binário (`soberano-audiod-rs ctl ...`, symlink `soberano-audio`):

```bash
soberano-audio                                  # abre a GUI
soberano-audio status
soberano-audio devices
soberano-audio apps
soberano-audio channel list
soberano-audio channel set-volume jogos 80
soberano-audio channel set-target jogos "alsa_output..."
soberano-audio app assign firefox midia
soberano-audio scene load jogos
soberano-audio scene save
soberano-audiod-rs daemon                       # usado pelo systemd
```

- Saída `--json` em todos os comandos de leitura para scripts/Wayle.

### 3.6 UI GTK4 + tema Soberano

- Mesmo stack dos outros crates GTK4 do repo: `gtk4 = "0.11"` (feature `v4_12`), `glib = "0.22"`, `soberano-theme-style` (path).
- Janela única (~980×640), tema Matugen/Soberano via `soberano-theme-style` (mesmos caches `~/.cache/soberano_active_theme.txt`, `soberano_active_font.txt`, `wayle/matugen-colors.json` usados pelo lock e pelos outros apps).
- Layout:
  - **Header:** seletor de saída padrão (sink físico), seletor de cena ativa, botão salvar cena, indicador de status do daemon.
  - **Aba Saída:** strips dos canais (nome, fader 0–150%, mute, seletor de dispositivo alvo) + lista de aplicativos tocando (ícone, nome, volume, mute, dropdown "Canal" com "Padrão" + canais).
  - **Aba Microfone (Fase 4):** fonte padrão, canais de entrada virtuais, apps gravando.
  - **Aba Cenas:** lista de cenas, carregar/salvar/duplicar/remover, opção "usar canal como saída padrão".
- Atualização por eventos IPC (sem polling); se o daemon estiver offline, mostra estado "daemon offline" e botão para iniciar.
- Single binary: `soberano-audiod-rs gui`; o symlink `soberano-audio` sem argumentos abre a GUI. Se o custo de linkar GTK4 no daemon incomodar, separar `soberano-audio-gui` num segundo binário fica como ajuste trivial (mesmo crate/workspace).

### 3.7 Ciclo de vida e systemd

`config/systemd/user/soberano-audiod.service` (novo, instalado pelo `install.sh` como os demais units):

```ini
[Unit]
Description=Soberano Native Audio Manager Daemon
PartOf=graphical-session.target
After=graphical-session.target pipewire.service pipewire-pulse.service wireplumber.service

[Service]
Type=simple
ExecStart=%h/dotfiles/scripts/soberano-audiod-rs daemon
Restart=on-failure
RestartSec=1
StartLimitIntervalSec=0

[Install]
WantedBy=graphical-session.target
```

- `%h/dotfiles` é substituído pelo `install.sh` (mesma lógica dos units existentes).
- `Restart=on-failure` + estado persistido = recuperação automática; `object.linger=false` garante que um crash não deixa áudio mudo.
- `SIGTERM`: remove canais/rotas criados, restaura sink padrão se estava em modo canal, salva estado atômico, fecha socket.

---

## 4. Escopo

### MVP (Fases 0–2)

- Daemon PipeWire nativo (registro, metadados, Props, nós virtuais, links).
- Canais virtuais de saída + roteamento para hardware com reconciliação de hotplug.
- Mixer por aplicativo: listar streams, atribuir a canal, volume, mute, regras persistentes.
- Controle de dispositivos: listar sinks/sources, definir padrão, volume/mute do hardware e dos canais.
- Cenas TOML (listar, carregar, salvar, restaurar última) + config TOML.
- IPC JSON-RPC em Unix socket + CLI completa + eventos.
- GUI GTK4 integrada ao tema.
- Build/install/systemd/bind/wayle/update/README integrados ao stack Soberano.

### Fora do MVP (Fase 4)

- Regras por workspace/janela (além de binário/nome/glob da Fase 3).
- Aba Microfone/Perfis na GUI (CLI/IPC já cobrem a Fase 3).
- EQ 3 bandas por canal via PipeWire (`module-filter-chain`/`module-parametric-equalizer`) e medidores peak/RMS.
- Delay/sync por canal, mute groups, crossfade de modo de canal.
- Módulo custom na Wayle para status/volume do mixer; left-click do `tape` aponta para `soberano-audio` (feito).
- DSP próprio (`soberano-dsp`) só se os módulos nativos do PipeWire não atenderem.

### Fora de escopo permanente

- Servidor de áudio próprio / engine RT in-process / substituir PipeWire ou WirePlumber.
- Streaming em rede, DAW/patchbay completo, host de plugins LV2.
- UI web/Electron/Qt WebEngine, Windows/macOS.
- SQLite (TOML/JSON bastam), ULID, `json-patch`.

---

## 5. Fases de implementação

### Fase 0 — Spike de topologia (0,5–1 dia)

Objetivo: provar no PipeWire 1.6.12 + WirePlumber 0.5.21 qual topologia funciona antes de escrever o daemon.

Tarefas:

1. Subir um PipeWire isolado de teste (runtime dir próprio em `/tmp/opencode/pw-spike`, ou sessão viva apenas com nós `soberano-test-*` e limpeza garantida) com `pipewire` + `wireplumber` + `pipewire-pulse`.
2. Criar via `pw-cli`/probe Rust um sink virtual `adapter` + `support.null-audio-sink` com as propriedades da seção 3.2; confirmar em `pw-dump`/`wpctl status`.
3. Testar rota canal → hardware por **A** (links `link-factory` nas portas monitor → sink físico) e **B** (`module-loopback`); reproduzir tom senoidal (`pw-cat`/`ffmpeg`) e capturar para medir latência e confirmar áudio não silencioso; confirmar que `monitor.channel-volumes=true` faz o volume do sink afetar a saída.
4. Testar movimento de app por metadado `default`/`target.node` (id do nó do stream → id do sink virtual) e comparar com `pactl move-sink-input`.
5. Testar volume/mute via `Props` SPA no stream, no canal e no hardware.
6. Matar o cliente que criou o nó (`SIGKILL`) e confirmar que o sink virtual some e o stream volta ao sink padrão; testar também troca/remoção do sink físico alvo (reconciliação).
7. Testar `module-filter-chain`/`module-parametric-equalizer` num canal (só reconhecimento para a Fase 4; não bloqueia o MVP).

Entregável: `docs/spike-notes.md` com comandos, saídas de `pw-dump`/`wp-metadata`, latências medidas e a decisão A vs B.

Critério de aceite: tom audível roteado por canal virtual com volume/mute funcionando, app movido nativamente, limpeza automática em crash confirmada.

### Fase 1 — Daemon + CLI (MVP sem GUI) (4–6 dias)

- Criar `tools/soberano-audiod-rs/` com `Cargo.toml`, `Cargo.lock`, `config.example.toml`, `scenes/default.toml`, `README.md`.
- Dependências: `pipewire` 0.10 (feature `v0_3_41`; validar se `v0_3_44`/`v0_3_57` é necessário), `tokio` (`rt-multi-thread`, `net`, `io-util`, `sync`, `macros`, `time`, `signal`), `serde`/`serde_json`/`toml`, `clap` (derive), `anyhow`/`thiserror`, `log`/`env_logger`, `libc` (peercred se necessário), `gtk4`/`glib`/`soberano-theme-style` (feature `gui`, default).
- Implementar: thread PipeWire + registro/metadados/Props/nós/links, modelo, coordenador, backend trait + `PipeWireBackend` + `FakeBackend`, config/cenas/estado atômico, IPC JSON-RPC, CLI completa, service systemd.
- Testes unitários (regras de app, merge de cenas, validação de config, protocolo com FakeBackend) + testes de integração PipeWire `#[ignore]`.

Critério de aceite: com o daemon rodando, criar canal via CLI, mover um app real para o canal, ouvir o áudio no hardware alvo, ajustar volumes/mutes de app/canal/hardware, salvar e recarregar cena; matar o daemon e ver o áudio voltar ao normal.

### Fase 2 — GUI GTK4 + integração no stack (3–4 dias)

- Implementar `gui/` (janela, strips, lista de apps, seletor de cenas, tema Soberano).
- `tools/build.sh`: adicionar crate em `ALL_CRATES`; checagem de `pkgconf` + `libpipewire-0.3` (pkg-config) quando selecionado; symlinks `soberano-audio`/`soberano-audiod` em `link_crate_binaries`.
- `config/systemd/user/soberano-audiod.service` (novo) + enable no `install.sh` (junto ao bloco do `soberano-soundd`, linhas ~1439/1445) e no `scripts/soberano-update.sh` (bloco ~881).
- `install.sh`: symlinks, seed de `~/.config/soberano/audio/config.toml` + `scenes/default.toml` se ausentes.
- `scripts/soberano-update.sh`: `LOCAL_BINARIES` + symlinks (~linha 404).
- `config/hypr/config/binds.lua`: bind novo `Super + Alt + O` → `$HOME/dotfiles/scripts/soberano-audiod-rs gui` (tecla livre na lista atual; `Super+Alt+M` já é o menu de sons, `Super+Alt+A` é animações). Binds `XF86Audio*` continuam com `wpctl` (master do hardware, funciona mesmo com o daemon parado).
- `tools/README.md` (nova linha na tabela) e `opencode_changes.md`.
- Feito: left-click do módulo custom `tape` da Wayle trocado de `pavucontrol` para `soberano-audio`; módulo `[modules.volume]` da Wayle permanece intocado.

Critério de aceite: `./tools/build.sh --only soberano-audiod-rs --portable --no-sudo` gera `scripts/soberano-audiod-rs`; serviço sobe no login; `Super + Alt + O` abre a GUI temática; GUI controla tudo que a CLI controla; `qa-vm.sh --static-only` sem regressão.

### Fase 3 — Cenas avançadas, microfone virtual e perfis (3–4 dias)

**Status: concluída em 2026-12-21** (CLI/IPC/watch/testes; aba Microfone da GUI fica para o polimento da Fase 4).

- Fonte virtual `Audio/Source/Virtual` + `monitor.passthrough=true`; mix de microfone (múltiplas fontes/canal monitor somadas nos mesmos inputs). Feito: `soberano.mic.<id>`, `monitor.channel-volumes=true` para volume/mute efetivos, `mix` por cena/CLI, fan-out mono, reconciliação de links e hotplug.
- Perfis automáticos por sink/source padrão (ex.: cena `fone` ao conectar Bluetooth/USB; cena `hdmi` ao trocar saída). Feito: `[[profiles]]` com globs, `priority`, `profile.applied`, fallback de fonte e suporte a modo canal.
- Regras de app com glob, prioridade e override manual persistente; opção de lembrar último canal por app. Feito: `priority`/`enabled`, override em `state.json`, `app.override`/`clear_override`, `general.remember_last_channel`.
- Notificações/eventos ricos; `soberano-audio watch --json` para Wayle/scripts. Feito: `state.changed` com `changes`/`scene_name`/defaults/`timestamp_ms` + `profile.applied`; `watch --json` emite os eventos crus.
- Testes de hotplug/suspend com dispositivo virtual de teste. Feito: 20 testes `daemon_fake` (hotplug de mic/sink/source, unplug/replug, suspend/resume, mix, perfis, override, eventos) e 2 testes PipeWire isolado (canal + mic com captura real, mix, mute, destroy).

Critério de aceite: trocar saída padrão aplica o perfil correspondente; app desconectado/reconectado volta ao canal da regra; microfone virtual aparece para apps de chamada e transporta áudio do mic físico. Verificado em `FakeBackend` e no PipeWire isolado (captura de tom 1 kHz pelo mic virtual com volume/mute e mix).

### Fase 4 — EQ, medidores e polimento (4–6 dias, opcional)

- EQ 3 bandas por canal via `module-filter-chain` (`builtin:biquad`) ou `module-parametric-equalizer` (validado no spike), com presets persistidos na cena.
- Medidores peak/RMS via stream de captura do monitor do canal (ou filtro de medição), publicados no IPC só para assinantes (sem wakeups quando ninguém assina).
- Delay/sync por canal, mute groups, balanço L/R.
- Empacotamento/limpeza de docs e handoff `AGENTS.md` para o agy.

Critério de aceite: EQ audível e mensurável (resposta em frequência via sweep/captura), medidores batem com o sinal, overhead de CPU/latência medido e documentado.

---

## 6. Integração com o stack Soberano (arquivos)

| Arquivo | Alteração |
| :--- | :--- |
| `tools/soberano-audiod-rs/` | Crate novo (Cargo.toml, Cargo.lock, src/, config.example.toml, scenes/, README.md, PLAN.md) |
| `tools/build.sh` | `soberano-audiod-rs` em `ALL_CRATES`; checagem `pkgconf` + `pkg-config --exists libpipewire-0.3` quando o crate for selecionado; symlinks em `link_crate_binaries` |
| `config/systemd/user/soberano-audiod.service` | Novo unit (seção 3.7); `install.sh` já instala todos os units de `config/systemd/user` |
| `install.sh` | Symlinks `~/.local/bin/soberano-audio` e `soberano-audiod`; seed de config/cena inicial; `systemctl --user enable --now soberano-audiod.service` junto ao `soberano-soundd` |
| `scripts/soberano-update.sh` | `scripts/soberano-audiod-rs` em `LOCAL_BINARIES`; symlinks; enable/restart do serviço no bloco de serviços |
| `config/hypr/config/binds.lua` | Bind `Super + Alt + O` → `soberano-audiod-rs gui` (tecla livre; `XF86Audio*` intactos com `wpctl`) |
| `config/wayle/config.toml` | Sem mudança no MVP; futuramente módulo custom ou trocar clique do `tape` (só com aprovação) |
| `tools/README.md` | Linha do crate na tabela e contagem de crates |
| `opencode_changes.md` | Registro de cada etapa/commit |

Não mexer em: `soberano-soundd-rs` (sons de UI), `soberano-wallpaper-watcher-rs` (usa `pactl` para auto-mute), `config/pipewire/.../50-soberano-lowlatency.conf`, binds `XF86Audio*`. `pavucontrol` permanece instalado nesta máquina como ferramenta de emergência, mas não é mais dependência do `install.sh`.

---

## 7. Testes e verificação

- **Unitários:** parsing/validação de config e cenas, merge cena→estado, regras de app (match exato/glob/prioridade), protocolo JSON-RPC, mapeamento de volume cúbico.
- **FakeBackend:** daemon completo sem PipeWire (coordenador + IPC + CLI + persistência) em `cargo test`.
- **Integração PipeWire isolada:** runtime dir próprio em `/tmp/opencode/` com PipeWire/WirePlumber/pipewire-pulse; sem tocar na sessão viva do operador. Testes `#[ignore]` rodados com `cargo test -- --ignored`.
- **Matriz de aceite manual (sessão viva, com cuidado):**
  1. Daemon sobe, cria canal, `wpctl status`/`pw-dump` mostram o nó `soberano.channel.*`.
  2. App real (ex.: `mpv`/`firefox`) movido para o canal toca no hardware alvo; volume/mute do app, do canal e do hardware agem de forma independente.
  3. Salvar cena, reiniciar o daemon/serviço, cena restaurada e app roteado de novo.
  4. `kill -9` no daemon: canais somem, áudio volta ao sink padrão, nenhum nó órfão em `pw-dump`.
  5. Desconectar/reconectar o sink físico alvo: rota reconcilia sozinha; se o alvo não existe, canal fica sem rota e avisa no status (não redireciona para lugar errado).
  6. GUI abre com tema ativo, reflete mudanças feitas via CLI em tempo real e vice-versa.
  7. Build portátil + `tools/build.sh --only soberano-audiod-rs --portable --no-sudo`; `qa-vm.sh --static-only`.
- **Métricas:** RSS do daemon (< 15 MB desejável), 0 wakeups em idle, latência extra da rota virtual (medida no spike e reportada no README).

---

## 8. Riscos e mitigação

| Risco | Mitigação |
| :--- | :--- |
| `support.null-audio-sink`/`adapter` são detalhes internos do PipeWire e podem mudar | Spike fixa o comportamento em 1.6.12; propriedades centralizadas num módulo; feature gate `v0_3_41`; fallback documentado via `pactl load-module module-null-sink`/`module-remap-source` |
| Metadado `target.node` pode variar entre versões do WirePlumber | Validar no spike; fallback `pactl move-sink-input`/`move-source-output`; reaplicar regra em eventos de registro (stream recriado) |
| Latência/qualidade da rota canal→hardware | Preferir links nativos (A); medir latência; manter quantum 512/48 kHz do Soberano; se necessário, loopback (B) ou `node.latency` explícito |
| WirePlumber re-linkar streams ao mudar default ou hotplug | Testar no spike; usar metadados e reconciliação idempotente; nunca lutar com override manual do usuário |
| Crash do daemon deixar áudio mudo | `object.linger=false`; systemd `Restart=on-failure`; estado persistido; fail-safe do sink padrão |
| Vazamento de licença (GPL/AGPL) | `orion` e `cross` só leitura; nenhum arquivo copiado; `pipeweaver` só conceitos ou trechos MIT pequenos com atribuição explícita em NOTICE/README |
| Escopo inflar para "engine de áudio" | Regra fixa: dados no PipeWire; DSP só via módulos nativos ou crate separado na Fase 4 |
| Dependência de headers `libpipewire-0.3` no build | `pipewire` já está em `SYSTEM_STACK` do `install.sh`; checar `pkg-config --exists libpipewire-0.3` no `build.sh` (como `pam`/`pkgconf` no lock) |
| Conflito com binds/atalhos existentes | `Super + Alt + O` verificado livre; `XF86Audio*` e `Super + Alt + M` intocados |

---

## 9. Defaults assumidos (revisáveis pelo operador)

- Nome do crate: `tools/soberano-audiod-rs/` (segue o sufixo `-rs` dos outros crates), binário `soberano-audiod-rs`, symlinks `soberano-audiod` e `soberano-audio`.
- Sink padrão continua **hardware** por default (fail-safe); modo "tudo pelo canal" é opt-in por cena.
- Binds de volume continuam via `wpctl` (master do hardware), mesmo com o daemon ativo.
- UI em GTK4 no mesmo binário (subcomando `gui`), sem servidor HTTP.
- Cenas em TOML por arquivo; sem SQLite.
- EQ e medidores ficam para a Fase 4 (opcional), usando módulos nativos do PipeWire primeiro.
- Atalho da GUI: `Super + Alt + O`.
- `pavucontrol` permanece instalado nesta máquina como ferramenta de emergência, mas saiu do `install.sh`; o clique do `tape` na Wayle abre `soberano-audio`.

---

## 10. Próximo passo imediato

Executar a **Fase 0 (spike)** quando o operador liberar: validar a topologia de canal virtual + rota + movimentação de app por metadado no PipeWire 1.6.12/WirePlumber 0.5.21, registrar os resultados em `tools/soberano-audiod-rs/docs/spike-notes.md` e então iniciar a Fase 1 pelo esqueleto do crate + backend PipeWire + CLI.

Nada foi alterado no sistema, nos serviços ou nos binds nesta etapa — só estudo e este plano.
