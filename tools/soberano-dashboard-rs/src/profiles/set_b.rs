use super::{
    canvas, col, colw, label, launchers, panel, row, stats, st, toggles, Band, ProfileSpec,
};
use crate::layouts::DashPlacement;
use crate::store_art::CanvasArt;

pub static PROFILES: &[&ProfileSpec] = &[&LOOSELEAF, &TEENAGE, &BROADSHEET, &CELADON, &ALPINE, &CITY17];

static LOOSELEAF: ProfileSpec = ProfileSpec {
    slug: "ruled-looseleaf",
    name: "Ruled Looseleaf",
    subtitle: "PAPEL PAUTADO • MARGEM E CHECKLIST",
    icon_file: "cm-theme-origami-symbolic.svg",
    placement: DashPlacement::TopCenter,
    min_width: 540,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.97)",
        "alpha(@window_fg_color, 0.30)",
        1,
        3,
        "alpha(@card_bg_color, 0.30)",
        "alpha(@window_fg_color, 0.16)",
        2,
        2,
        "'Noto Serif', 'Noto Sans', serif",
        "none",
    ),
    extra_css: "
        .dash-shell {
            box-shadow: 0 14px 34px rgba(0, 0, 0, 0.34);
            border-left: 4px solid alpha(@accent_color, 0.72);
        }
        .paper-sheet { border-bottom: 1px solid alpha(@window_fg_color, 0.24); }
        .paper-card { background-color: alpha(@window_bg_color, 0.40); border-style: dashed; }
        .paper-card .dash-sec-label { color: alpha(@accent_color, 0.92); letter-spacing: 0.8px; }
    ",
    root: &[
        panel(
            "paper-sheet",
            &[row(
                &[
                    col(
                        &[
                            Band::Header,
                            canvas(CanvasArt::LooseleafMargin, 300, 108),
                        ],
                        8,
                    ),
                    colw(150, &[stats(2)], 0),
                ],
                10,
            )],
            8,
        ),
        row(
            &[
                panel("paper-card", &[launchers(2, "TAREFAS")], 8),
                panel("paper-card", &[toggles(2, "NOTAS")], 8),
                panel(
                    "paper-card",
                    &[Band::Av, Band::PowerGrid { cols: 2 }],
                    8,
                ),
            ],
            8,
        ),
    ],
};

static TEENAGE: ProfileSpec = ProfileSpec {
    slug: "teenage-field",
    name: "Teenage Field",
    subtitle: "OP-1 // OSCILOSCÓPIO & STEP SEQUENCER",
    icon_file: "cm-theme-aurora-symbolic.svg",
    placement: DashPlacement::BottomCenter,
    min_width: 620,
    spacing: 10,
    bare: false,
    audio_reactive: true,
    style: st(
        "alpha(@window_bg_color, 0.93)",
        "alpha(@accent_color, 0.52)",
        1,
        16,
        "alpha(@card_bg_color, 0.62)",
        "alpha(@accent_color, 0.26)",
        14,
        12,
        "'JetBrainsMono Nerd Font', 'Noto Sans', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.12) 0%, transparent 34%, alpha(@accent_color, 0.06) 100%);
            box-shadow: 0 20px 46px rgba(0, 0, 0, 0.50), inset 0 1px 0 alpha(white, 0.20);
        }
        .op-keys {
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.07), transparent);
            border-bottom: 2px solid alpha(@accent_color, 0.55);
        }
        .op-screen {
            border: 2px solid alpha(@accent_color, 0.62);
            background-color: alpha(@window_bg_color, 0.72);
        }
        .op-screen .dash-header { border-bottom: 1px dashed alpha(@accent_color, 0.35); }
        .op-keys .dash-sec-label { color: alpha(@accent_color, 0.88); }
        .op-keys .dash-card { background-color: alpha(@window_bg_color, 0.34); }
    ",
    root: &[row(
        &[
            colw(
                192,
                &[panel(
                    "op-keys",
                    &[Band::Header, stats(2), Band::PowerCol],
                    8,
                )],
                0,
            ),
            col(
                &[
                    panel("op-screen", &[canvas(CanvasArt::Op1Scope, 400, 104)], 6),
                    panel("op-keys", &[toggles(4, "PADS")], 8),
                    row(
                        &[
                            panel("op-keys", &[launchers(3, "TECLAS")], 8),
                            panel("op-keys", &[Band::Av], 8),
                        ],
                        8,
                    ),
                ],
                8,
            ),
        ],
        10,
    )],
};

static BROADSHEET: ProfileSpec = ProfileSpec {
    slug: "eink-broadsheet",
    name: "E-Ink Broadsheet",
    subtitle: "JORNAL DE PAPEL ELETRÔNICO • MANCHETE AO VIVO",
    icon_file: "cm-theme-swiss-symbolic.svg",
    placement: DashPlacement::TopLeft,
    min_width: 600,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.98)",
        "alpha(@window_fg_color, 0.55)",
        1,
        0,
        "alpha(@window_bg_color, 0.65)",
        "alpha(@window_fg_color, 0.24)",
        0,
        0,
        "'Noto Serif', 'Noto Sans', serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 4px solid @window_fg_color;
            border-bottom: 4px double alpha(@window_fg_color, 0.75);
            box-shadow: 0 12px 30px rgba(0, 0, 0, 0.30);
        }
        .broadsheet { border-bottom: 2px solid alpha(@window_fg_color, 0.70); }
        .broadsheet .dash-header { border-bottom: 1px solid alpha(@window_fg_color, 0.50); }
        .broadsheet-col {
            border-left: 1px solid alpha(@window_fg_color, 0.26);
            background-color: transparent;
        }
        .broadsheet-col .dash-sec-label { color: alpha(@window_fg_color, 0.85); letter-spacing: 1px; }
        .broadsheet .dash-theme-pill {
            background-color: transparent;
            border-radius: 0px;
            border-color: @window_fg_color;
            color: @window_fg_color;
        }
    ",
    root: &[
        panel(
            "broadsheet",
            &[Band::Header, canvas(CanvasArt::BroadsheetFolio, 566, 112)],
            8,
        ),
        row(
            &[
                panel("broadsheet-col", &[launchers(2, "MANCHETES")], 8),
                panel("broadsheet-col", &[toggles(2, "COLUNAS")], 8),
                colw(
                    196,
                    &[panel(
                        "broadsheet-col",
                        &[stats(2), Band::PowerGrid { cols: 2 }],
                        8,
                    )],
                    0,
                ),
            ],
            8,
        ),
        panel("broadsheet-col", &[Band::Av], 6),
    ],
};

static CELADON: ProfileSpec = ProfileSpec {
    slug: "celadon-porcelain",
    name: "Celadon Porcelain",
    subtitle: "PORCELANA CELADONA • SELO DE FORNO",
    icon_file: "cm-theme-zen-symbolic.svg",
    placement: DashPlacement::BottomRight,
    min_width: 500,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.90)",
        "alpha(@accent_color, 0.36)",
        1,
        26,
        "alpha(@card_bg_color, 0.44)",
        "alpha(@window_fg_color, 0.12)",
        20,
        16,
        "'Noto Sans', 'Noto Sans CJK JP', sans-serif",
        "none",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 20% 15%, alpha(@accent_color, 0.16), transparent 55%);
            box-shadow: 0 22px 50px rgba(0, 0, 0, 0.48), inset 0 1px 0 alpha(white, 0.35);
        }
        .celadon-bowl {
            border-radius: 30px 12px 26px 14px;
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 68%);
        }
        .celadon-dish { border-radius: 12px 26px 14px 30px; }
        .celadon-dish .dash-sec-label { color: alpha(@accent_color, 0.88); }
        .dash-theme-pill { border-radius: 18px; }
    ",
    root: &[
        row(
            &[
                colw(
                    262,
                    &[panel(
                        "celadon-bowl",
                        &[Band::Header, canvas(CanvasArt::CeladonSeal, 236, 122)],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "celadon-dish",
                        &[stats(2), Band::Rule, launchers(2, "PEÇAS")],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("celadon-dish", &[toggles(2, "ESMALTE")], 8),
                panel("celadon-dish", &[Band::Av, Band::PowerGrid { cols: 3 }], 8),
            ],
            8,
        ),
    ],
};

static ALPINE: ProfileSpec = ProfileSpec {
    slug: "alpine-sunlit",
    name: "Alpine Sunlit",
    subtitle: "CARTA SUÍÇA • BÚSSOLA E CUME 2 084 M",
    icon_file: "cm-theme-archipelago-symbolic.svg",
    placement: DashPlacement::LeftCenter,
    min_width: 560,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.96)",
        "alpha(@window_fg_color, 0.38)",
        1,
        0,
        "alpha(@card_bg_color, 0.44)",
        "alpha(@window_fg_color, 0.18)",
        0,
        0,
        "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell { border-left: 5px solid @accent_color; }
        .alpine-poster {
            border-top: 3px solid @accent_color;
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.12), transparent 45%);
        }
        .alpine-poster .dash-title { font-weight: 900; letter-spacing: 0.4px; }
        .alpine-strip {
            border-top: 1px solid alpha(@window_fg_color, 0.30);
            border-bottom: 1px solid alpha(@window_fg_color, 0.30);
            background-color: transparent;
        }
        .alpine-mark { color: alpha(@window_fg_color, 0.72); }
    ",
    root: &[
        row(
            &[
                colw(
                    244,
                    &[panel(
                        "alpine-poster",
                        &[
                            Band::Header,
                            canvas(CanvasArt::AlpineCompass, 220, 128),
                            stats(2),
                        ],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "alpine-poster",
                        &[
                            launchers(2, "ROTAS"),
                            Band::Rule,
                            toggles(2, "CABINES"),
                            Band::Av,
                        ],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        panel(
            "alpine-strip",
            &[row(&[Band::PowerRow, label("EIGER // 2 084 M", "alpine-mark")], 8)],
            6,
        ),
    ],
};

static CITY17: ProfileSpec = ProfileSpec {
    slug: "city17-combine",
    name: "City 17 Citadel",
    subtitle: "CIDADELA COMBINE • PROTOCOLO CIVIL",
    icon_file: "cm-theme-stealth-symbolic.svg",
    placement: DashPlacement::LeftCenter,
    min_width: 540,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.96)",
        "alpha(@accent_color, 0.62)",
        2,
        0,
        "alpha(@card_bg_color, 0.64)",
        "alpha(@accent_color, 0.28)",
        0,
        0,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 8px solid alpha(@accent_color, 0.85);
            box-shadow: 0 16px 38px rgba(0, 0, 0, 0.52);
        }
        .c17-banner {
            border-bottom: 2px solid alpha(@accent_color, 0.70);
            background-color: alpha(@window_bg_color, 0.55);
        }
        .c17-block { border-left: 3px solid alpha(@accent_color, 0.75); }
        .c17-block .dash-sec-label { color: @accent_color; letter-spacing: 0.8px; }
        .c17-block .dash-card { background-color: alpha(@window_bg_color, 0.40); }
    ",
    root: &[
        panel(
            "c17-banner",
            &[Band::Header, canvas(CanvasArt::CombineCitadel, 506, 106)],
            8,
        ),
        row(
            &[
                panel("c17-block", &[launchers(2, "DIRETIVAS")], 8),
                panel("c17-block", &[toggles(2, "SETORES")], 8),
                panel(
                    "c17-block",
                    &[stats(2), Band::PowerGrid { cols: 2 }],
                    8,
                ),
            ],
            8,
        ),
        panel("c17-block", &[Band::Av], 6),
    ],
};
