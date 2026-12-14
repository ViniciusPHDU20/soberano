# Soberano Wallpaper Picker (`wallpaper-picker-rs`)

Cofre de papéis de parede com preview grande, miniaturas assíncronas e filtro por categoria, em GTK4 + `gtk4-layer-shell`.

- **Atalho**: `Super + W`
- **Acervo**: 201 itens estáticos em `wallpapers/` (chips Todos / Dynamic / Anime / Lofi / Natureza / City / Space), mais abas automáticas **Vídeos & Steam Engine** (`linux-wallpaperengine`, Workshop AppID `431960`) e **Wallpaper Animator (IA)** quando instalados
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
