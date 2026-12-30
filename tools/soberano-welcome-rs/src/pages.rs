//! Structured 9-page presentation content for Soberano Welcome.
//! Each page pairs a custom FreeBSD Beastie presenter pose with clear,
//! practical explanations and direct quick-launch actions.

pub const PAGE_COUNT: usize = 9;

#[derive(Clone, Copy)]
pub struct StatChip {
    pub value: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Copy)]
pub struct InfoCard {
    pub icon: &'static str,
    pub title: &'static str,
    pub body: &'static str,
}

#[derive(Clone, Copy)]
pub struct FolderNode {
    pub depth: u8,
    pub path: &'static str,
    pub badge: &'static str,
    pub desc: &'static str,
}

#[derive(Clone, Copy)]
pub struct ShortcutItem {
    pub keys: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
}

#[derive(Clone, Copy)]
pub struct ActionButton {
    pub icon: &'static str,
    pub label: &'static str,
    pub command: ActionCmd,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionCmd {
    OpenStudio,
    OpenStudioLock,
    OpenStudioTools,
    OpenFilesHome,
    OpenFilesDotfiles,
    OpenAudio,
    OpenKeybinds,
    OpenWallpapers,
    OpenPower,
    OpenHardware,
    OpenSysup,
    OpenAppImages,
    OpenBigPicture,
    RunDoctorTerminal,
    OpenWebsite,
}

#[derive(Clone, Copy)]
pub enum PageBody {
    HeroCards {
        stats: &'static [StatChip],
        cards: &'static [InfoCard],
    },
    FolderArchitecture {
        intro: &'static str,
        nodes: &'static [FolderNode],
        tip: &'static str,
    },
    CardsGrid {
        columns: u8,
        cards: &'static [InfoCard],
        footer_note: &'static str,
    },
    ShortcutsGrid {
        items: &'static [ShortcutItem],
        footer_note: &'static str,
    },
}

#[derive(Clone, Copy)]
pub struct WelcomePage {
    pub id: usize,
    pub nav_icon: &'static str,
    pub nav_title: &'static str,
    pub eyebrow: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub beastie_asset: &'static str,
    pub beastie_caption: &'static str,
    pub speech: &'static str,
    pub body: PageBody,
    pub actions: &'static [ActionButton],
}

pub const PAGES: &[WelcomePage] = &[
    // -------------------------------------------------------------------------
    // PAGE 1 — BOAS-VINDAS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 1,
        nav_icon: "󰋜",
        nav_title: "Boas-vindas",
        eyebrow: "01 / 09 · APRESENTAÇÃO DO PROJETO",
        title: "Bem-vindo ao Soberano",
        subtitle: "Um projeto independente e inicial de Desktop Wayland em Rust para Arch Linux e CachyOS — feito por um dev solo para ajudar a comunidade, sempre em evolução.",
        beastie_asset: "01_welcome.webp",
        beastie_caption: "Beastie · Seu guia no Soberano",
        speech: "E aí! Eu sou o mascote do projeto e vou te apresentar passo a passo como o Soberano funciona, onde cada pasta mora e como deixar tudo do seu jeito!",
        body: PageBody::HeroCards {
            stats: &[
                StatChip { value: "31", label: "Binários em Rust" },
                StatChip { value: "49", label: "Temas (23 + Loja)" },
                StatChip { value: "120", label: "Layouts nas Ferramentas" },
                StatChip { value: "100%", label: "Adaptativo ao Wallpaper" },
            ],
            cards: &[
                InfoCard {
                    icon: "󱐋",
                    title: "Nativo em Rust + GTK4 / wgpu",
                    body: "Barra, lançador, arquivos, áudio, login/bloqueio 60 FPS, captura, AppImages e painel foram escritos em Rust compilado — zero Electron e zero Python.",
                },
                InfoCard {
                    icon: "󰏘",
                    title: "Paleta Viva via Matugen",
                    body: "Troque apenas o papel de parede e toda a interface — janelas, barra, menu, Greeter/lockscreen, Big Picture, cursores e shaders GLSL — reage automaticamente com zero cor fixa.",
                },
                InfoCard {
                    icon: "󰒓",
                    title: "Modular e Transparente",
                    body: "A base do projeto vive em ~/dotfiles enquanto suas preferências (~/.config/soberano/), temas da Loja e AppImages integrados ficam isolados e seguros em atualizações.",
                },
                InfoCard {
                    icon: "󰊗",
                    title: "Desktop & Modo Console 10-Foot",
                    body: "Hyprland em Lua com tearing imediato, Soberano Big Picture (Super + Shift + B) para jogar de controle com sessão 0% desktop, PipeWire nativo e autorreparo no Doctor.",
                },
            ],
        },
        actions: &[
            ActionButton {
                icon: "󰏘",
                label: "Abrir Soberano Studio",
                command: ActionCmd::OpenStudio,
                primary: true,
            },
            ActionButton {
                icon: "󰊗",
                label: "Abrir Big Picture",
                command: ActionCmd::OpenBigPicture,
                primary: false,
            },
            ActionButton {
                icon: "󰉋",
                label: "Explorar ~/dotfiles",
                command: ActionCmd::OpenFilesDotfiles,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 2 — ARQUITETURA DE PASTAS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 2,
        nav_icon: "󰙅",
        nav_title: "Arquitetura de Pastas",
        eyebrow: "02 / 09 · MAPA COMPLETO DO PROJETO",
        title: "Como as Pastas Funcionam",
        subtitle: "Tudo no Soberano segue uma separação limpa entre base do projeto, binários compilados, estado dinâmico de temas e suas configurações pessoais.",
        beastie_asset: "02_folders.webp",
        beastie_caption: "Apontando o mapa do projeto",
        speech: "Olha aqui ao lado! Nada fica jogado aleatoriamente: o código e os configs padrão moram em ~/dotfiles, enquanto tudo o que é seu fica protegido fora da árvore Git!",
        body: PageBody::FolderArchitecture {
            intro: "Árvore principal do ecossistema Soberano no seu sistema:",
            nodes: &[
                FolderNode {
                    depth: 0,
                    path: "~/dotfiles/",
                    badge: "RAIZ GIT",
                    desc: "Repositório central com instalador (install.sh), configurações padrão, código Rust e assets.",
                },
                FolderNode {
                    depth: 1,
                    path: "config/hypr/",
                    badge: "LUA",
                    desc: "Compositor Hyprland modular: variables.lua, binds.lua, autostart.lua, windowrules.lua e seus arquivos user_*.lua preservados.",
                },
                FolderNode {
                    depth: 1,
                    path: "config/matugen/ & wayle/",
                    badge: "TEMAS",
                    desc: "Templates dinâmicos de cores Material You, ícones simbólicos e definições estruturais dos temas.",
                },
                FolderNode {
                    depth: 1,
                    path: "tools/",
                    badge: "RUST",
                    desc: "Código-fonte das 30 crates Rust (31 binários nativos + 1 shim) e build.sh (recompila otimizado com -C target-cpu=native).",
                },
                FolderNode {
                    depth: 1,
                    path: "scripts/",
                    badge: "BINÁRIOS",
                    desc: "Executáveis prontos (soberano-*-rs), sessão dedicada 0% desktop (soberano-bigpicture-session) e scripts de operação (soberano-update.sh, soberano-doctor.sh).",
                },
                FolderNode {
                    depth: 1,
                    path: "assets/",
                    badge: "MÍDIA",
                    desc: "Wallpapers oficiais, shaders GLSL ES 300, pacotes de som, cursores e ilustrações desta tela.",
                },
                FolderNode {
                    depth: 0,
                    path: "~/.config/soberano/",
                    badge: "SEU PERFIL",
                    desc: "Suas escolhas pessoais (welcome.conf, files.toml, features.conf, appimages.toml, bigpicture/config.toml e temas da Loja). Updates nunca apagam.",
                },
                FolderNode {
                    depth: 0,
                    path: "~/.cache/soberano_*",
                    badge: "AO VIVO",
                    desc: "Estado ativo gerado automaticamente (tema atual, paleta Matugen, shaders retintados e overrides de layout).",
                },
                FolderNode {
                    depth: 0,
                    path: "~/.local/bin/",
                    badge: "PATH",
                    desc: "Symlinks diretos (soberano-theme, soberano-files, soberano-bigpicture, soberano-welcome, soberano-doctor) + integração user-space de AppImages.",
                },
            ],
            tip: "Dica de ouro: para adicionar atalhos ou comandos próprios sem conflitar com atualizações futuras, edite ~/dotfiles/config/hypr/config/user_binds.lua ou user_autostart.lua.",
        },
        actions: &[
            ActionButton {
                icon: "󰉋",
                label: "Abrir ~/dotfiles no Soberano Files",
                command: ActionCmd::OpenFilesDotfiles,
                primary: true,
            },
            ActionButton {
                icon: "󰋜",
                label: "Abrir Pasta Pessoal",
                command: ActionCmd::OpenFilesHome,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 3 — STUDIO, TEMAS & GREETER
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 3,
        nav_icon: "󰏘",
        nav_title: "Studio & Temas",
        eyebrow: "03 / 09 · PERSONALIZAÇÃO TOTAL",
        title: "Soberano Studio, Temas & Greeter",
        subtitle: "Um único centro visual (Super + Ctrl + B) capaz de abrir em tela cheia e transformar desktop, tela de bloqueio e tela de login em um clique.",
        beastie_asset: "03_studio.webp",
        beastie_caption: "Paleta viva · 0 hex fixo",
        speech: "Aqui é onde a mágica acontece! Cada tema muda a barra, o menu, os sons, o shader, a tela de bloqueio e o Greeter — e o Big Picture ainda traz sua própria gaveta Visual no controle!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰔎",
                    title: "23 Temas Oficiais + Loja GitHub (49)",
                    body: "Temas com silhuetas reais (Blueprint, Chronos, Portal, Origami, Glassmorphism, Baphomet, Biolum...) mais 26 pacotes verificados por SHA-256 direto na Loja.",
                },
                InfoCard {
                    icon: "󰍜",
                    title: "26 Barras & 20 Arquiteturas de Menu",
                    body: "Alterne a barra principal (soberano-bar-rs) e o Soberano Menu (soberano-launcher-rs) entre layouts horizontais, laterais, docas, cápsulas e HUDs táticos.",
                },
                InfoCard {
                    icon: "󰌾",
                    title: "23 Lockscreens & Greeter Unificado (Tab)",
                    body: "Renderização GPU 60 FPS (wgpu) pelo soberano-lock-rs com seletor visual de modos na tela de login (Tab ou clique entre Desktop, Big Picture 0% Desktop e Sandbox).",
                },
                InfoCard {
                    icon: "❖",
                    title: "+ Ferramentas (120 Layouts) & Big Picture",
                    body: "12 Ferramentas desktop seguem o tema ou usam 10 layouts e 9 materiais próprios; já o Big Picture tem sua gaveta Visual separada (Select/F2: 4 layouts e 12 materiais Matugen).",
                },
            ],
            footer_note: "Todos os shaders GLSL ES 300, superfícies GTK4 e o Big Picture recalculam cores em tempo real quando você troca de wallpaper.",
        },
        actions: &[
            ActionButton {
                icon: "󰏘",
                label: "Abrir Soberano Studio",
                command: ActionCmd::OpenStudio,
                primary: true,
            },
            ActionButton {
                icon: "󰌾",
                label: "Ver 23 Telas de Bloqueio",
                command: ActionCmd::OpenStudioLock,
                primary: false,
            },
            ActionButton {
                icon: "❖",
                label: "Ver + Ferramentas · 12",
                command: ActionCmd::OpenStudioTools,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 4 — FERRAMENTAS SOBERANAS NATIVAS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 4,
        nav_icon: "❖",
        nav_title: "Ferramentas",
        eyebrow: "04 / 09 · SUÍTE NATIVA EM RUST",
        title: "Ferramentas Soberanas",
        subtitle: "Substituímos utilitários pesados por ferramentas próprias integradas ao ecossistema — instantâneas, leves e compatíveis com seu tema, ícones e AppImages.",
        beastie_asset: "04_tools.webp",
        beastie_caption: "Suíte modular construída do zero",
        speech: "Todas essas ferramentas foram feitas sob medida em Rust + GTK4! No Soberano Files (Super + E) você até integra arquivos .AppImage direto pelo clique direito!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰉋",
                    title: "Soberano Files (Super + E) + AppImages",
                    body: "Abas, painel duplo (F3), prévia instantânea (Espaço), lixeira segura, 10 layouts e ação direta no clique direito para integrar qualquer .AppImage no sistema.",
                },
                InfoCard {
                    icon: "󰀻",
                    title: "Soberano Menu (Super + D) & Overview",
                    body: "Lançador ultrarrápido com busca fuzzy, calculadora, 20 arquiteturas e 11 materiais — acompanhado por Overview de janelas (Super + A) e Alt + Tab ao vivo.",
                },
                InfoCard {
                    icon: "󰕾",
                    title: "Soberano Audio (PipeWire) & Monitores",
                    body: "Daemon headless de baixo consumo + mesa de faders verticais por aplicativo (Super + Alt + O) e seletor nativo de monitores/Hz (Super + M).",
                },
                InfoCard {
                    icon: "󰄀",
                    title: "Wallpapers, Shot, AppImages & Sessão",
                    body: "Wallpapers estáticos/animados (Super + W), captura com editor vetorial e conta-gotas (Print), aba AppImages no Update e menu de sessão/S4 (Super + X).",
                },
            ],
            footer_note: "Quer personalizar só uma ferramenta sem mudar o resto do desktop? Abra o Studio na aba '+ Ferramentas · 12'.",
        },
        actions: &[
            ActionButton {
                icon: "󰉋",
                label: "Abrir Soberano Files",
                command: ActionCmd::OpenFilesHome,
                primary: true,
            },
            ActionButton {
                icon: "󰏗",
                label: "Gestor de AppImages",
                command: ActionCmd::OpenAppImages,
                primary: false,
            },
            ActionButton {
                icon: "󰕾",
                label: "Abrir Soberano Audio",
                command: ActionCmd::OpenAudio,
                primary: false,
            },
            ActionButton {
                icon: "󰸉",
                label: "Wallpapers",
                command: ActionCmd::OpenWallpapers,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 5 — ATALHOS ESSENCIAIS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 5,
        nav_icon: "󰌌",
        nav_title: "Atalhos Essenciais",
        eyebrow: "05 / 09 · FLUXO DE TRABALHO RÁPIDO",
        title: "Domine os Atalhos do Teclado",
        subtitle: "Você pode usar tudo pelo mouse na barra ou acelerar seu dia com estes atalhos principais — e consultar a lista completa a qualquer momento com Super + K.",
        beastie_asset: "05_shortcuts.webp",
        beastie_caption: "Tecla Super = seu comando mestre",
        speech: "Dica rápida: um toque sozinho na tecla Super abre o Dashboard, Super + Shift + B entra no Big Picture e Super + K abre o guia de atalhos — até por cima dos jogos!",
        body: PageBody::ShortcutsGrid {
            items: &[
                ShortcutItem { keys: "SUPER", name: "Dashboard Soberano", desc: "Toque isolado abre/fecha o painel de controle" },
                ShortcutItem { keys: "SUPER + D", name: "Soberano Menu", desc: "Abre programas, AppImages, arquivos e comandos" },
                ShortcutItem { keys: "SUPER + E", name: "Soberano Files", desc: "Gerenciador de arquivos nativo + clique direito AppImage" },
                ShortcutItem { keys: "SUPER + ENTER", name: "Terminal", desc: "Abre o terminal padrão na hora" },
                ShortcutItem { keys: "SUPER + CTRL + B", name: "Soberano Studio", desc: "Temas, Loja, barras, menus e bloqueio" },
                ShortcutItem { keys: "SUPER + SHIFT + B", name: "Soberano Big Picture", desc: "Modo Console 10-foot (F4 / Guide+LB: Alternador)" },
                ShortcutItem { keys: "SUPER + W", name: "Wallpapers", desc: "Troca o fundo e recalcula toda a paleta Matugen" },
                ShortcutItem { keys: "SUPER + A / ALT+TAB", name: "Overview & Alternador", desc: "Miniaturas ao vivo e troca rápida de janelas" },
                ShortcutItem { keys: "PRINT", name: "Soberano Shot", desc: "Captura de tela com editor vetorial, pin e cores" },
                ShortcutItem { keys: "SUPER + X / L", name: "Sessão & Bloqueio", desc: "Energia (X), bloqueio 60 FPS (L) e Tab no Greeter" },
                ShortcutItem { keys: "SUPER + ALT + O", name: "Soberano Audio", desc: "Canais virtuais, apps e mixer PipeWire" },
                ShortcutItem { keys: "SUPER + K", name: "Guia de Atalhos", desc: "Lista pesquisável (funciona também sobre jogos no Console)" },
            ],
            footer_note: "Feche janelas com Super + Q e troque áreas de trabalho com Super + 1..9. Na Sessão Console (Big Picture), Super + Tab / F4 / Guide + LB abre o Alternador do Console.",
        },
        actions: &[
            ActionButton {
                icon: "󰌌",
                label: "Abrir Guia Completo de Atalhos",
                command: ActionCmd::OpenKeybinds,
                primary: true,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 6 — MODO CONSOLE, BARE-METAL & JOGOS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 6,
        nav_icon: "󰊗",
        nav_title: "Console & Jogos",
        eyebrow: "06 / 09 · MODO CONSOLE 10-FOOT E LATÊNCIA ZERO",
        title: "Modo Console, Bare-Metal & Jogos",
        subtitle: "Do desktop bare-metal de latência mínima até uma experiência 100% videogame com controle, Steam headless e trilha EAC isolada.",
        beastie_asset: "06_gaming.webp",
        beastie_caption: "Console 10-foot · Input lag mínimo",
        speech: "Quer usar o PC igual videogame ou jogar competitivo no talo? O Big Picture roda 100% no controle (até em sessão 0% desktop!), baixa jogos Steam sem CEF e protege seu controle com Focus Guard!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰊗",
                    title: "Soberano Big Picture (Super + Shift + B)",
                    body: "Console 10-foot com abertura Beastie 60 FPS, controle evdev nativo com Focus Guard Wayland (zero clique fantasma atrás do jogo), 4 layouts / 12 materiais (Select/F2) e Sessão Dedicada 0% Desktop.",
                },
                InfoCard {
                    icon: "❖",
                    title: "Alternador do Console (Guide+LB / F4 / Super+Tab)",
                    body: "Gestor de jogos e espaços estilo PS5/SteamOS: retoma seu jogo ativo em 1 toque A, filtra espaços por LB/RB, encerra apps travados com X e traz Acesso Rápido (Áudio, Discord, Arquivos, Updates).",
                },
                InfoCard {
                    icon: "󰓓",
                    title: "Steam Headless, QR Code & Discos (F3)",
                    body: "Integrado ao soberano-steam-rs (0% CEF): login Steam Guard por QR em Cairo, biblioteca Instalados + Nuvem, download CDN 16x e Gestor de Armazenamento (F3/L3) para mover jogos entre discos.",
                },
                InfoCard {
                    icon: "󱐋",
                    title: "Bare-Metal, Energia & EAC Sandbox (Opt-in)",
                    body: "Tearing imediato no Workspace 10, mouse cru sem arrasto, perfis de energia (soberano-power-rs) e trilha opcional EAC Sandbox (conta isolada 0700 para Epic/Fortnite + DX12 + auto-exit).",
                },
            ],
            footer_note: "Na tela de login (Soberano Greeter), aperte Tab ou clique na faixa de modos para entrar direto na Sessão Console 0% Desktop — ou ative-a em 1 clique na Gaveta Sistema do Big Picture.",
        },
        actions: &[
            ActionButton {
                icon: "󰊗",
                label: "Abrir Big Picture",
                command: ActionCmd::OpenBigPicture,
                primary: true,
            },
            ActionButton {
                icon: "󱐋",
                label: "Perfis de Energia",
                command: ActionCmd::OpenPower,
                primary: false,
            },
            ActionButton {
                icon: "󰍛",
                label: "Menu de Hardware",
                command: ActionCmd::OpenHardware,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 7 — UPDATES, APPIMAGES & SOBERANO DOCTOR
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 7,
        nav_icon: "󰓦",
        nav_title: "Updates & Doctor",
        eyebrow: "07 / 09 · MANUTENÇÃO SEGURA & APPIMAGES",
        title: "Updates, AppImages & Soberano Doctor",
        subtitle: "Atualize Arch/CachyOS, AUR e o Soberano com segurança, integre e atualize AppImages em user-space e use o Doctor para autorreparo instantâneo.",
        beastie_asset: "07_doctor.webp",
        beastie_caption: "Updates, AppImages & Doctor",
        speech: "Tudo centralizado! O soberano-update protege suas configs, traz o Gestor Nativo de AppImages na aba ao lado com rollback automático e o Soberano Doctor corrige qualquer desvio!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰚰",
                    title: "Central de Updates (soberano-sysup-rs)",
                    body: "Atualiza pacotes Arch/CachyOS, AUR e o próprio Soberano com logs claros, backups automáticos, migrações seguras e reinício limpo dos serviços de usuário.",
                },
                InfoCard {
                    icon: "󰏗",
                    title: "Gestor Nativo de AppImages (Ctrl + 2)",
                    body: "100% user-space dentro do Soberano Update e no clique direito do Soberano Files: extrai ícone e .desktop sem executar o binário, registra em appimages.toml e atualiza via GitHub com rollback .prev.",
                },
                InfoCard {
                    icon: "󰳌",
                    title: "3 Perfis de Build & Soberano Doctor (--fix)",
                    body: "Escolha entre Pré-compilado, Híbrido Inteligente ou Compilação Nativa Total; o Doctor verifica PipeWire, systemd, permissões, symlinks e binários com autorreparo.",
                },
                InfoCard {
                    icon: "󰌿",
                    title: "Suas Configs Sempre Seguras",
                    body: "Arquivos user_*.lua, preferências em ~/.config/soberano/, AppImages integrados e temas baixados da Loja nunca são sobrescritos durante upgrades.",
                },
            ],
            footer_note: "No terminal: `soberano-update` atualiza o sistema, `soberano-sysup-rs --appimages` abre o gestor de AppImages e `soberano-doctor --fix` roda o autorreparo completo.",
        },
        actions: &[
            ActionButton {
                icon: "󰚰",
                label: "Abrir Central de Updates",
                command: ActionCmd::OpenSysup,
                primary: true,
            },
            ActionButton {
                icon: "󰏗",
                label: "Gestor de AppImages",
                command: ActionCmd::OpenAppImages,
                primary: false,
            },
            ActionButton {
                icon: "󰳌",
                label: "Rodar Soberano Doctor",
                command: ActionCmd::RunDoctorTerminal,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 8 — SOBRE & TRANSPARÊNCIA (DEV SOLO, TERCEIROS & FUTURO CNPJ)
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 8,
        nav_icon: "󰋼",
        nav_title: "Sobre & Aviso",
        eyebrow: "08 / 09 · TRANSPARÊNCIA E SOBRE O PROJETO",
        title: "Sobre o Projeto & Aviso Importante",
        subtitle: "Papo reto e transparente sobre como o Soberano é mantido hoje, responsabilidades sobre programas externos e o futuro do projeto.",
        beastie_asset: "09_transparency.webp",
        beastie_caption: "Transparência total com quem usa",
        speech: "Antes de finalizar, um recado sincero de quem cria o Soberano: o projeto ainda está no início, trabalho sozinho nele para ajudar a comunidade e estou sempre corrigindo e melhorando tudo!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰀄",
                    title: "Projeto Inicial · Dev Solo",
                    body: "O Soberano ainda é um projeto em estágio inicial, desenvolvido e mantido atualmente por uma única pessoa com o objetivo genuíno de ajudar quem usa Linux no dia a dia.",
                },
                InfoCard {
                    icon: "󰚰",
                    title: "Bugs Podem Ocorrer · Updates Contínuos",
                    body: "Por ser um ecossistema vivo em Arch/CachyOS, eventuais bugs podem acontecer. Sempre que possível, novas correções, melhorias e ajustes chegam continuamente via soberano-update.",
                },
                InfoCard {
                    icon: "󰀦",
                    title: "Sem Responsabilidade por Apps de Terceiros",
                    body: "O desenvolvedor não se responsabiliza por aplicativos, drivers, jogos, pacotes externos, itens do AUR ou serviços de terceiros instalados ou executados por você no sistema.",
                },
                InfoCard {
                    icon: "󰃖",
                    title: "Gratuito Pessoal · Futuro Corporativo (CNPJ)",
                    body: "O Soberano nasce gratuito para uso pessoal e comunidade. Eventualmente poderá existir uma versão paga dedicada exclusivamente a empresas (somente CNPJ), com recursos corporativos.",
                },
            ],
            footer_note: "Encontrou algum bug ou tem uma ideia legal? O feedback da comunidade ajuda demais um desenvolvedor solo a deixar o Soberano cada vez melhor.",
        },
        actions: &[
            ActionButton {
                icon: "󰖟",
                label: "Site Oficial & Comunidade",
                command: ActionCmd::OpenWebsite,
                primary: true,
            },
            ActionButton {
                icon: "󰚰",
                label: "Abrir Central de Updates",
                command: ActionCmd::OpenSysup,
                primary: false,
            },
        ],
    },
    // -------------------------------------------------------------------------
    // PAGE 9 — TUDO PRONTO
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 9,
        nav_icon: "󰄬",
        nav_title: "Tudo Pronto!",
        eyebrow: "09 / 09 · PRONTO PARA EXPLORAR",
        title: "Seu Soberano Está Pronto!",
        subtitle: "Você já conhece toda a arquitetura do sistema. Agora escolha por onde começar — e decida abaixo se quer rever esta apresentação ao ligar o PC.",
        beastie_asset: "08_ready.webp",
        beastie_caption: "Bom uso do seu Soberano!",
        speech: "Mandou bem! Se quiser que eu não apareça mais quando você ligar o computador, é só desmarcar a caixinha ali embaixo. Quando precisar rever o mapa, me chame pelo Soberano Menu!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰏘",
                    title: "1. Escolha seu Visual Favorito",
                    body: "Abra o Soberano Studio (Super + Ctrl + B), teste os 23 temas completos, explore a Loja GitHub e personalize cada ferramenta ao vivo.",
                },
                InfoCard {
                    icon: "󰊗",
                    title: "2. Experimente o Modo Console & Files",
                    body: "Teste o Big Picture (Super + Shift + B) no controle ou teclado, e use Super + E no Soberano Files para explorar ~/dotfiles e integrar AppImages em 1 clique.",
                },
                InfoCard {
                    icon: "󰖟",
                    title: "3. Documentação & Portal Oficial",
                    body: "Acesse ia-soberano-games.com.br para ver capturas, changelog completo, engenharia detalhada e novos temas publicados.",
                },
                InfoCard {
                    icon: "󰑓",
                    title: "4. Reabra Quando Quiser",
                    body: "Mesmo desativando na inicialização (zero RAM no boot), o Soberano Welcome continua disponível no Soberano Menu ou rodando `soberano-welcome`.",
                },
            ],
            footer_note: "Desmarque 'Mostrar esta apresentação ao ligar o PC' no rodapé para desativar o autostart imediatamente — a escolha é salva na hora.",
        },
        actions: &[
            ActionButton {
                icon: "󰏘",
                label: "Abrir Soberano Studio",
                command: ActionCmd::OpenStudio,
                primary: true,
            },
            ActionButton {
                icon: "󰊗",
                label: "Abrir Big Picture",
                command: ActionCmd::OpenBigPicture,
                primary: false,
            },
            ActionButton {
                icon: "󰉋",
                label: "Abrir Soberano Files",
                command: ActionCmd::OpenFilesHome,
                primary: false,
            },
            ActionButton {
                icon: "󰖟",
                label: "Visitar Site Oficial",
                command: ActionCmd::OpenWebsite,
                primary: false,
            },
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_contiguous_and_have_unique_assets() {
        assert_eq!(PAGES.len(), PAGE_COUNT);
        let mut assets = std::collections::HashSet::new();
        for (idx, p) in PAGES.iter().enumerate() {
            assert_eq!(p.id, idx + 1);
            assert!(!p.title.trim().is_empty());
            assert!(!p.speech.trim().is_empty());
            assert!(
                assets.insert(p.beastie_asset),
                "Duplicate beastie asset {}",
                p.beastie_asset
            );
        }
    }
}
