#!/usr/bin/env bash
# ==============================================================================
# Soberano — Listas canônicas de dependências (fonte única)
# Sourced por install.sh e soberano-deps.sh para que o update reponha exatamente
# as mesmas dependências que o instalador instala (sem listas duplicadas).
# ==============================================================================

SOBERANO_BASE_PKGS=(
    base-devel
    git
    curl
    wget
    jq
    expac
    pciutils
    pacman-contrib
)

# Backends obrigatórios do Soberano Files (AES-256 7z, discos, SMB, AppImage)
SOBERANO_FILES_RUNTIME_PKGS=(
    7zip
    gvfs
    gvfs-smb
    udisks2
    fuse2
)

SOBERANO_STACK_MINIMAL=(
    hyprland
    pam
    xdg-desktop-portal-hyprland
    polkit
    pipewire
    pipewire-pulse
    wireplumber
    playerctl
    ttf-jetbrains-mono-nerd
    noto-fonts
    kitty
    fish
    awww
    cliphist
    wl-clipboard
    brightnessctl
    libnotify
    7zip
    gvfs
    udisks2
    fuse2
    gtk4
    gtk4-layer-shell
    adw-gtk-theme
)

SOBERANO_STACK_FULL=(
    # Compositor & Portals
    hyprland
    pam
    xdg-desktop-portal-hyprland
    xdg-desktop-portal-gtk
    qt5-wayland
    qt6-wayland
    polkit

    # Audio Engine (pipewire-jack é adicionado condicionalmente se não houver provedor jack)
    pipewire
    pipewire-pulse
    pipewire-alsa
    wireplumber
    playerctl

    # Nerd Fonts, Icons & 48-Theme Typography Suite (official Arch extra)
    ttf-jetbrains-mono-nerd
    ttf-meslo-nerd
    noto-fonts
    noto-fonts-cjk
    noto-fonts-emoji
    otf-font-awesome
    inter-font
    ttf-space-mono-nerd
    ttf-nunito
    adobe-source-serif-fonts
    ttf-atkinson-hyperlegible
    ttf-montserrat
    ttf-lato
    ttf-eurof
    adobe-source-sans-fonts
    ttf-cascadia-code
    ttf-liberation
    ttf-terminus-nerd
    ttf-opensans
    ttf-roboto
    ttf-fira-mono
    ttf-inconsolata
    ttf-fantasque-sans-mono
    ttf-cormorant
    ttf-linux-libertine
    ttf-anonymous-pro
    ttf-fira-sans
    ttf-mononoki-nerd
    ttf-ubuntu-font-family
    adobe-source-code-pro-fonts
    ttf-fira-code
    ttf-crimson-pro
    ttf-gentium-plus
    ttf-hack
    otf-ipaexfont
    ttf-iawriter-nerd
    otf-geist-mono-nerd
    ttf-caladea
    otf-junicode
    otf-overpass
    ttf-ibm-plex
    ttf-arimo-nerd
    ttf-3270-nerd
    ttf-charis
    ttf-carlito
    ttf-0xproto-nerd
    ttf-bigblueterminal-nerd
    otf-commit-mono-nerd
    otf-hasklig-nerd
    otf-hermit-nerd
    ttf-victor-mono-nerd
    ttf-d2coding-nerd
    otf-monaspace
    ttf-go-nerd
    otf-libertinus

    # Desktop Apps (bound in variables.lua — gerenciador de arquivos é o soberano-files-rs nativo)
    firefox
    gnome-text-editor

    # Soberano Files Runtime Backends (AES-256 7z/volumes, montagem USB/SFTP/SMB, AppImage)
    7zip
    gvfs
    gvfs-smb
    udisks2
    fuse2

    # Utilities & Shell Stack
    kitty
    btop
    fastfetch
    fish
    awww
    cliphist
    wl-clipboard
    brightnessctl
    libnotify
    imagemagick
    gtk4
    gtk4-layer-shell
    adw-gtk-theme
)
