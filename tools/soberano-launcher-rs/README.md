# `soberano-launcher-rs`

Lançador unificado nativo do Soberano em Rust + GTK4 + `gtk4-layer-shell` com morfogênese total nos **48 temas** via `soberano-theme-style`. Substitui `fuzzel`, `gnome-calculator` e a interface crua de texto do `cliphist`.

## Modos

| Comando | Atalho | O que faz |
| :--- | :--- | :--- |
| `soberano-launcher-rs` (`--apps`) | `Super + D` | Busca fuzzy em apps `.desktop` com frecency, ações rápidas Soberano (`>`) e calculadora inline automática |
| `soberano-launcher-rs --clipboard` | `Super + V` | Histórico visual (`cliphist`) com miniaturas reais de imagem, preview de cores hex/RGB, deletar item (`Delete`) e limpar tudo |
| `soberano-launcher-rs --calc` | `Super + C` | Calculadora científica com histórico na sessão, leitura `DEC`/`HEX`/`BIN` e cópia direta |
| `soberano-launcher-rs --windows` | prefixo `w:` | Lista janelas abertas no Hyprland ordenadas por foco recente (`focusHistoryID`) |
| `soberano-launcher-rs --dmenu` | interno | Menu drop-in compatível com `-p`, `-w`, `-l` e `--index` usado pelos seletores do Soberano |

## Build

```bash
./tools/build.sh --only soberano-launcher-rs
```
