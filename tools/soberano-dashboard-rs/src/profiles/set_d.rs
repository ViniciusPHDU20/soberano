use super::{
    canvas, col, colw, launchers, panel, row, stats, st, toggles, Band, ProfileSpec,
};
use crate::layouts::DashPlacement;
use crate::store_art::CanvasArt;

pub static PROFILES: &[&ProfileSpec] = &[&CYANOTYPE, &VFD, &ASTROLABE, &PHOSPHOR, &TERRACOTTA, &ARCTIC, &SERAPHIM];

static CYANOTYPE: ProfileSpec = ProfileSpec {
    slug: "cyanotype-cad-pro",
    name: "Cyanotype CAD Pro",
    subtitle: "PRANCHA TÉCNICA • BLOCO ISOMÉTRICO COTADO",
    icon_file: "cm-theme-blueprint-symbolic.svg",
    placement: DashPlacement::BottomLeft,
    min_width: 600,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.95)",
        "alpha(@accent_color, 0.80)",
        2,
        0,
        "alpha(@card_bg_color, 0.48)",
        "alpha(@accent_color, 0.36)",
        0,
        0,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            outline: 1px solid alpha(@accent_color, 0.40);
            outline-offset: -6px;
            box-shadow: 0 16px 38px rgba(0, 0, 0, 0.50);
        }
        .cad-sheet {
            border: 1px solid alpha(@accent_color, 0.42);
            border-left: 3px solid alpha(@accent_color, 0.86);
            background-color: alpha(@card_bg_color, 0.42);
        }
        .cad-sheet .dash-header { border-bottom-style: dashed; }
        .cad-sheet .dash-sec-label { color: @accent_color; }
        .cad-sheet .dash-mini-stat { background-color: transparent; border-style: dashed; }
    ",
    root: &[
        panel(
            "cad-sheet",
            &[Band::Header, canvas(CanvasArt::CadBlueprint, 548, 122)],
            8,
        ),
        row(
            &[
                panel("cad-sheet", &[launchers(3, "PEÇAS")], 8),
                panel(
                    "cad-sheet",
                    &[toggles(2, "CAMADAS"), Band::PowerGrid { cols: 2 }],
                    8,
                ),
            ],
            8,
        ),
        row(
            &[
                panel("cad-sheet", &[Band::StatsRow], 6),
                panel("cad-sheet", &[Band::Av], 6),
            ],
            8,
        ),
    ],
};

static VFD: ProfileSpec = ProfileSpec {
    slug: "amber-vfd-rack",
    name: "Amber VFD Rack",
    subtitle: "RACK DE VFD ÂMBAR • ESPECTRO DE 16 CÉLULAS",
    icon_file: "cm-theme-retro-symbolic.svg",
    placement: DashPlacement::LeftCenter,
    min_width: 590,
    spacing: 8,
    bare: false,
    audio_reactive: true,
    style: st(
        "alpha(@window_bg_color, 0.96)",
        "alpha(@accent_color, 0.72)",
        2,
        2,
        "alpha(@card_bg_color, 0.62)",
        "alpha(@accent_color, 0.32)",
        2,
        2,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 3px solid @accent_color;
            border-bottom: 3px solid alpha(@accent_color, 0.72);
            box-shadow: inset 0 0 24px alpha(@accent_color, 0.10), 0 18px 42px rgba(0, 0, 0, 0.52);
        }
        .vfd-rail {
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.14), transparent 40%);
            border-right: 2px solid alpha(@accent_color, 0.55);
        }
        .vfd-unit { border-bottom: 1px solid alpha(@accent_color, 0.32); }
        .vfd-unit .dash-sec-label { color: @accent_color; }
        .vfd-rail .dash-stat-val { font-size: 11px; }
    ",
    root: &[row(
        &[
            colw(
                176,
                &[panel("vfd-rail", &[stats(2), Band::PowerCol], 8)],
                0,
            ),
            col(
                &[
                    panel(
                        "vfd-unit",
                        &[Band::Header, canvas(CanvasArt::VfdRack, 390, 110)],
                        8,
                    ),
                    panel(
                        "vfd-unit",
                        &[launchers(3, "ENTRADAS"), Band::Rule, toggles(3, "BANCOS")],
                        8,
                    ),
                    panel("vfd-unit", &[Band::Av], 6),
                ],
                8,
            ),
        ],
        10,
    )],
};

static ASTROLABE: ProfileSpec = ProfileSpec {
    slug: "copper-astrolabe",
    name: "Copper Astrolabe",
    subtitle: "ASTROLÁBIO DE COBRE • RÉGUA E LIMBOS",
    icon_file: "cm-theme-chronos-symbolic.svg",
    placement: DashPlacement::TopCenter,
    min_width: 540,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.94)",
        "alpha(@accent_color, 0.62)",
        2,
        18,
        "alpha(@card_bg_color, 0.58)",
        "alpha(@accent_color, 0.30)",
        12,
        10,
        "'Noto Serif', 'JetBrainsMono Nerd Font', serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 24% 24%, alpha(@accent_color, 0.18), transparent 58%);
            outline: 1px solid alpha(@accent_color, 0.34);
            outline-offset: -5px;
            box-shadow: 0 22px 50px rgba(0, 0, 0, 0.50);
        }
        .astrolabe-dial {
            border-top: 3px solid @accent_color;
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 60%);
        }
        .astrolabe-plate { border-top: 1px solid alpha(@accent_color, 0.45); }
        .astrolabe-plate .dash-sec-label { color: alpha(@accent_color, 0.90); }
        .dash-theme-pill { border-radius: 12px; }
    ",
    root: &[
        row(
            &[
                colw(
                    280,
                    &[panel(
                        "astrolabe-dial",
                        &[Band::Header, canvas(CanvasArt::CopperAstrolabe, 252, 130)],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "astrolabe-plate",
                        &[stats(2), Band::Rule, launchers(2, "GRAUS")],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("astrolabe-plate", &[toggles(2, "LIMBOS")], 6),
                panel(
                    "astrolabe-plate",
                    &[Band::Av, Band::PowerGrid { cols: 3 }],
                    8,
                ),
            ],
            8,
        ),
    ],
};

static PHOSPHOR: ProfileSpec = ProfileSpec {
    slug: "phosphor-matrix",
    name: "Phosphor P39 Matrix",
    subtitle: "CRT FÓSFORO P39 • CHUVA DE GLIFOS",
    icon_file: "cm-theme-retro-symbolic.svg",
    placement: DashPlacement::BottomRight,
    min_width: 580,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.97)",
        "alpha(@accent_color, 0.72)",
        2,
        0,
        "alpha(@card_bg_color, 0.56)",
        "alpha(@accent_color, 0.32)",
        0,
        0,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: repeating-linear-gradient(180deg, alpha(@accent_color, 0.05) 0px, alpha(@accent_color, 0.05) 1px, transparent 1px, transparent 4px);
            outline: 1px solid alpha(@accent_color, 0.36);
            outline-offset: -4px;
            box-shadow: 0 18px 44px rgba(0, 0, 0, 0.56), inset 0 0 26px alpha(@accent_color, 0.10);
        }
        .crt-bezel {
            border: 1px solid alpha(@accent_color, 0.34);
            border-left: 3px solid alpha(@accent_color, 0.86);
            background-color: alpha(@window_bg_color, 0.42);
        }
        .crt-bezel .dash-sec-label { color: @accent_color; }
        .crt-bezel .dash-mini-stat { background-color: transparent; border-style: dashed; }
    ",
    root: &[
        panel(
            "crt-bezel",
            &[
                Band::Header,
                canvas(CanvasArt::PhosphorMatrix, 528, 120),
                Band::StatsRow,
            ],
            8,
        ),
        row(
            &[
                panel("crt-bezel", &[launchers(3, "> ATALHOS")], 8),
                panel("crt-bezel", &[toggles(2, "> MODO"), Band::PowerRow], 8),
            ],
            8,
        ),
        panel("crt-bezel", &[Band::Av], 6),
    ],
};

static TERRACOTTA: ProfileSpec = ProfileSpec {
    slug: "terracotta-clay",
    name: "Terracotta Clay",
    subtitle: "RELÓGIO DE SOL • ESTRATOS DE BARRO",
    icon_file: "cm-theme-origami-symbolic.svg",
    placement: DashPlacement::TopLeft,
    min_width: 540,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.91)",
        "alpha(@accent_color, 0.40)",
        1,
        24,
        "alpha(@card_bg_color, 0.48)",
        "alpha(@window_fg_color, 0.12)",
        18,
        16,
        "'Noto Sans', 'Noto Serif', sans-serif",
        "none",
    ),
    extra_css: "
        .dash-shell {
            background-image: repeating-linear-gradient(180deg, alpha(@accent_color, 0.06) 0px, alpha(@accent_color, 0.06) 2px, transparent 2px, transparent 9px), radial-gradient(circle at 80% 20%, alpha(@accent_color, 0.18), transparent 56%);
            box-shadow: 0 22px 48px rgba(0, 0, 0, 0.46), inset 0 1px 0 alpha(white, 0.28);
        }
        .clay-tile {
            border-radius: 22px 10px 20px 12px;
            background-image: linear-gradient(155deg, alpha(@accent_color, 0.12), transparent 66%);
        }
        .clay-sundial { border-radius: 10px 22px 12px 20px; }
        .clay-tile .dash-sec-label { color: alpha(@accent_color, 0.88); }
        .dash-theme-pill { border-radius: 18px; }
    ",
    root: &[
        row(
            &[
                colw(
                    234,
                    &[panel(
                        "clay-tile",
                        &[Band::Header, launchers(2, "OFÍCIOS")],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "clay-sundial",
                        &[canvas(CanvasArt::TerracottaSundial, 270, 120), Band::StatsRow],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("clay-tile", &[toggles(2, "BARRO")], 6),
                panel("clay-tile", &[Band::Av, Band::PowerGrid { cols: 3 }], 8),
            ],
            8,
        ),
    ],
};

static ARCTIC: ProfileSpec = ProfileSpec {
    slug: "arctic-sonar",
    name: "Arctic Hydrophone",
    subtitle: "SONAR ÁRTICO • HIDROFONE E BLOCOS DE GELO",
    icon_file: "cm-theme-sonar-symbolic.svg",
    placement: DashPlacement::RightCenter,
    min_width: 560,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.88)",
        "alpha(#ffffff, 0.30)",
        1,
        20,
        "alpha(@card_bg_color, 0.48)",
        "alpha(#ffffff, 0.18)",
        16,
        14,
        "'JetBrainsMono Nerd Font', 'Noto Sans', sans-serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: linear-gradient(155deg, alpha(#ffffff, 0.10) 0%, transparent 38%, alpha(@accent_color, 0.12) 100%);
            box-shadow: 0 22px 50px rgba(0, 0, 0, 0.46), inset 0 1px 0 alpha(white, 0.34);
        }
        .sonar-ice {
            border-radius: 18px 8px 18px 8px;
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 64%);
            border-top-color: alpha(white, 0.35);
        }
        .sonar-ice .dash-sec-label { color: alpha(@accent_color, 0.90); }
        .sonar-ice .dash-mini-stat {
            background-color: alpha(@window_bg_color, 0.30);
            border-color: alpha(white, 0.16);
        }
    ",
    root: &[
        row(
            &[
                colw(
                    280,
                    &[panel(
                        "sonar-ice",
                        &[Band::Header, canvas(CanvasArt::ArcticSonar, 252, 128)],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "sonar-ice",
                        &[launchers(2, "PIQUES"), Band::Rule, toggles(2, "CANAIS")],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("sonar-ice", &[Band::StatsRow], 6),
                panel(
                    "sonar-ice",
                    &[Band::Av, Band::PowerGrid { cols: 3 }],
                    8,
                ),
            ],
            8,
        ),
    ],
};

static SERAPHIM: ProfileSpec = ProfileSpec {
    slug: "seraphim-ophanim",
    name: "Seraphim Ophanim",
    subtitle: "CORO CELESTIAL • ANÉIS OLHOS-DE-FOGO & SEIS ASAS",
    icon_file: "cm-theme-chronos-symbolic.svg",
    placement: DashPlacement::TopCenter,
    min_width: 576,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.92)",
        "alpha(@accent_color, 0.72)",
        2,
        14,
        "alpha(@card_bg_color, 0.48)",
        "alpha(@accent_color, 0.36)",
        10,
        10,
        "'Libertinus Serif', 'Noto Serif', serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 50% 14%, alpha(@accent_color, 0.22), transparent 58%), linear-gradient(180deg, alpha(@accent_color, 0.08) 0%, transparent 40%, alpha(@accent_color, 0.08) 100%);
            outline: 1px solid alpha(@accent_color, 0.34);
            outline-offset: -6px;
            box-shadow: 0 24px 56px rgba(0, 0, 0, 0.62), inset 0 1px 0 alpha(@accent_color, 0.36);
        }
        .seraph-sanctum {
            border-radius: 12px;
            border-top: 2px solid alpha(@accent_color, 0.82);
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.12), transparent 52%);
        }
        .seraph-wing-l {
            border-radius: 4px 16px 4px 16px;
            border-left: 2px solid alpha(@accent_color, 0.72);
        }
        .seraph-wing-r {
            border-radius: 16px 4px 16px 4px;
            border-right: 2px solid alpha(@accent_color, 0.72);
        }
        .seraph-sanctum .dash-sec-label,
        .seraph-wing-l .dash-sec-label,
        .seraph-wing-r .dash-sec-label {
            color: @accent_color;
            letter-spacing: 1.4px;
        }
        .seraph-sanctum .dash-mini-stat {
            border-color: alpha(@accent_color, 0.36);
            background-color: alpha(@window_bg_color, 0.40);
        }
    ",
    root: &[
        panel(
            "seraph-sanctum",
            &[
                Band::Header,
                canvas(CanvasArt::OphanimChoir, 536, 126),
                Band::StatsRow,
            ],
            8,
        ),
        row(
            &[
                panel("seraph-wing-l", &[launchers(2, "SANTUÁRIO")], 8),
                panel("seraph-wing-r", &[toggles(2, "VIGÍLIA")], 8),
            ],
            10,
        ),
        panel("seraph-sanctum", &[Band::AvWide, Band::PowerRow], 8),
    ],
};
