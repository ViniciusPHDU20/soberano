use super::{
    canvas, col, colw, label, launchers, panel, row, spacer, stats, st, toggles, Band, ProfileSpec,
};
use crate::layouts::DashPlacement;
use crate::store_art::CanvasArt;

pub static PROFILES: &[&ProfileSpec] = &[&AERO, &OBSIDIAN, &KYOTO, &SOLARIS, &NEON, &YAMANOTE];

static AERO: ProfileSpec = ProfileSpec {
    slug: "aero-cockpit",
    name: "Aero Cockpit",
    subtitle: "QUAD-CORNER VIEWFINDER • 4 PODS FLUTUANTES",
    icon_file: "cm-theme-rog-symbolic.svg",
    placement: DashPlacement::Fill,
    min_width: 0,
    spacing: 0,
    bare: true,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.90)",
        "alpha(@accent_color, 0.55)",
        1,
        12,
        "alpha(@card_bg_color, 0.64)",
        "alpha(@accent_color, 0.38)",
        10,
        8,
        "'JetBrainsMono Nerd Font', 'Noto Sans', monospace",
        "uppercase",
    ),
    extra_css: "
        .aero-pod {
            background-image: linear-gradient(160deg, alpha(@accent_color, 0.14), transparent 55%);
            box-shadow: 0 14px 34px rgba(0, 0, 0, 0.42), inset 0 1px 0 alpha(white, 0.16);
        }
        .aero-pod .dash-header {
            border-bottom: 1px dashed alpha(@accent_color, 0.40);
            padding-bottom: 5px;
        }
        .aero-pod .dash-subtitle { font-size: 9px; }
        .aero-chip {
            background-color: alpha(@accent_color, 0.16);
            border: 1px solid alpha(@accent_color, 0.42);
            border-radius: 20px;
            padding: 3px 10px;
        }
        .aero-nw { border-top-left-radius: 22px; }
        .aero-ne { border-top-right-radius: 22px; }
        .aero-sw { border-bottom-left-radius: 22px; }
        .aero-se { border-bottom-right-radius: 22px; }
    ",
    root: &[
        row(
            &[
                colw(
                    252,
                    &[panel(
                        "aero-pod aero-nw",
                        &[
                            label("FLIGHT DECK // AERO", "aero-chip"),
                            Band::Header,
                            stats(2),
                        ],
                        8,
                    )],
                    0,
                ),
                spacer(0, 1),
                colw(
                    236,
                    &[panel(
                        "aero-pod aero-ne",
                        &[
                            canvas(CanvasArt::AeroViewfinder, 212, 92),
                            label("TAPE // HORIZONTE", "aero-chip"),
                        ],
                        8,
                    )],
                    0,
                ),
            ],
            0,
        ),
        spacer(0, 0),
        row(
            &[
                colw(
                    300,
                    &[panel(
                        "aero-pod aero-sw",
                        &[launchers(3, "ATALHOS"), Band::Rule, Band::PowerRow],
                        8,
                    )],
                    0,
                ),
                spacer(0, 1),
                colw(
                    264,
                    &[panel(
                        "aero-pod aero-se",
                        &[toggles(2, "SISTEMAS"), Band::Rule, Band::Av],
                        8,
                    )],
                    0,
                ),
            ],
            0,
        ),
    ],
};

static OBSIDIAN: ProfileSpec = ProfileSpec {
    slug: "obsidian-pillars",
    name: "Obsidian Pillars",
    subtitle: "DOIS MONÓLITOS DE OBSIDIANA • RITUAL NOTURNO",
    icon_file: "cm-theme-stealth-symbolic.svg",
    placement: DashPlacement::BottomLeft,
    min_width: 0,
    spacing: 12,
    bare: true,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.94)",
        "alpha(@accent_color, 0.50)",
        1,
        3,
        "alpha(@card_bg_color, 0.80)",
        "alpha(@accent_color, 0.34)",
        3,
        2,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .obs-tower {
            background-image: linear-gradient(180deg, alpha(@accent_color, 0.16) 0%, transparent 30%, alpha(@accent_color, 0.06) 100%);
            border-left: 2px solid alpha(@accent_color, 0.75);
            box-shadow: 0 18px 40px rgba(0, 0, 0, 0.55);
            padding: 12px;
        }
        .obs-tower-tall { border-top: 3px solid @accent_color; }
        .obs-tower-low { border-top: 1px solid alpha(@accent_color, 0.45); margin-top: 44px; }
        .obs-tower .dash-title { letter-spacing: 1.2px; }
        .obs-tower .dash-card { background-color: alpha(@window_bg_color, 0.42); }
        .obs-mark { color: alpha(@accent_color, 0.80); }
    ",
    root: &[row(
        &[
            colw(
                258,
                &[panel(
                    "obs-tower obs-tower-tall",
                    &[
                        Band::Header,
                        canvas(CanvasArt::ObsidianPillars, 228, 112),
                        stats(2),
                        launchers(2, "PILARES"),
                        Band::PowerGrid { cols: 2 },
                    ],
                    8,
                )],
                0,
            ),
            colw(
                266,
                &[panel(
                    "obs-tower obs-tower-low",
                    &[
                        toggles(2, "RITUAIS"),
                        Band::Av,
                        label("OBSIDIAN // 24H", "obs-mark"),
                    ],
                    8,
                )],
                0,
            ),
        ],
        12,
    )],
};

static KYOTO: ProfileSpec = ProfileSpec {
    slug: "kyoto-mirror",
    name: "Kyoto Mirror",
    subtitle: "ESPELHO D'ÁGUA • PAVILHÃO E LUA",
    icon_file: "cm-theme-zen-symbolic.svg",
    placement: DashPlacement::BottomCenter,
    min_width: 540,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.88)",
        "alpha(@accent_color, 0.40)",
        1,
        20,
        "alpha(@card_bg_color, 0.50)",
        "alpha(@window_fg_color, 0.12)",
        16,
        14,
        "'Noto Sans', 'Noto Sans CJK JP', sans-serif",
        "none",
    ),
    extra_css: "
        .dash-shell {
            background-image: radial-gradient(circle at 82% 18%, alpha(@accent_color, 0.18), transparent 52%);
        }
        .kyo-capsule {
            border-radius: 22px 8px 22px 8px;
            background-image: linear-gradient(150deg, alpha(@accent_color, 0.10), transparent 70%);
        }
        .kyo-capsule-alt { border-radius: 8px 22px 8px 22px; }
        .kyo-capsule .dash-sec-label { color: alpha(@accent_color, 0.88); }
        .dash-theme-pill { border-radius: 18px; }
    ",
    root: &[
        row(
            &[
                col(
                    &[panel(
                        "kyo-capsule",
                        &[Band::Header, canvas(CanvasArt::KyotoMirror, 300, 120)],
                        8,
                    )],
                    0,
                ),
                colw(
                    172,
                    &[panel(
                        "kyo-capsule kyo-capsule-alt",
                        &[stats(2), Band::Av],
                        8,
                    )],
                    0,
                ),
            ],
            12,
        ),
        row(
            &[
                panel("kyo-capsule", &[launchers(3, "CAMINHOS")], 8),
                panel("kyo-capsule kyo-capsule-alt", &[toggles(2, "MODO")], 8),
                panel("kyo-capsule", &[Band::PowerRow], 8),
            ],
            8,
        ),
    ],
};

static SOLARIS: ProfileSpec = ProfileSpec {
    slug: "solaris-frame",
    name: "Solaris Frame",
    subtitle: "HELIOCENTRISMO DE PRECISÃO • ÓRBITAS VIVAS",
    icon_file: "cm-theme-eclipse-symbolic.svg",
    placement: DashPlacement::TopRight,
    min_width: 560,
    spacing: 10,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.95)",
        "alpha(@accent_color, 0.50)",
        1,
        2,
        "alpha(@card_bg_color, 0.44)",
        "alpha(@accent_color, 0.24)",
        2,
        2,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            border-top: 3px solid @accent_color;
            outline: 1px solid alpha(@accent_color, 0.25);
            outline-offset: -6px;
        }
        .sol-frame { border-top: 1px solid alpha(@accent_color, 0.48); }
        .sol-frame .dash-mini-stat {
            background-color: transparent;
            border-color: alpha(@accent_color, 0.22);
        }
        .dash-theme-pill { background-color: @accent_color; color: @accent_fg_color; }
    ",
    root: &[
        Band::Header,
        canvas(CanvasArt::SolarisOrbit, 528, 112),
        row(
            &[
                panel("sol-frame", &[Band::StatsRow], 6),
                panel("sol-frame", &[Band::PowerRow], 6),
            ],
            8,
        ),
        row(
            &[
                panel("sol-frame", &[launchers(3, "ÓRBITAS")], 8),
                panel("sol-frame", &[toggles(2, "PROTOCOLO")], 8),
                panel("sol-frame", &[Band::Av], 8),
            ],
            8,
        ),
    ],
};

static NEON: ProfileSpec = ProfileSpec {
    slug: "neon-gridline",
    name: "Neon Gridline",
    subtitle: "GRADE SINTÉTICA • HORIZONTE 1986",
    icon_file: "cm-theme-cyberpunk-symbolic.svg",
    placement: DashPlacement::BottomRight,
    min_width: 620,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.96)",
        "alpha(@accent_color, 0.78)",
        2,
        0,
        "alpha(@card_bg_color, 0.60)",
        "alpha(@accent_color, 0.30)",
        0,
        0,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell {
            background-image: repeating-linear-gradient(-45deg, alpha(@accent_color, 0.04) 0px, alpha(@accent_color, 0.04) 4px, transparent 4px, transparent 10px);
            border-top: 3px solid @accent_color;
        }
        .neon-rail {
            border-left: 3px solid @accent_color;
            background-color: alpha(@card_bg_color, 0.72);
        }
        .neon-rail .dash-title { font-size: 13px; }
        .neon-panel { border-left: 2px solid alpha(@accent_color, 0.70); }
        .dash-theme-pill { background-color: @accent_color; color: @accent_fg_color; border-radius: 0px; }
    ",
    root: &[row(
        &[
            colw(
                224,
                &[panel(
                    "neon-rail",
                    &[Band::Header, stats(2), Band::PowerCol],
                    8,
                )],
                0,
            ),
            col(
                &[
                    canvas(CanvasArt::NeonGrid, 330, 112),
                    panel(
                        "neon-panel",
                        &[launchers(3, "// ATALHOS"), Band::Rule, toggles(4, "// MODOS")],
                        8,
                    ),
                    Band::Av,
                ],
                8,
            ),
        ],
        10,
    )],
};

static YAMANOTE: ProfileSpec = ProfileSpec {
    slug: "yamanote-shinjuku",
    name: "Yamanote Shinjuku",
    subtitle: "PLACA DE ESTAÇÃO • LINHA YAMANOTE AO VIVO",
    icon_file: "cm-theme-sakura-symbolic.svg",
    placement: DashPlacement::BottomLeft,
    min_width: 600,
    spacing: 8,
    bare: false,
    audio_reactive: false,
    style: st(
        "alpha(@window_bg_color, 0.94)",
        "alpha(@accent_color, 0.60)",
        2,
        8,
        "alpha(@card_bg_color, 0.52)",
        "alpha(@window_fg_color, 0.16)",
        6,
        6,
        "'JetBrainsMono Nerd Font', monospace",
        "uppercase",
    ),
    extra_css: "
        .dash-shell { border-top: 6px solid @accent_color; }
        .rail-sign {
            background-image: linear-gradient(90deg, alpha(@accent_color, 0.20), transparent 65%);
            border: 2px solid alpha(@accent_color, 0.65);
        }
        .rail-kiosk { border-top: 2px solid alpha(@accent_color, 0.55); }
        .rail-kiosk .dash-sec-label { color: @accent_color; }
        .rail-kiosk .dash-card { background-color: alpha(@window_bg_color, 0.36); }
    ",
    root: &[
        panel(
            "rail-sign",
            &[Band::Header, canvas(CanvasArt::YamanoteRail, 550, 106)],
            8,
        ),
        row(
            &[
                panel("rail-kiosk", &[launchers(3, "PLATAFORMAS")], 8),
                panel("rail-kiosk", &[toggles(2, "LINHAS"), Band::PowerRow], 8),
                panel("rail-kiosk", &[Band::Av, stats(2)], 8),
            ],
            8,
        ),
    ],
};
