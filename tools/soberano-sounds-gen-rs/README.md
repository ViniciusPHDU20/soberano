# Soberano Audio DSP Pack Generator (`soberano-sounds-gen-rs`)

Sintetizador DSP nativo em Rust puro (zero dependências externas, zero Python/NumPy) que gera em paralelo os 230 arquivos de áudio interativo (23 temas × 10 eventos) em 48 kHz mono com normalização EBU R128 (`loudnorm`) e codificação Opus 32 kbps via pipe direto para `ffmpeg`.

- **Modelos acústicos dedicados por tema**: Karplus-Strong (koto/kalimba), ressonadores modais inarmônicos (sino de templo, cristal, handpan, régua de aço, relojoaria suíça), síntese FM + bitcrush (cyberpunk/ROG), arpejos chiptune pulsados (retro terminal), pads analógicos Maj9 (velvet/tape) e percussão orgânica (marimba/bambu/origami).
- **Paralelismo nativo**: distribui os 230 eventos por todos os núcleos da CPU sem gravar arquivos `.wav` temporários em disco.

## Uso

```bash
soberano-sounds-gen-rs                  # gera apenas arquivos ausentes em sounds/themes/
soberano-sounds-gen-rs --force          # regera todos os 230 .opus em paralelo
soberano-sounds-gen-rs --theme cyberpunk-glow --force
soberano-sounds-gen-rs wav nordic-slate theme /tmp/out.wav
```

## Build

```bash
./tools/build.sh --only soberano-sounds-gen-rs
```
