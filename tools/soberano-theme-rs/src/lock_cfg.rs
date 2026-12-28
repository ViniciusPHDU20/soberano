//! Surgical TOML reader/writer and 23-profile architectural metadata for
//! `soberano-lock-rs` (`~/.config/soberano-lock/config.toml`).
//!
//! Guarantees:
//! - Preserves `[auth]` and every unrelated section/comment untouched.
//! - Zero hardcoded hex colors (pure structural/animation metadata).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::engine::{config_dir, dotfiles_dir, write_file_ensuring_dir};
use crate::specs::THEMES;
use crate::store::ExternalTheme;
use crate::toml_edit::update_toml_table;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockScreenSettings {
    /// `"auto"` (follow desktop theme), `"1"`..=`"23"` (built-in id), or external Store slug.
    pub theme: String,
    /// Continuous GPU ambient animations (`[motion] ambient`).
    pub ambient: bool,
    /// Animation ceiling (`30` or `60`, `[motion] fps`).
    pub fps: u32,
    /// `"auto"` (Wallpaper Engine video/scene or static), `"image"`, or `"color"`.
    pub bg_mode: String,
    /// Per-theme DSP audio feedback (`[audio] enabled`).
    pub audio_enabled: bool,
}

impl Default for LockScreenSettings {
    fn default() -> Self {
        Self {
            theme: "auto".to_string(),
            ambient: true,
            fps: 60,
            bg_mode: "auto".to_string(),
            audio_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LockProfileMeta {
    pub id: u8,
    pub style: &'static str,
    pub architecture: &'static str,
    pub fx_badge: &'static str,
    pub material_badge: &'static str,
}

pub const LOCK_PROFILES: &[LockProfileMeta] = &[
    LockProfileMeta {
        id: 1,
        style: "nordic-card",
        architecture: "Relógio livre no topo + horizonte + card 3 chips",
        fx_badge: "Névoa Seda",
        material_badge: "Frost",
    },
    LockProfileMeta {
        id: 2,
        style: "cyber-hud",
        architecture: "Espinha neon à esquerda + deck chanfrado + telemetria",
        fx_badge: "Chuva Neon",
        material_badge: "Hatch",
    },
    LockProfileMeta {
        id: 3,
        style: "velvet-card",
        architecture: "Céu bokeh aberto + cápsula aveludada dupla na base",
        fx_badge: "Bokeh Quente",
        material_badge: "Aurora",
    },
    LockProfileMeta {
        id: 4,
        style: "zen-split",
        architecture: "Divisão vertical shoji + selo hanko + anel zen",
        fx_badge: "Ondas Zen",
        material_badge: "Washi",
    },
    LockProfileMeta {
        id: 5,
        style: "everforest-sanctuary",
        architecture: "Santuário botânico à esquerda + caule + floresta livre",
        fx_badge: "Vagalumes",
        material_badge: "Clean",
    },
    LockProfileMeta {
        id: 6,
        style: "crimson-eclipse",
        architecture: "Eclipse solar com asas corona + baia blindada",
        fx_badge: "Corona Solar",
        material_badge: "Vignette",
    },
    LockProfileMeta {
        id: 7,
        style: "aurora-dual",
        architecture: "Faixa topo Soundstage (relógio + EQ 16 bandas) + pílula base",
        fx_badge: "Aurora + EQ",
        material_badge: "Aurora",
    },
    LockProfileMeta {
        id: 8,
        style: "sakura-corner",
        architecture: "Notch topo + relógio direita + pod vidro esquerda",
        fx_badge: "Pétalas 3D",
        material_badge: "Aurora",
    },
    LockProfileMeta {
        id: 9,
        style: "frost-glass",
        architecture: "Faixa horizontal de vidro glacial de ponta a ponta + prisma central",
        fx_badge: "Vidro Líquido",
        material_badge: "Frost",
    },
    LockProfileMeta {
        id: 10,
        style: "rog-deck",
        architecture: "Barra topo Armory + cockpit chanfrado no canto inferior direito",
        fx_badge: "Scanner ROG",
        material_badge: "Hatch",
    },
    LockProfileMeta {
        id: 11,
        style: "swiss-sidebar",
        architecture: "Coluna editorial Bauhaus 38% + régua cinética",
        fx_badge: "Glint Suíço",
        material_badge: "Clean",
    },
    LockProfileMeta {
        id: 12,
        style: "retro-tty",
        architecture: "Janela TTY com barra título + cursor piscando CRT",
        fx_badge: "Fósforo CRT",
        material_badge: "Scanlines",
    },
    LockProfileMeta {
        id: 13,
        style: "archipelago-islands",
        architecture: "Trio de ilhas diagonais levitando em vidro fosco",
        fx_badge: "3 Ilhas + Bokeh",
        material_badge: "Aurora",
    },
    LockProfileMeta {
        id: 14,
        style: "macos-dock",
        architecture: "Ilha topo + relógio aéreo + dock inferior vidro",
        fx_badge: "Cáusticas Vidro",
        material_badge: "Frost",
    },
    LockProfileMeta {
        id: 15,
        style: "stealth-strip",
        architecture: "Relógio direita + faixa noir base + horizonte laser",
        fx_badge: "Laser + Foco",
        material_badge: "Clean",
    },
    LockProfileMeta {
        id: 16,
        style: "blueprint-cad",
        architecture: "Prancha CAD com régua scanner + carimbo inferior dir.",
        fx_badge: "Scan Plotter",
        material_badge: "Grid",
    },
    LockProfileMeta {
        id: 17,
        style: "portal-ring",
        architecture: "Vórtice dimensional à esquerda + feixe + terminal lab à direita",
        fx_badge: "Vórtice Espiral",
        material_badge: "Vignette",
    },
    LockProfileMeta {
        id: 18,
        style: "baphomet-altar",
        architecture: "Obelisco vertical de ponta a ponta + selo oculto + colunas",
        fx_badge: "Brasas + Selo",
        material_badge: "Vignette",
    },
    LockProfileMeta {
        id: 19,
        style: "chronos-astrolabe",
        architecture: "Astrolábio triplo gigante à direita + coluna gravada à esquerda",
        fx_badge: "Órbita Horol.",
        material_badge: "Vignette",
    },
    LockProfileMeta {
        id: 20,
        style: "sonar-radar",
        architecture: "Escopo PPI radar topo-esquerda + baia tática inferior direita",
        fx_badge: "Radar + Blips",
        material_badge: "Grid",
    },
    LockProfileMeta {
        id: 21,
        style: "origami-fold",
        architecture: "Relógio topo-esquerda + asa vertical origami 0px à direita",
        fx_badge: "Névoa Seda",
        material_badge: "Washi",
    },
    LockProfileMeta {
        id: 22,
        style: "tape-cassette",
        architecture: "Deck horizontal duplo + VU central + carretéis",
        fx_badge: "Carretéis + VU",
        material_badge: "Scanlines",
    },
    LockProfileMeta {
        id: 23,
        style: "biolum-dome",
        architecture: "Arco semi-domo abissal na base + relógio livre no oceano",
        fx_badge: "Esporos + Água",
        material_badge: "Aurora",
    },
];

pub fn lock_profile_meta(id: u8) -> &'static LockProfileMeta {
    LOCK_PROFILES
        .iter()
        .find(|p| p.id == id)
        .unwrap_or(&LOCK_PROFILES[0])
}

/// Resolves the exact lockscreen architecture an installed Store theme uses in
/// `soberano-lock-rs`, keeping Studio miniatures 1:1 faithful with live rendering.
pub fn resolve_external_lock_profile(ext: &crate::store::ExternalTheme) -> &'static LockProfileMeta {
    // 1. Explicit lock.toml `style = "..."` takes precedence if present
    if let Ok(raw) = fs::read_to_string(ext.dir.join("lock.toml")) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("style") {
                if let Some((_, val)) = rest.split_once('=') {
                    let s = val.trim().trim_matches('"').trim_matches('\'');
                    if let Some(found) = LOCK_PROFILES.iter().find(|p| p.style.eq_ignore_ascii_case(s)) {
                        return found;
                    }
                }
            }
        }
    }
    // 2. Match hud_mode 1:1 with `soberano-lock-rs::presets::builtin_id_for_external`
    if let Some(hm) = ext.hud_mode.as_deref().map(|s| s.trim().to_ascii_lowercase()) {
        let id = match hm.as_str() {
            "acrylic-rings" => Some(9),
            "viewfinder" => Some(10),
            "alpine-compass" => Some(19),
            "vfd-spectrum" => Some(7),
            "aperture-overgrown" => Some(17),
            "hydrophone-strip" => Some(20),
            "hev-biosuit" => Some(6),
            "cassette-deck" => Some(22),
            "celadon-seal" => Some(4),
            "combine-citadel" => Some(15),
            "copper-astrolabe" => Some(19),
            "cs-tactical" => Some(2),
            "cad-schematic" => Some(16),
            "ancient-battle" => Some(18),
            "eink-folio" => Some(11),
            "bezel-pill" => Some(8),
            "mannco-brass" => Some(22),
            "lframe-rail" => Some(16),
            "telemetry-tower" => Some(2),
            "phosphor-matrix" => Some(12),
            "ruled-marginalia" => Some(21),
            "editorial-ticker" => Some(3),
            "op1-scope" => Some(20),
            "terracotta-sundial" => Some(23),
            "yamanote-station" => Some(13),
            "ophanim-halo" => Some(19),
            _ => None,
        };
        if let Some(id) = id {
            return lock_profile_meta(id);
        }
    }
    // 3. Fallback to texture_preset in ui_toml
    let texture_preset = ext.ui_toml.lines().find_map(|line| {
        let trimmed = line.trim();
        let rest = trimmed.strip_prefix("texture_preset")?;
        let (_, val) = rest.split_once('=')?;
        val.trim().parse::<u8>().ok()
    });
    let id = match texture_preset {
        Some(id @ 1..=23) => id,
        Some(24) => 13,
        Some(25) => 21,
        Some(26) => 20,
        Some(27) => 11,
        Some(28) => 4,
        Some(29) => 9,
        Some(30) => 12,
        Some(31) => 19,
        Some(32) => 23,
        _ => ext.base_theme_id.clamp(1, 23),
    };
    lock_profile_meta(id)
}

pub fn lock_config_path() -> PathBuf {
    config_dir().join("soberano-lock").join("config.toml")
}

/// Normalize a user/config `[profile] theme` selector into our canonical key:
/// `"auto"`, `"1"`..=`"23"`, or external slug.
pub fn normalize_lock_theme_value(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        return "auto".to_string();
    }
    if let Ok(id) = trimmed.parse::<u8>() {
        if (1..=23).contains(&id) {
            return id.to_string();
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    let slug = lower.strip_prefix("ext:").unwrap_or(&lower);
    if let Some(t) = THEMES.iter().find(|t| {
        t.name.eq_ignore_ascii_case(slug)
            || t.sound_slug.eq_ignore_ascii_case(slug)
            || t.aliases.iter().any(|a| a.eq_ignore_ascii_case(slug))
    }) {
        return t.id.to_string();
    }
    if let Some(p) = LOCK_PROFILES
        .iter()
        .find(|p| p.style.eq_ignore_ascii_case(slug))
    {
        return p.id.to_string();
    }
    slug.to_string()
}

pub fn load_lock_settings() -> LockScreenSettings {
    let path = lock_config_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return LockScreenSettings::default();
    };
    read_lock_settings_from(&text)
}

pub fn read_lock_settings_from(toml_text: &str) -> LockScreenSettings {
    let mut cfg = LockScreenSettings::default();
    let mut section = String::new();

    for raw_line in toml_text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && !line.starts_with("[[") {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k_raw, v_raw)) = line.split_once('=') else {
            continue;
        };
        let key = k_raw.trim();
        let val = v_raw.trim();

        match (section.as_str(), key) {
            ("profile", "theme") => {
                cfg.theme = normalize_lock_theme_value(val);
            }
            ("motion", "ambient") => {
                if val.eq_ignore_ascii_case("true") {
                    cfg.ambient = true;
                } else if val.eq_ignore_ascii_case("false") {
                    cfg.ambient = false;
                }
            }
            ("motion", "fps") => {
                if let Ok(n) = val.parse::<u32>() {
                    cfg.fps = n.clamp(1, 60);
                }
            }
            ("background", "mode") => {
                let m = val.trim_matches('"').trim().to_ascii_lowercase();
                if matches!(m.as_str(), "auto" | "image" | "video" | "color") {
                    cfg.bg_mode = m;
                }
            }
            ("audio", "enabled") => {
                if val.eq_ignore_ascii_case("true") {
                    cfg.audio_enabled = true;
                } else if val.eq_ignore_ascii_case("false") {
                    cfg.audio_enabled = false;
                }
            }
            _ => {}
        }
    }
    cfg
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn upsert_toml_table(toml_text: &str, table: &str, kvs: &[(&str, &str)]) -> String {
    let header = format!("[{table}]");
    let has_table = toml_text.lines().any(|l| l.trim() == header);
    if has_table {
        return update_toml_table(toml_text, table, kvs);
    }
    let mut out = toml_text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&header);
    out.push('\n');
    for &(k, v) in kvs {
        out.push_str(&format!("{k} = {v}\n"));
    }
    out
}

pub fn apply_lock_settings_to(existing: &str, cfg: &LockScreenSettings) -> String {
    let base = if existing.trim().is_empty() {
        "# Soberano Lock — gerenciado pelo Soberano Studio (edite livremente)\n".to_string()
    } else {
        existing.to_string()
    };

    let theme_val = format!("\"{}\"", cfg.theme.replace('"', ""));
    let ambient_val = if cfg.ambient { "true" } else { "false" };
    let fps_val = cfg.fps.clamp(1, 60).to_string();
    let mode_val = format!("\"{}\"", cfg.bg_mode.replace('"', ""));
    let audio_val = if cfg.audio_enabled { "true" } else { "false" };

    let s1 = upsert_toml_table(&base, "profile", &[("theme", &theme_val)]);
    let s2 = upsert_toml_table(&s1, "background", &[("mode", &mode_val)]);
    let s3 = upsert_toml_table(&s2, "motion", &[("ambient", ambient_val), ("fps", &fps_val)]);
    upsert_toml_table(&s3, "audio", &[("enabled", audio_val)])
}

pub fn save_lock_settings(cfg: &LockScreenSettings) -> Result<PathBuf, String> {
    let path = lock_config_path();
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = apply_lock_settings_to(&existing, cfg);
    write_file_ensuring_dir(&path, &updated)?;
    Ok(path)
}

pub fn describe_lock_selection(
    cfg: &LockScreenSettings,
    active_desktop_theme: u8,
    active_ext: Option<&ExternalTheme>,
    installed_ext: &[ExternalTheme],
) -> String {
    let desktop_name = if let Some(ext) = active_ext {
        format!("Loja • {}", ext.name)
    } else {
        let spec = THEMES
            .iter()
            .find(|t| t.id == active_desktop_theme)
            .unwrap_or(&THEMES[0]);
        format!("#{:02} {}", spec.id, spec.name)
    };

    if cfg.theme == "auto" {
        return format!("Seguindo desktop ({desktop_name})");
    }
    if let Ok(id) = cfg.theme.parse::<u8>() {
        if let Some(spec) = THEMES.iter().find(|t| t.id == id) {
            return format!("Fixo: #{:02} {}  •  Desktop: {}", spec.id, spec.name, desktop_name);
        }
    }
    if let Some(ext) = installed_ext.iter().find(|e| e.slug == cfg.theme) {
        return format!("Fixo: Loja • {}  •  Desktop: {}", ext.name, desktop_name);
    }
    format!("Fixo: {}  •  Desktop: {}", cfg.theme, desktop_name)
}

/// Launch `soberano-lock-rs` detached after a short 150ms grace delay so the
/// GTK4 layer-shell Studio closes cleanly before the session lock grabs focus.
pub fn spawn_lock_test_detached() {
    let candidate = dotfiles_dir().join("scripts/soberano-lock-rs");
    let bin = if candidate.is_file() {
        candidate.to_string_lossy().into_owned()
    } else {
        "soberano-lock-rs".to_string()
    };

    let cmd_str = format!("sleep 0.16 && exec {}", shell_single_quote(&bin));
    let mut cmd = Command::new("systemd-run");
    cmd.args(["--user", "--scope", "--quiet", "--", "sh", "-c", &cmd_str]);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if cmd.spawn().is_err() {
        let mut fallback = Command::new("setsid");
        fallback.args(["-f", "sh", "-c", &cmd_str]);
        let _ = fallback
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn shell_single_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_23_lock_profiles_are_unique_and_complete() {
        assert_eq!(LOCK_PROFILES.len(), 23);
        let mut styles = std::collections::HashSet::new();
        for (idx, meta) in LOCK_PROFILES.iter().enumerate() {
            assert_eq!(meta.id as usize, idx + 1);
            assert!(styles.insert(meta.style), "duplicate lock style {}", meta.style);
            assert!(!meta.architecture.is_empty());
            assert!(!meta.fx_badge.is_empty());
        }
    }

    #[test]
    fn surgical_update_preserves_auth_and_custom_sections() {
        let existing = "\
# Meu lock personalizado
[auth]
service = \"soberano-lock\"
lockout_after = 5
lockout_ms = 8000

[clock]
size = 190.0
";
        let cfg = LockScreenSettings {
            theme: "20".to_string(),
            ambient: true,
            fps: 60,
            bg_mode: "auto".to_string(),
            audio_enabled: true,
        };
        let next = apply_lock_settings_to(existing, &cfg);
        assert!(next.contains("service = \"soberano-lock\""));
        assert!(next.contains("lockout_after = 5"));
        assert!(next.contains("size = 190.0"));
        assert!(next.contains("[profile]\ntheme = \"20\""));
        assert!(next.contains("[motion]\nambient = true\nfps = 60"));
        assert!(next.contains("[audio]\nenabled = true"));

        let parsed = read_lock_settings_from(&next);
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn updates_existing_tables_without_duplicating_headers() {
        let existing = "\
[profile]
theme = \"15\" # stealth

[background]
mode = \"image\"
dim = 0.40

[motion]
shake = true
ambient = false
fps = 30

[audio]
enabled = true
volume = 0.55
";
        let cfg = LockScreenSettings {
            theme: "auto".to_string(),
            ambient: true,
            fps: 60,
            bg_mode: "color".to_string(),
            audio_enabled: false,
        };
        let next = apply_lock_settings_to(existing, &cfg);
        assert_eq!(next.matches("[profile]").count(), 1);
        assert_eq!(next.matches("[motion]").count(), 1);
        assert_eq!(next.matches("[background]").count(), 1);
        assert_eq!(next.matches("[audio]").count(), 1);
        assert!(next.contains("dim = 0.40"));
        assert!(next.contains("shake = true"));
        assert!(next.contains("volume = 0.55"));
        let parsed = read_lock_settings_from(&next);
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn normalizes_aliases_and_ids() {
        assert_eq!(normalize_lock_theme_value("auto"), "auto");
        assert_eq!(normalize_lock_theme_value("\"20\""), "20");
        assert_eq!(normalize_lock_theme_value("sonar"), "20");
        assert_eq!(normalize_lock_theme_value("stealth"), "15");
        assert_eq!(normalize_lock_theme_value("ext:valkyrie-nord"), "valkyrie-nord");
    }
}
