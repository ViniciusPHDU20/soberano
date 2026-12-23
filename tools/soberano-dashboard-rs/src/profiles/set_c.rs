use super::{
    canvas, col, colw, launchers, panel, row, stats, st, toggles, Band, ProfileSpec,
};
use crate::layouts::DashPlacement;
use crate::store_art::CanvasArt;

pub static PROFILES: &[&ProfileSpec] = &[&APERTURE, &HEV, &COUNTER_STRIKE, &DOTA, &MANNCO, &CASSETTE];

static APERTURE: ProfileSpec = ProfileSpec {
    slug: "aperture-overgrown",
    name: "Aperture Overgrown",
    subtitle: "ÍRIS DE CÂMERA • VIDEIRAS TOMANDO A LENTE",
    icon_file: "cm-theme-biolum-symbolic.svg",
    placement: DashPlacement::TopRight,
    min_width: 560,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.90)",
        "alpha(@accent_color, 0.42)",
        1,
        24,
        "alpha(@card_bg_color, 0.48)",
        "alpha(@window_fg_color, 0.12)",
        18,
        16,
        "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
        "none",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 18% 82%, alpha(@accent_color, 0.20), transparent 56%);
            box-shadow: 0 22px 48px rgba(0, 0, 0, 0.46), inset 0 1px 0 alpha(white, 0.26);
        }
        .aperture-lens {
            border-radius: 28px 14px 28px 14px;
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 64%);
        }
        .aperture-ivy { border-radius: 14px 28px 14px 28px; }
        .aperture-ivy .dash-sec-label { color: alpha(@accent_color, 0.88); }
        .aperture-ivy .dash-mini-stat { background-color: alpha(@window_bg_color, 0.32); }
        .dash-theme-pill { border-radius: 18px; }
    ",
    root: &[
        row(
            &[
                colw(
                    280,
                    &[panel(
                        "aperture-lens",
                        &[Band::Header, canvas(CanvasArt::ApertureIris, 252, 128)],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "aperture-ivy",
                        &[launchers(2, "RAMOS"), Band::Rule, toggles(2, "FILTROS")],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("aperture-ivy", &[Band::StatsRow], 6),
                panel(
                    "aperture-ivy",
                    &[Band::Av, Band::PowerGrid { cols: 3 }],
                    8,
                ),
            ],
            8,
        ),
    ],
};

static HEV: ProfileSpec = ProfileSpec {
    slug: "black-mesa-hev",
    name: "Black Mesa HEV",
    subtitle: "TRAJE HEV MK-IV • SAÚDE E ARMADURA",
    icon_file: "cm-theme-eclipse-symbolic.svg",
    placement: DashPlacement::RightCenter,
    min_width: 560,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.95)",
        "alpha(@accent_color, 0.66)",
        2,
        2,
        "alpha(@card_bg_color, 0.58)",
        "alpha(@accent_color, 0.30)",
        2,
        2,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: repeating-linear-gradient(-45deg, alpha(@accent_color, 0.04) 0px, alpha(@accent_color, 0.04) 5px, transparent 5px, transparent 12px);
            border-top: 4px solid @accent_color;
            outline: 1px solid alpha(@accent_color, 0.30);
            outline-offset: 2px;
        }
        .hev-frame { border-left: 3px solid alpha(@accent_color, 0.80); }
        .hev-frame .dash-sec-label { color: @accent_color; }
        .hev-frame .dash-mini-stat {
            background-color: alpha(@accent_color, 0.08);
            border-color: alpha(@accent_color, 0.30);
        }
    ",
    root: &[
        panel(
            "hev-frame",
            &[
                Band::Header,
                canvas(CanvasArt::HevWings, 508, 112),
                Band::StatsRow,
            ],
            8,
        ),
        row(
            &[
                panel("hev-frame", &[launchers(3, "EQUIPAMENTO")], 8),
                panel(
                    "hev-frame",
                    &[toggles(2, "TRAJES"), Band::PowerRow],
                    8,
                ),
            ],
            8,
        ),
        panel("hev-frame", &[Band::Av], 6),
    ],
};

static COUNTER_STRIKE: ProfileSpec = ProfileSpec {
    slug: "counter-strike-tactical",
    name: "Counter-Strike Tactical",
    subtitle: "CONSOLE TÁTICO • MIRA E UTILITÁRIOS",
    icon_file: "cm-theme-rog-symbolic.svg",
    placement: DashPlacement::BottomCenter,
    min_width: 580,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.95)",
        "alpha(@accent_color, 0.58)",
        2,
        2,
        "alpha(@card_bg_color, 0.64)",
        "alpha(@accent_color, 0.30)",
        2,
        2,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 3px solid @accent_color;
            border-bottom: 2px solid alpha(@accent_color, 0.68);
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.10), transparent 30%);
        }
        .cs-hud {
            border: 1px solid alpha(@accent_color, 0.34);
            border-left: 3px solid alpha(@accent_color, 0.86);
        }
        .cs-hud .dash-sec-label { color: @accent_color; }
        .dash-theme-pill { border-radius: 2px; }
    ",
    root: &[
        panel(
            "cs-hud",
            &[Band::Header, canvas(CanvasArt::CsReticle, 526, 108)],
            8,
        ),
        row(
            &[
                panel("cs-hud", &[launchers(3, "LOADOUT")], 8),
                panel(
                    "cs-hud",
                    &[toggles(2, "UTILITÁRIOS"), Band::PowerRow],
                    8,
                ),
            ],
            8,
        ),
        row(
            &[
                panel("cs-hud", &[Band::StatsRow], 6),
                panel("cs-hud", &[Band::Av], 6),
            ],
            8,
        ),
    ],
};

static DOTA: ProfileSpec = ProfileSpec {
    slug: "dota-ancients",
    name: "Dota Ancients",
    subtitle: "RADIANT × DIRE • TRÍPTICO DO RIO",
    icon_file: "cm-theme-baphomet-symbolic.svg",
    placement: DashPlacement::TopCenter,
    min_width: 580,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.93)",
        "alpha(@accent_color, 0.50)",
        1,
        16,
        "alpha(@card_bg_color, 0.52)",
        "alpha(@accent_color, 0.26)",
        12,
        10,
        "'Noto Serif', 'JetBrainsMono Nerd Font', serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 12% 20%, alpha(@accent_color, 0.16), transparent 46%), radial-gradient(circle at 88% 20%, alpha(@window_fg_color, 0.10), transparent 46%);
            box-shadow: 0 20px 46px rgba(0, 0, 0, 0.50);
        }
        .dota-banner {
            border-top: 3px solid @accent_color;
            border-bottom: 1px solid alpha(@window_fg_color, 0.18);
        }
        .dota-radiant {
            border-top: 3px solid @accent_color;
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 62%);
        }
        .dota-river {
            border-top: 2px solid alpha(@window_fg_color, 0.42);
            background-color: alpha(@window_bg_color, 0.55);
        }
        .dota-dire {
            border-top: 3px solid alpha(@window_fg_color, 0.58);
            background-image: linear-gradient(200deg, alpha(@window_fg_color, 0.12), transparent 62%);
        }
    ",
    root: &[
        panel(
            "dota-banner",
            &[Band::Header, canvas(CanvasArt::AncientsOrb, 548, 114)],
            8,
        ),
        row(
            &[
                panel("dota-radiant", &[launchers(2, "RADIANT")], 8),
                panel("dota-river", &[toggles(2, "RIO"), stats(2)], 8),
                panel(
                    "dota-dire",
                    &[Band::Av, Band::PowerGrid { cols: 2 }],
                    8,
                ),
            ],
            10,
        ),
    ],
};

static MANNCO: ProfileSpec = ProfileSpec {
    slug: "mannco-tf2",
    name: "Mann Co. TF2",
    subtitle: "MANÔMETRO DE PRESSÃO • FÁBRICA CONFIÁVEL",
    icon_file: "cm-theme-blueprint-symbolic.svg",
    placement: DashPlacement::BottomRight,
    min_width: 560,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.94)",
        "alpha(@accent_color, 0.52)",
        1,
        10,
        "alpha(@card_bg_color, 0.60)",
        "alpha(@window_fg_color, 0.16)",
        6,
        6,
        "'Noto Sans', 'JetBrainsMono Nerd Font', sans-serif",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 6px solid alpha(@accent_color, 0.82);
            background-image: linear-gradient(180deg, alpha(@window_fg_color, 0.06), transparent 30%);
            box-shadow: 0 18px 42px rgba(0, 0, 0, 0.50), inset 0 1px 0 alpha(white, 0.18);
        }
        .mannco-crate {
            border: 1px solid alpha(@window_fg_color, 0.20);
            border-left: 3px solid alpha(@accent_color, 0.72);
        }
        .mannco-crate .dash-sec-label { color: alpha(@accent_color, 0.90); }
    ",
    root: &[
        panel(
            "mannco-crate",
            &[Band::Header, canvas(CanvasArt::ManncoGauge, 528, 112)],
            8,
        ),
        row(
            &[
                panel("mannco-crate", &[launchers(2, "FERRAMENTAS")], 8),
                panel(
                    "mannco-crate",
                    &[toggles(2, "CHAPÉUS"), Band::PowerGrid { cols: 2 }],
                    8,
                ),
                panel("mannco-crate", &[stats(2), Band::Av], 8),
            ],
            8,
        ),
    ],
};

static CASSETTE: ProfileSpec = ProfileSpec {
    slug: "cassette-80s",
    name: "Cassette Deck 80s",
    subtitle: "DECK DE FITAS • REELS E VU AO VIVO",
    icon_file: "cm-theme-tape-symbolic.svg",
    placement: DashPlacement::RightCenter,
    min_width: 600,
    spacing: 10,
    bare: false,
    audio_reactive: true,
    style: st(
        "alpha(@window_bg_color, 0.94)",
        "alpha(@accent_color, 0.62)",
        2,
        12,
        "alpha(@card_bg_color, 0.62)",
        "alpha(@accent_color, 0.30)",
        8,
        8,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.16) 0%, transparent 30%, alpha(@accent_color, 0.08) 100%);
            box-shadow: 0 20px 46px rgba(0, 0, 0, 0.52), inset 0 1px 0 alpha(white, 0.22);
        }
        .tape-deck {
            border-top: 2px solid alpha(@accent_color, 0.58);
            background-color: alpha(@window_bg_color, 0.34);
        }
        .tape-deck .dash-sec-label { color: @accent_color; }
        .tape-deck .dash-card { background-color: alpha(@card_bg_color, 0.42); }
    ",
    root: &[
        row(
            &[
                colw(
                    270,
                    &[panel(
                        "tape-deck",
                        &[Band::Header, canvas(CanvasArt::CassetteTape, 242, 118)],
                        8,
                    )],
                    0,
                ),
                col(
                    &[panel(
                        "tape-deck",
                        &[stats(2), launchers(2, "FITAS")],
                        8,
                    )],
                    8,
                ),
            ],
            10,
        ),
        row(
            &[
                panel("tape-deck", &[toggles(4, "DOLBY / EQ")], 8),
                panel(
                    "tape-deck",
                    &[Band::Av, Band::PowerGrid { cols: 4 }],
                    8,
                ),
            ],
            8,
        ),
    ],
};
