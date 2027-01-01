# Soberano EAC Sandbox

Ferramenta nativa e independente em **Rust + GTK4** para rodar **Epic Games Launcher (AppImage)** e **Easy Anti-Cheat Linux v2** em uma conta Linux isolada e sessão Hyprland mínima — separada do seu desktop principal e da sua biblioteca Steam.

## Arquitetura de Privilégio Mínimo

O projeto separa estritamente interface e operações privilegiadas em dois binários:

1. **`soberano-eac-sandbox`** (usuário comum, sem root):
   - Interface gráfica GTK4 adaptativa (herda paleta Matugen no Soberano ou usa tema escuro standalone em Arch/CachyOS puro).
   - Pré-checagem instantânea de hardware e EAC Linux v2 (UEFI, Secure Boot, Setup Mode, TPM 2.0, PCR SHA-256, IOMMU DMAR/IVRS, kernel `linux-cachyos-eac`, GPU NVIDIA/AMD/Intel, driver NVIDIA, monitores `hyprctl`, partições `lsblk`).
   - Checagem de driver NVIDIA: detecta o módulo open 620 (`linux-cachyos*-nvidia-open`, regressão Xid 109 / CTX SWITCH TIMEOUT em Fortnite/Proton) e oferece a troca para a série proprietária 580.196.11 (`nvidia-580xx`) instalada para os kernels normal e EAC.
   - Modo CLI headless (`--check` e `--json`).
2. **`soberano-eac-helper`** (root apenas via Polkit `pkexec`):
   - Validação rígida de entradas (regex de usuário, recusa de NTFS como HOME da sandbox, verificação de cabeçalho ELF do `.AppImage`, zero interpolação shell).
   - Blindagem DAC de `/home/<admin>` (`0700`), diretório-pai (`0711`), partições extras (`0700`) e montagens NTFS em `/etc/fstab` (`fmask=0077,dmask=0077`) com backup automático em `/var/lib/soberano-eac-sandbox/fstab.bak`.
   - Geração automática de sessão Hyprland mínima (`hyprland.lua` em Hyprland 0.55+ ou `hyprland.conf` em versões anteriores), wrapper `launch-epic.sh` específico para NVIDIA/AMD/Intel, Discord isolado (`Super+D`), Gestor de Áudio (`Super+O`) e agente Polkit.
   - Subcomando `nvidia-580xx [--dry-run]`: troca os pacotes NVIDIA 620 open pela série proprietária 580.196.11 (580xx) nos kernels normal e EAC, mantendo o fallback de rollback pelo pacman.
   - Auditoria real com queda de privilégios (`runuser -u <sandbox_user>`) testando cada pasta bloqueada, `sudo` e grupos.
   - Rollback completo preservando os arquivos dos jogos por padrão.

## Modelo de Segurança (Honesto)

- **O que isola:** o processo do Epic Games Launcher, Wine/Proton e dados do jogo rodam como um usuário Linux sem privilégios (`0` grupos `wheel`/`sudo`/`storage`/`disk`), sem acesso de leitura ao seu `/home`, `~/.ssh`, `~/.gnupg` ou discos pessoais marcados na interface.
- **Kernel EAC sob demanda:** o kernel `linux-cachyos-eac` só sobe quando você dispara **Reiniciar no Kernel EAC (1 Boot)** (`eac-setup boot`). No próximo reinício (`Super+Ctrl+R`), o sistema volta automaticamente para o kernel normal.
- **Limite real:** enquanto um boot no kernel EAC estiver ativo, o módulo do kernel opera em ring 0 durante aquele boot; a separação de sessão, conta e boot único reduz a superfície de exposição sem interferir no uso diário.

## Compilação e Instalação

Requisitos em Arch / CachyOS: `rust`, `gtk4`, `polkit`, `util-linux` (`lsblk`/`runuser`). Para o kernel EAC Linux v2: `cachyos-settings` (`eac-setup`, `eac-status`) em CachyOS.

```bash
chmod +x install.sh uninstall.sh
./install.sh
```

Para testar sem instalar no sistema:

```bash
RUSTFLAGS="-C target-cpu=x86-64" cargo test
RUSTFLAGS="-C target-cpu=x86-64" cargo build --release
./target/release/soberano-eac-sandbox --check
```

## Desinstalação

```bash
./uninstall.sh
```
