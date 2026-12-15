# Soberano LWE Mouse Shim (`soberano-lwe-mouse-shim`)

Biblioteca compartilhada (`cdylib`, compilada para `scripts/libsoberano_lwe_mouse.so`) em Rust puro (`libc` mínimo via FFI direta, zero crates pesados) carregada via `LD_PRELOAD` ao iniciar cenas interativas no `linux-wallpaperengine`.

## O que resolve

- **Cursor reativo global no Hyprland**: o upstream do `linux-wallpaperengine` (`WaylandMouseInput::position()`) depende de eventos `wl_pointer` locais que não alcançam superfícies `wlr-layer-shell` abaixo de janelas em foco.
- **Polling leve via `cursorpos` (`125 Hz`)**: intercepta a consulta de posição do ponteiro e sincroniza as coordenadas globais direto do `.socket.sock` do Hyprland, devolvendo resposta instantânea para cenas 2D/3D, partículas e reflexos reativos ao mouse mesmo com terminal ou jogo por cima.
- **Portabilidade & `soberano-update`**: compilado em `x86-64` baseline (`AVX512_ZMM_COUNT=0`), protegido em `LOCAL_BINARIES` e validado pelo `soberano-doctor`.

## Build

```bash
RUSTFLAGS="-C target-cpu=x86-64" cargo build --manifest-path tools/soberano-lwe-mouse-shim/Cargo.toml --release
```
