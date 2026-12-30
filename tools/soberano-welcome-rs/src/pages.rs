//! Structured 8-page presentation content for Soberano Welcome.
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
                    body: "Barra, lançador, gerenciador de arquivos, áudio, tela de bloqueio, captura e painel foram escritos em Rust compilado para a sua CPU — sem Electron e sem scripts lentos.",
                },
                InfoCard {
                    icon: "󰏘",
                    title: "Paleta Viva via Matugen",
                    body: "Troque apenas o papel de parede e toda a interface — janelas, barra, menu, lockscreen, cursores e shaders GLSL — reage automaticamente com zero cor fixa.",
                },
                InfoCard {
                    icon: "󰒓",
                    title: "Modular e Transparente",
                    body: "Toda a configuração vive organizada em ~/dotfiles e suas preferências pessoais ficam separadas em ~/.config/soberano/ para nunca se perderem em atualizações.",
                },
                InfoCard {
                    icon: "󰚩",
                    title: "Feito para Uso Real e Gaming",
                    body: "Compositor Hyprland em Lua modular com suporte a tearing imediato, mouse sem arrasto, GameMode, PipeWire nativo e autorreparo com Soberano Doctor.",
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
                    desc: "Código-fonte das 29 crates Rust (31 binários nativos) + build.sh (recompila otimizado com -C target-cpu=native).",
                },
                FolderNode {
                    depth: 1,
                    path: "scripts/",
                    badge: "BINÁRIOS",
                    desc: "Executáveis prontos (soberano-*-rs) e scripts de operação (soberano-update.sh, soberano-doctor.sh).",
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
                    desc: "Suas escolhas pessoais (welcome.conf, files.toml, features.conf e temas baixados da Loja). Updates nunca apagam.",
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
                    desc: "Symlinks diretos (soberano-theme, soberano-files, soberano-welcome, soberano-doctor) acessíveis em qualquer terminal.",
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
    // PAGE 3 — STUDIO & ECOSSISTEMA DE TEMAS
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 3,
        nav_icon: "󰏘",
        nav_title: "Studio & Temas",
        eyebrow: "03 / 09 · PERSONALIZAÇÃO TOTAL",
        title: "Soberano Studio & Temas",
        subtitle: "Um único centro visual (Super + Ctrl + B) capaz de abrir em tela cheia e transformar a silhueta inteira do desktop em um clique.",
        beastie_asset: "03_studio.webp",
        beastie_caption: "Paleta viva · Zero hex fixo",
        speech: "Aqui é onde a mágica acontece! Cada tema não troca só a cor — ele muda a geometria da barra, o estilo do menu, a tela de bloqueio, os sons, os cursores e até o shader da tela!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰔎",
                    title: "23 Temas Oficiais + Loja GitHub",
                    body: "Temas com silhuetas reais (Blueprint, Chronos, Portal, Origami, Glassmorphism, Baphomet, Biolum...) mais pacotes gratuitos direto da Loja online.",
                },
                InfoCard {
                    icon: "󰍜",
                    title: "26 Barras & 20 Arquiteturas de Menu",
                    body: "Alterne a barra principal (soberano-bar-rs) e o Soberano Menu (soberano-launcher-rs) entre layouts horizontais, laterais, docas, cápsulas e HUDs táticos.",
                },
                InfoCard {
                    icon: "󰌾",
                    title: "23 Telas de Bloqueio Únicas",
                    body: "Renderizadas em GPU (wgpu) pelo soberano-lock-rs: relógios orbitais, radares, obeliscos, abóbadas, faixas de vidro e cartões — todas com prévia fiel.",
                },
                InfoCard {
                    icon: "󰖯",
                    title: "+ Ferramentas · 120 Layouts + 9 Materiais",
                    body: "Cada uma das 12 Ferramentas Soberanas acompanha o Tema do Sistema por padrão ou recebe um dos seus 10 layouts próprios, 9 materiais e opacidade ao vivo.",
                },
            ],
            footer_note: "Todos os shaders GLSL ES 300 e superfícies GTK4 recalculam cores em tempo real quando você troca de wallpaper.",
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
                icon: "󰖯",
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
        nav_icon: "󰖯",
        nav_title: "Ferramentas",
        eyebrow: "04 / 09 · SUÍTE NATIVA EM RUST",
        title: "Ferramentas Soberanas",
        subtitle: "Substituímos utilitários pesados por ferramentas próprias integradas ao ecossistema — instantâneas, leves e compatíveis com seu tema de ícones e fontes.",
        beastie_asset: "04_tools.webp",
        beastie_caption: "Suíte modular construída do zero",
        speech: "Todas essas ferramentas foram feitas sob medida em Rust + GTK4! O Soberano Files já substitui o Nemo no Super + E e respeita automaticamente seus ícones e fontes.",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰉋",
                    title: "Soberano Files (Super + E)",
                    body: "Abas, painel duplo (F3), pré-visualização instantânea (Espaço), busca rápida, lixeira segura, ícones coloridos Freedesktop/GIO e 10 layouts.",
                },
                InfoCard {
                    icon: "󰀻",
                    title: "Soberano Menu (Super + D)",
                    body: "Lançador ultrarrápido com busca fuzzy, calculadora, histórico recente, 20 arquiteturas visuais e 11 materiais configuráveis no Studio.",
                },
                InfoCard {
                    icon: "󰕾",
                    title: "Soberano Audio (PipeWire)",
                    body: "Daemon headless de baixo consumo + interface gráfica com mesa de faders verticais, roteamento por aplicativo e troca rápida de saída/microfone.",
                },
                InfoCard {
                    icon: "󰄀",
                    title: "Wallpapers, Shot, Monitores & Sessão",
                    body: "Seletor de wallpapers estáticos/animados (Super + W), captura com editor vetorial (Print), seletor de Hz/monitores (Super + M) e menu de sessão (Super + X).",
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
                icon: "󰕾",
                label: "Abrir Soberano Audio",
                command: ActionCmd::OpenAudio,
                primary: false,
            },
            ActionButton {
                icon: "󰸉",
                label: "Galeria de Wallpapers",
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
        speech: "Dica rápida: um toque sozinho na tecla Super (Windows/Meta) já abre o Dashboard! E se esquecer algum comando, aperte Super + K para abrir a cola interativa.",
        body: PageBody::ShortcutsGrid {
            items: &[
                ShortcutItem { keys: "SUPER", name: "Dashboard Soberano", desc: "Toque isolado abre/fecha o painel de controle" },
                ShortcutItem { keys: "SUPER + D", name: "Soberano Menu", desc: "Abre programas, arquivos e comandos" },
                ShortcutItem { keys: "SUPER + E", name: "Soberano Files", desc: "Gerenciador de arquivos nativo" },
                ShortcutItem { keys: "SUPER + ENTER", name: "Terminal", desc: "Abre o terminal padrão na hora" },
                ShortcutItem { keys: "SUPER + CTRL + B", name: "Soberano Studio", desc: "Temas, Loja, barras, menus e bloqueio" },
                ShortcutItem { keys: "SUPER + W", name: "Wallpapers", desc: "Troca o fundo e recalcula toda a paleta" },
                ShortcutItem { keys: "SUPER + A", name: "Overview de Janelas", desc: "Miniaturas ao vivo e arrasto entre workspaces" },
                ShortcutItem { keys: "ALT + TAB", name: "Alternador Rápido", desc: "Alterna janelas com prévia ao vivo" },
                ShortcutItem { keys: "PRINT", name: "Soberano Shot", desc: "Captura de tela com editor vetorial e pin" },
                ShortcutItem { keys: "SUPER + X / L", name: "Sessão & Bloqueio", desc: "Menu de energia (X) ou bloquear tela em 60 FPS (L)" },
                ShortcutItem { keys: "SUPER + ALT + O", name: "Soberano Audio", desc: "Canais virtuais, apps e mixer PipeWire" },
                ShortcutItem { keys: "SUPER + K", name: "Guia de Atalhos", desc: "Lista pesquisável com todos os comandos" },
            ],
            footer_note: "Para fechar qualquer janela em foco use Super + Q; para trocar de área de trabalho use Super + 1 até 9 ou clique nos indicadores da barra.",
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
    // PAGE 6 — DESEMPENHO BARE-METAL & GAMING
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 6,
        nav_icon: "󰊗",
        nav_title: "Bare-Metal & Jogos",
        eyebrow: "06 / 09 · LATÊNCIA ZERO E HARDWARE",
        title: "Desempenho Bare-Metal & Gaming",
        subtitle: "Ajustado para entregar a resposta real do Linux em jogos competitivos e produtividade pesada sem sacrificar estabilidade em nenhuma máquina.",
        beastie_asset: "06_gaming.webp",
        beastie_caption: "Input lag mínimo · CPU nativa",
        speech: "Quer jogar no talo? O Hyprland já vem pronto para jogos em tela cheia com tearing imediato, mouse cru sem aceleração indesejada e perfis de energia a um clique!",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰍽",
                    title: "Input Lag Zero & Mouse Direto",
                    body: "Política de resposta imediata para janelas de jogo, curva de mouse plana sem arrasto e compositing leve para entregar cada frame sem fila extra.",
                },
                InfoCard {
                    icon: "󱐋",
                    title: "Perfis de Energia & Hardware",
                    body: "Alterne entre Economia, Balanceado e Desempenho pelo soberano-power-rs e ajuste coolers, monitores e dispositivos pelo menu de hardware.",
                },
                InfoCard {
                    icon: "󰓓",
                    title: "Soberano Steam (Opcional)",
                    body: "Cliente Steam nativo em Rust ultraleve com temas do sistema, download direto via CDN e integração ao Proton — ativável quando quiser sem pesar no boot.",
                },
                InfoCard {
                    icon: "󰘚",
                    title: "Compilação para Sua CPU",
                    body: "Usando build.sh ou o perfil de compilação local no atualizador, todas as ferramentas Rust são otimizadas com as instruções exatas do seu processador.",
                },
            ],
            footer_note: "Jogos abertos em tela cheia vão automaticamente para o Workspace 10 com sincronização dedicada e modo GameMode (Super + G).",
        },
        actions: &[
            ActionButton {
                icon: "󱐋",
                label: "Perfis de Energia",
                command: ActionCmd::OpenPower,
                primary: true,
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
    // PAGE 7 — ATUALIZAÇÕES & SOBERANO DOCTOR
    // -------------------------------------------------------------------------
    WelcomePage {
        id: 7,
        nav_icon: "󰓦",
        nav_title: "Updates & Doctor",
        eyebrow: "07 / 09 · MANUTENÇÃO SEGURA",
        title: "Atualizações & Soberano Doctor",
        subtitle: "Atualize o sistema e o desktop com segurança — com proteção automática às suas personalizações e ferramenta de diagnóstico com autorreparo.",
        beastie_asset: "07_doctor.webp",
        beastie_caption: "Check-up completo em segundos",
        speech: "Fique tranquilo na hora de atualizar! O soberano-update protege suas configs pessoais e, se algo sair do lugar no Arch/CachyOS, o Soberano Doctor encontra e corrige pra você.",
        body: PageBody::CardsGrid {
            columns: 2,
            cards: &[
                InfoCard {
                    icon: "󰚰",
                    title: "Central de Updates (soberano-sysup)",
                    body: "Atualiza pacotes Arch/CachyOS, AUR e o próprio Soberano com logs claros, backups automáticos e reinício seguro dos serviços de usuário.",
                },
                InfoCard {
                    icon: "󰒓",
                    title: "3 Perfis de Atualização",
                    body: "Escolha entre Pré-compilado (instantâneo), Híbrido Inteligente (recompila apenas o que mudou) ou Compilação Nativa Total sob medida para sua CPU.",
                },
                InfoCard {
                    icon: "󰳌",
                    title: "Soberano Doctor (--fix)",
                    body: "Inspeciona áudio PipeWire, serviços systemd, permissões, associações MIME, links em ~/.local/bin e compatibilidade de binários, corrigindo desvios automaticamente.",
                },
                InfoCard {
                    icon: "󰌿",
                    title: "Suas Configs Sempre Seguras",
                    body: "Arquivos user_*.lua, preferências em ~/.config/soberano/ e temas instalados da Loja nunca são sobrescritos durante upgrades.",
                },
            ],
            footer_note: "No terminal, basta digitar `soberano-update` para atualizar ou `soberano-doctor --fix` para rodar um diagnóstico completo.",
        },
        actions: &[
            ActionButton {
                icon: "󰚰",
                label: "Abrir Central de Updates",
                command: ActionCmd::OpenSysup,
                primary: true,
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
                    icon: "󰉋",
                    title: "2. Explore seus Arquivos e Pastas",
                    body: "Use Super + E para abrir o Soberano Files com painel duplo (F3), prévia rápida (Espaço) e acesso direto ao seu ~/dotfiles.",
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
