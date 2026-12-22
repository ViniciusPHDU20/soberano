# `soberano-shot-rs`

Suíte nativa de captura de tela, conta-gotas de cor (lupa de pixels), editor vetorial e pin flutuante do Soberano em Rust + Wayland (`zwlr-screencopy-manager-v1`) + GTK4 + Cairo. Substitui `grim`, `slurp`, `swappy`, `hyprpicker` e `ScreenShot.sh`.

## Modos

| Comando | Atalho | O que faz |
| :--- | :--- | :--- |
| `soberano-shot-rs --area` | `Print` / `Super + Shift + S` | Congela o monitor, seleciona região com lupa ao vivo e abre o editor vetorial (seta, retângulo, elipse, pincel, marca-texto, blur/mosaico, passos numerados, texto, pin, copiar, salvar) |
| `soberano-shot-rs --full` | `Super + Print` | Captura a tela inteira direto no editor vetorial |
| `soberano-shot-rs --copy` | `Super + Shift + Print` | Seleção congelada → copia direto para `wl-copy` sem abrir editor |
| `soberano-shot-rs --full-copy` | CLI | Tela cheia → copia direto para `wl-copy` |
| `soberano-shot-rs --pick` | `Super + P` | Conta-gotas congelado com lupa 11×11 de pixels, HEX, RGB e HSL |
| `soberano-shot-rs --output <arquivo.png>` | CLI / QA | Captura não interativa da tela inteira salvando PNG diretamente |
| `soberano-shot-rs --pin <arquivo.png>` | Editor / CLI | Abre imagem fixada flutuante (arrastar + zoom no scroll + `Esc` fecha) |

## Build

```bash
./tools/build.sh --only soberano-shot-rs
```
