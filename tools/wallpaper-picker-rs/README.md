# Soberano Wallpaper Picker (`wallpaper-picker-rs`)

Cofre de papéis de parede com preview grande, miniaturas assíncronas e filtro por categoria, em GTK4 + `gtk4-layer-shell`.

- **Atalho**: `Super + W`
- **Acervo**: 201 itens estáticos em `wallpapers/` (chips Todos / Dynamic / Anime / Lofi / Natureza / City / Space), mais **Oficina Steam** online (`AppID 431960`, atalho `--workshop`), **Steam Engine** local (`linux-wallpaperengine`), **Vídeos** e **Wallpaper Animator (IA)**
- **Oficina Steam, Filtros Multi-Critério & Login QR Code Steam Mobile (sem senha no teclado)**: a aba **Oficina Steam** navega pelo catálogo em 1 único round-trip HTTP/2 (`--compressed`, parser direto do JSON SSR `valve-ssr-data` com fallback automático em `GetPublishedFileDetails` + busca por termo, URL ou ID numérica) com sub-modo **Explorar** / **Inscritos** (nuvem da conta + `appworkshop_431960.acf` + fallback offline), cache em disco com TTL (`10 min`, máx. `4` consultas em `workshop_query_cache.json`), ordenação (`Alta`/`Melhores`/`Recentes`), tipos (`Todos`/`Cena`/`Vídeo`/`Web`), botão rápido de classificação etária (**SFW** / **Tudo (+18)** / **18+ (Mature)** / **Sugestivo**) e gaveta retrátil (`GtkRevealer`) combinando **Período** (`days=`), **Resolução** (com auto-detecção do monitor ativo no Hyprland), **Gênero** e filtro automático contra aplicativos Windows (`.exe`). Renderiza o **QR Code oficial (`IAuthenticationService`)** em vetor Cairo puro (`qrcode`), isola cookies/tokens (`0700`/`0600` em `~/.config/soberano/steam/`, streaming via `stdin` fora de `/proc/<pid>/cmdline` e jars efêmeros RAII), prioriza em onda HTTP/2 os primeiros `9` cards visíveis (`--parallel-max 12` + `stdbuf -oL`) na qualidade nativa do criador, mantém cache limitado (`150` miniaturas em `workshop_thumbs_hq`), ring cache de 4 páginas em RAM sem texturas e hidratação/despejo inteligente sem upscale via `Pixbuf::file_info` por viewport (`release_textures()` ao trocar de aba)
- **Live Wallpapers sem atrito (`v2.1.4` → `v2.2.3+`)**: transição instantânea em plano de fundo sem janela piscando do `linux-wallpaperengine`, overlay de compatibilidade de shaders via `v3-hardlink` (corrige trails/partículas/mouse), shim Rust global de cursor `libsoberano_lwe_mouse.so` a `125 Hz`, deduplicação canônica de symlinks da Workshop, mapeamento rápido de capabilities em containers `PKGV` (patcheando `_rt_FullDepthBuffer`), patch automático de `project.json`, inspetor interativo de propriedades por cena e `--live-restore` (`skip_palette_sync`) usado na saída do `GameMode` para devolver a cena animada sem reiniciar o Wayle duas vezes. A aba de configurações expõe **Hz nativo detectado do monitor** (além de 30/60/120/144/240 FPS) para evitar judder em painéis 165 Hz, e o fallback `mpvpaper` agora respeita volume/mudo, scaling (`fill`/`fit`/`stretch`), auto-mute/fullscreen pause (via watcher) e detecção em `is_live_engine_running()`
- **Cache com auto-invalidação**: o manifesto em `~/.cache/soberano_wallpapers_manifest.json` é acompanhado por `~/.cache/soberano_wallpapers_manifest.sig` (contagem + mtime dos diretórios estáticos, Steam Workshop em profundidade 2, `libraryfolders.vdf`, Wallpaper Animator e presença dos motores); novos downloads na Workshop aparecem automaticamente na próxima abertura (`--refresh-cache` força re-scan headless)
- **Preview**: miniatura em resolução cheia do item selecionado, com badge `ATUAL NO DESKTOP`
- **Ações**: aplicar (dispara o Matugen), sortear aleatório, parar live wallpaper
- **Teclado**: `Enter` aplica, `Esc` fecha, duplo clique aplica
- **Tema**: paleta do Matugen + gramática visual `soberano-theme-style` aplicadas na abertura; nenhum asset de cor próprio

## Build

```bash
./tools/build.sh --only wallpaper-picker-rs
```

O binário sai em `scripts/wallpaper-picker-rs` (o `build.sh` copia de `tools/.target/release/`). A compilação local usa `-C target-cpu=native`; o artefato commitado é portátil (`x86-64` baseline, 0 instruções AVX-512) e serve de fallback imediato em qualquer máquina cliente.
