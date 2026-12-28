# `soberano-files-rs` — Soberano Files

Gerenciador de arquivos nativo em Rust + GTK4 para o **Soberano** (*Desktop Wayland em Rust*), substituindo o `nemo` no atalho `Super + E` e como handler padrão de `inode/directory`.

## Recursos

- **Navegação moderna**: abas (`Ctrl+T`/`Ctrl+W`), painel duplo (`F3`), breadcrumb editável (`Ctrl+L`), busca instantânea (`Ctrl+F`), pré-visualização Quick Look (`Espaço`) e painel lateral de Locais, Favoritos e Volumes.
- **Ícones e fontes nativos do sistema**: resolve ícones coloridos Freedesktop/GIO (`gio::content_type_guess` + `gio::ThemedIcon`) e monitora `~/.config/gtk-4.0/settings.ini` + paleta Matugen ao vivo.
- **Personalização por ferramenta (Camada 2)**: segue automaticamente o **Tema do Sistema** ou aplica qualquer um dos **10 layouts estruturais** (`auto`, `clean`, `compact`, `studio`, `cyber`, `commander`, `gallery`, `focus`, `bottom-bar`, `right-sidebar`), **9 materiais** e transparência regulável via aba **`+ Ferramentas · 12`** do Soberano Studio.

## Uso

```bash
soberano-files [PASTA...]           # abre pasta(s) em abas
soberano-files --dual               # abre em painel duplo (F3)
soberano-files --preview            # abre com Quick Look lateral
soberano-files --select <ARQUIVO>   # abre a pasta pai selecionando o item
soberano-files --probe              # diagnóstico de volumes, tema e config
```

## Compilação

```bash
./tools/build.sh --only soberano-files-rs
./tools/build.sh --portable --only soberano-files-rs
```
