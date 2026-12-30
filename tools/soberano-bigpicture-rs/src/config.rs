use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BigPictureLayout {
    Cinema,
    Showcase,
    Grid,
    Shelf,
}

impl BigPictureLayout {
    pub const ALL: &'static [BigPictureLayout] = &[
        Self::Cinema,
        Self::Showcase,
        Self::Grid,
        Self::Shelf,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Cinema => "cinema",
            Self::Showcase => "showcase",
            Self::Grid => "grid",
            Self::Shelf => "shelf",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Cinema => "Cinemático",
            Self::Showcase => "Vitrine Hero",
            Self::Grid => "Grade Tática",
            Self::Shelf => "Prateleiras Deck",
        }
    }

    pub fn summary(self) -> &'static str {
        match self {
            Self::Cinema => "Hero fullscreen com logo transparente e faixa de posters em destaque.",
            Self::Showcase => "Palco de metadados em cima e grade 2:3 responsiva embaixo.",
            Self::Grid => "Parede tática de 5 colunas com foco instantâneo por controle.",
            Self::Shelf => "Faixas horizontais (Continuar Jogando, Favoritos e Biblioteca).",
        }
    }

    pub fn from_slug(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "showcase" | "vitrine" => Self::Showcase,
            "grid" | "grade" => Self::Grid,
            "shelf" | "deck" | "prateleiras" => Self::Shelf,
            _ => Self::Cinema,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeroBackdropMood {
    Deep,
    Balanced,
    Vibrant,
}

impl HeroBackdropMood {
    pub const ALL: &'static [HeroBackdropMood] = &[Self::Deep, Self::Balanced, Self::Vibrant];

    pub fn title(self) -> &'static str {
        match self {
            Self::Deep => "Escuro (Foco Máximo)",
            Self::Balanced => "Equilibrado",
            Self::Vibrant => "Vibrante (Arte Viva)",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|x| *x == self).unwrap_or(1) as u32
    }

    pub fn from_index(i: u32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(Self::Balanced)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IntroMode {
    Dedicated,
    Always,
    Off,
}

impl IntroMode {
    pub const ALL: &'static [IntroMode] = &[Self::Dedicated, Self::Always, Self::Off];

    pub fn title(self) -> &'static str {
        match self {
            Self::Dedicated => "Só Sessão 0% Desktop",
            Self::Always => "Sempre ao abrir",
            Self::Off => "Desligada",
        }
    }

    pub fn index(self) -> u32 {
        Self::ALL.iter().position(|x| *x == self).unwrap_or(0) as u32
    }

    pub fn from_index(i: u32) -> Self {
        Self::ALL.get(i as usize).copied().unwrap_or(Self::Dedicated)
    }

    pub fn should_play(self, dedicated_session: bool, force_intro: bool) -> bool {
        if force_intro {
            return true;
        }
        match self {
            Self::Dedicated => dedicated_session,
            Self::Always => true,
            Self::Off => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BigPictureConfig {
    pub layout: BigPictureLayout,
    /// Material slug: "auto", "deck-oled", "prism-glass", "cyber-hud", "carbon-forge",
    /// "editorial-paper", "phosphor-crt", "matte-studio", "obsidian-cinema",
    /// "aurora-acrylic", "arcade-wireframe", "ceramic-tactile"
    pub material: String,
    /// 0 = follow active Soberano theme (all 23 built-in + 26 Store themes + Matugen),
    /// 1..=23 = pin specific Soberano built-in theme geometry/grammar.
    pub theme_override: u8,
    pub surface_opacity: u8,
    pub ui_scale_pct: u8,
    pub accent_glow: bool,
    pub sounds_enabled: bool,
    pub intro_mode: IntroMode,
    pub backdrop_mood: HeroBackdropMood,
    pub start_fullscreen: bool,
    pub console_pure_mode: bool,
    pub default_install_drive: Option<String>,
    pub favorites: BTreeSet<u32>,
}

impl Default for BigPictureConfig {
    fn default() -> Self {
        Self {
            layout: BigPictureLayout::Cinema,
            material: "auto".to_string(),
            theme_override: 0,
            surface_opacity: 92,
            ui_scale_pct: 100,
            accent_glow: true,
            sounds_enabled: true,
            intro_mode: IntroMode::Dedicated,
            backdrop_mood: HeroBackdropMood::Balanced,
            start_fullscreen: true,
            console_pure_mode: true,
            default_install_drive: None,
            favorites: BTreeSet::new(),
        }
    }
}

impl BigPictureConfig {
    pub fn config_path() -> PathBuf {
        let base = env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".into())).join(".config")
            });
        base.join("soberano/bigpicture.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let mut cfg = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| toml::from_str::<Self>(&raw).ok())
            .unwrap_or_default();
        cfg.surface_opacity = cfg.surface_opacity.clamp(65, 100);
        cfg.ui_scale_pct = cfg.ui_scale_pct.clamp(90, 125);
        if cfg.theme_override > soberano_theme_style::THEME_COUNT {
            cfg.theme_override = 0;
        }
        cfg
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = fs::write(&path, text);
        }
    }

    pub fn toggle_favorite(&mut self, app_id: u32) -> bool {
        let added = if self.favorites.contains(&app_id) {
            self.favorites.remove(&app_id);
            false
        } else {
            self.favorites.insert(app_id);
            true
        };
        self.save();
        added
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_config_toml() {
        let mut cfg = BigPictureConfig::default();
        assert_eq!(cfg.intro_mode, IntroMode::Dedicated);
        assert!(cfg.intro_mode.should_play(true, false));
        assert!(!cfg.intro_mode.should_play(false, false));
        assert!(cfg.intro_mode.should_play(false, true));
        cfg.layout = BigPictureLayout::Showcase;
        cfg.material = "obsidian-cinema".into();
        cfg.intro_mode = IntroMode::Always;
        cfg.favorites.insert(2183900);
        let s = toml::to_string_pretty(&cfg).unwrap();
        let parsed: BigPictureConfig = toml::from_str(&s).unwrap();
        assert_eq!(parsed, cfg);
    }
}
