//! Persistent user configuration, bookmarks, view modes, and theme-adaptive
//! layout/material presets for `soberano-files-rs`.

use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ViewMode {
    #[default]
    List,
    Grid,
    Compact,
}

impl ViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Grid => "grid",
            Self::Compact => "compact",
        }
    }

    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list" | "lista" | "details" => Some(Self::List),
            "grid" | "grade" | "icons" => Some(Self::Grid),
            "compact" | "compacto" => Some(Self::Compact),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SortKey {
    #[default]
    Name,
    Size,
    Modified,
    Kind,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Nome",
            Self::Size => "Tamanho",
            Self::Modified => "Modificado",
            Self::Kind => "Tipo",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FilesLayout {
    #[default]
    Auto,
    Clean,
    Compact,
    Studio,
    Cyber,
    Commander,
    Gallery,
    Focus,
    BottomBar,
    RightSidebar,
}

impl FilesLayout {
    pub const ALL: [Self; 10] = [
        Self::Auto,
        Self::Clean,
        Self::Compact,
        Self::Studio,
        Self::Cyber,
        Self::Commander,
        Self::Gallery,
        Self::Focus,
        Self::BottomBar,
        Self::RightSidebar,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Clean => "clean",
            Self::Compact => "compact",
            Self::Studio => "studio",
            Self::Cyber => "cyber",
            Self::Commander => "commander",
            Self::Gallery => "gallery",
            Self::Focus => "focus",
            Self::BottomBar => "bottom-bar",
            Self::RightSidebar => "right-sidebar",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Do Sistema",
            Self::Clean => "Limpo",
            Self::Compact => "Compacto",
            Self::Studio => "Studio",
            Self::Cyber => "Cyber HUD",
            Self::Commander => "Commander",
            Self::Gallery => "Galeria",
            Self::Focus => "Foco Zen",
            Self::BottomBar => "Barra Base",
            Self::RightSidebar => "Sidebar Dir.",
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "clean" | "limpo" => Some(Self::Clean),
            "compact" | "compacto" => Some(Self::Compact),
            "studio" => Some(Self::Studio),
            "cyber" | "cyber-hud" => Some(Self::Cyber),
            "commander" | "dual" => Some(Self::Commander),
            "gallery" | "galeria" => Some(Self::Gallery),
            "focus" | "zen" => Some(Self::Focus),
            "bottom-bar" | "bottom" | "base" => Some(Self::BottomBar),
            "right-sidebar" | "right" => Some(Self::RightSidebar),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum FilesMaterial {
    #[default]
    Auto,
    PrismGlass,
    DeckOled,
    CyberHud,
    CarbonForge,
    BlueprintCad,
    EditorialPaper,
    PhosphorCrt,
    MatteStudio,
}

impl FilesMaterial {
    pub const ALL: [Self; 9] = [
        Self::Auto,
        Self::PrismGlass,
        Self::DeckOled,
        Self::CyberHud,
        Self::CarbonForge,
        Self::BlueprintCad,
        Self::EditorialPaper,
        Self::PhosphorCrt,
        Self::MatteStudio,
    ];

    pub fn slug(self) -> &'static str {
        self.to_suite().slug()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Do Sistema",
            Self::PrismGlass => "Vidro",
            Self::DeckOled => "OLED",
            Self::CyberHud => "Cyber HUD",
            Self::CarbonForge => "Carbono",
            Self::BlueprintCad => "Blueprint",
            Self::EditorialPaper => "Editorial",
            Self::PhosphorCrt => "CRT",
            Self::MatteStudio => "Fosco",
        }
    }

    pub fn to_suite(self) -> soberano_theme_style::SuiteMaterial {
        use soberano_theme_style::SuiteMaterial as S;
        match self {
            Self::Auto => S::Auto,
            Self::PrismGlass => S::PrismGlass,
            Self::DeckOled => S::DeckOled,
            Self::CyberHud => S::CyberHud,
            Self::CarbonForge => S::CarbonForge,
            Self::BlueprintCad => S::BlueprintCad,
            Self::EditorialPaper => S::EditorialPaper,
            Self::PhosphorCrt => S::PhosphorCrt,
            Self::MatteStudio => S::MatteStudio,
        }
    }

    pub fn from_suite(m: soberano_theme_style::SuiteMaterial) -> Self {
        use soberano_theme_style::SuiteMaterial as S;
        match m {
            S::Auto => Self::Auto,
            S::PrismGlass => Self::PrismGlass,
            S::DeckOled => Self::DeckOled,
            S::CyberHud => Self::CyberHud,
            S::CarbonForge => Self::CarbonForge,
            S::BlueprintCad => Self::BlueprintCad,
            S::EditorialPaper => Self::EditorialPaper,
            S::PhosphorCrt => Self::PhosphorCrt,
            S::MatteStudio => Self::MatteStudio,
        }
    }

    pub fn from_slug(raw: &str) -> Option<Self> {
        soberano_theme_style::SuiteMaterial::from_slug(raw).map(Self::from_suite)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub label: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesConfig {
    pub view_mode: ViewMode,
    pub layout: FilesLayout,
    pub material: FilesMaterial,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub dirs_first: bool,
    pub show_hidden: bool,
    pub dual_pane: bool,
    pub show_preview: bool,
    pub show_sidebar: bool,
    pub surface_opacity: u8,
    pub thumb_size: u16,
    pub window_width: i32,
    pub window_height: i32,
    pub terminal_cmd: String,
    pub auto_exec_appimage: bool,
    pub confirm_conflict: bool,
    pub bookmarks: Vec<Bookmark>,
}

impl Default for FilesConfig {
    fn default() -> Self {
        Self {
            view_mode: ViewMode::List,
            layout: FilesLayout::Auto,
            material: FilesMaterial::Auto,
            sort_key: SortKey::Name,
            sort_asc: true,
            dirs_first: true,
            show_hidden: false,
            dual_pane: false,
            show_preview: false,
            show_sidebar: true,
            surface_opacity: 94,
            thumb_size: 96,
            window_width: 1180,
            window_height: 740,
            terminal_cmd: String::new(),
            auto_exec_appimage: false,
            confirm_conflict: true,
            bookmarks: Vec::new(),
        }
    }
}

pub fn config_dir() -> PathBuf {
    env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".config"))
}

pub fn cache_dir() -> PathBuf {
    env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| home_dir().join(".cache"))
}

pub fn home_dir() -> PathBuf {
    env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

pub fn config_path() -> PathBuf {
    config_dir().join("soberano").join("files.toml")
}

impl FilesConfig {
    pub fn load() -> Self {
        let mut cfg = Self::load_from(&config_path());
        cfg.sync_from_shared_override();
        cfg
    }

    /// Pulls per-app Studio overrides (Layer 2) (`~/.cache/soberano_app_themes.toml` `[files]`)
    /// so Soberano Studio and the in-app Style popover stay 100% synchronized.
    pub fn sync_from_shared_override(&mut self) {
        let ov = soberano_theme_style::read_app_theme_override("files");
        self.material = FilesMaterial::from_suite(ov.material);
        self.layout = ov
            .layout
            .as_deref()
            .and_then(FilesLayout::from_slug)
            .unwrap_or(FilesLayout::Auto);
        if let Some(op) = ov.opacity {
            self.surface_opacity = op.clamp(65, 100);
        }
    }

    pub fn push_to_shared_override(&self) {
        let ov = soberano_theme_style::AppThemeOverride {
            material: self.material.to_suite(),
            layout: if self.layout == FilesLayout::Auto {
                None
            } else {
                Some(self.layout.slug().to_string())
            },
            opacity: if self.surface_opacity == 94 && self.material == FilesMaterial::Auto && self.layout == FilesLayout::Auto {
                None
            } else {
                Some(self.surface_opacity.clamp(65, 100))
            },
        };
        let _ = soberano_theme_style::write_app_theme_override("files", &ov);
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&raw).unwrap_or_default();
        cfg.surface_opacity = cfg.surface_opacity.clamp(65, 100);
        cfg.thumb_size = cfg.thumb_size.clamp(48, 192);
        cfg.window_width = cfg.window_width.clamp(680, 3840);
        cfg.window_height = cfg.window_height.clamp(460, 2160);
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(&config_path())
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn toggle_bookmark(&mut self, path: &Path) -> bool {
        if let Some(pos) = self.bookmarks.iter().position(|b| b.path == path) {
            self.bookmarks.remove(pos);
            false
        } else {
            let label = path
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("/")
                .to_string();
            self.bookmarks.push(Bookmark {
                label,
                path: path.to_path_buf(),
            });
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip_and_clamping() {
        let dir = env::temp_dir().join(format!("soberano-files-cfg-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("files.toml");

        let mut cfg = FilesConfig::default();
        cfg.view_mode = ViewMode::Grid;
        cfg.layout = FilesLayout::Cyber;
        cfg.material = FilesMaterial::PrismGlass;
        cfg.dual_pane = true;
        cfg.show_preview = true;
        cfg.surface_opacity = 82;
        assert!(cfg.toggle_bookmark(Path::new("/tmp/projetos")));
        cfg.save_to(&p).unwrap();

        let loaded = FilesConfig::load_from(&p);
        assert_eq!(loaded.view_mode, ViewMode::Grid);
        assert_eq!(loaded.layout, FilesLayout::Cyber);
        assert_eq!(loaded.material, FilesMaterial::PrismGlass);
        assert!(loaded.dual_pane);
        assert!(loaded.show_preview);
        assert_eq!(loaded.surface_opacity, 82);
        assert_eq!(loaded.bookmarks.len(), 1);
        assert_eq!(loaded.bookmarks[0].label, "projetos");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_and_out_of_bounds_config_recovers_cleanly() {
        let dir = env::temp_dir().join(format!("soberano-files-cfg-bad-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);

        let garbage = dir.join("garbage.toml");
        fs::write(&garbage, "[[[ not valid toml === ???").unwrap();
        let def = FilesConfig::load_from(&garbage);
        assert_eq!(def.surface_opacity, 94);
        assert_eq!(def.window_width, 1180);

        let extreme = dir.join("extreme.toml");
        fs::write(
            &extreme,
            "surface_opacity = 5\nthumb_size = 9999\nwindow_width = -100\nwindow_height = 99999\n",
        )
        .unwrap();
        let clamped = FilesConfig::load_from(&extreme);
        assert_eq!(clamped.surface_opacity, 65);
        assert_eq!(clamped.thumb_size, 192);
        assert_eq!(clamped.window_width, 680);
        assert_eq!(clamped.window_height, 2160);

        let _ = fs::remove_dir_all(&dir);
    }
}
