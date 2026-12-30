# Soberano Big Picture (`soberano-bigpicture-rs`)

Interface de console 10-foot nativa em **Rust + GTK4 + Cairo + Linux `evdev`** para a biblioteca Steam do ecossistema Soberano (`0% CEF`, zero acoplamento com anti-cheat externo).

## Recursos principais
- **Biblioteca Steam multi-disco nativa:** lê `libraryfolders.vdf`, `appmanifest_*.acf`, `localconfig.vdf` e arte local (`library_capsule`, `library_hero`, `library_header`, `logo.png` com auto-recorte de margem transparente), classificando `PROTON` e `NATIVO`.
- **Controle nativo Linux `evdev`:** detecção hot-plug de Xbox, DualSense, DualShock, Switch Pro e 8BitDo via ioctls `<linux/input.h>`, leitura de bateria via sysfs e espelho 1:1 no teclado.
- **4 Layouts de Console + 12 Materiais Táteis 100% Matugen:** `Cinemático`, `Vitrine Hero`, `Grade Tática` e `Prateleiras Deck`, acompanhando em tempo real a paleta Matugen e os 48 temas do Soberano.
- **Modo Console Puro em duas camadas:**
  1. **No desktop normal (`Super + Shift + B`):** pausa serviços visuais da barra/HUD/wallpaper e desativa blur/sombra/animações/shader do Hyprland enquanto aberto, restaurando tudo atomicamente ao sair (com manifesto crash-safe em `~/.cache/soberano_bigpicture_restore.toml`).
  2. **Sessão Dedicada 0% Desktop (`soberano-bigpicture-session`, tecla `F2` no Soberano Greeter):** sobe um compositor Hyprland bare-metal contendo apenas PipeWire/WirePlumber, `soberano-audiod`, `soberano-polkitd`, `soberano-bigpicture-rs --dedicated-session` e Steam — mascarando em runtime (`tmpfs /run/user`) `hyprland-session.target` e `graphical-session.target` com remoção automática na saída e auto-cura no `autostart.lua` do desktop normal.

## Comandos
```bash
soberano-bigpicture                        # Abre em tela cheia com Modo Console Puro
soberano-bigpicture --windowed             # Modo janela
soberano-bigpicture --no-console-mode      # Mantém barra/wallpaper em segundo plano
soberano-bigpicture --scan                 # Diagnóstico CLI de bibliotecas e jogos Steam
soberano-bigpicture --restore-desktop      # Restaura estado pendente após queda inesperada
soberano-bigpicture-session --generate-only # Gera e imprime o Lua bare-metal da sessão dedicada
```
