//! Persistent configuration for `soberano-welcome-rs` (`~/.config/soberano/welcome.conf`).
//!
//! Designed to be read in microseconds BEFORE GTK4 initializes when invoked with
//! `--autostart` at login, ensuring zero RAM or startup overhead when disabled.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WelcomeConfig {
    pub show_on_startup: bool,
    pub last_page: usize,
}

impl Default for WelcomeConfig {
    fn default() -> Self {
        Self {
            show_on_startup: true,
            last_page: 1,
        }
    }
}

pub fn config_path() -> PathBuf {
    let base = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".to_string())).join(".config")
        });
    base.join("soberano").join("welcome.conf")
}

impl WelcomeConfig {
    pub fn load() -> Self {
        Self::load_from(&config_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse(&raw)
    }

    pub fn parse(raw: &str) -> Self {
        let mut cfg = Self::default();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, val)) = trimmed.split_once('=') else {
                continue;
            };
            let k = key.trim();
            let v = val.trim().trim_matches('"').trim_matches('\'');
            match k {
                "show_on_startup" => {
                    if let Some(b) = parse_bool(v) {
                        cfg.show_on_startup = b;
                    }
                }
                "last_page" => {
                    if let Ok(n) = v.parse::<usize>() {
                        cfg.last_page = n.clamp(1, crate::pages::PAGE_COUNT);
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn serialize(&self) -> String {
        format!(
            "# Soberano Welcome — Preferências da tela de boas-vindas\n\
             # Altere pela janela de boas-vindas ou via: soberano-welcome --enable-startup / --disable-startup\n\
             show_on_startup = {}\n\
             last_page = {}\n",
            if self.show_on_startup { "true" } else { "false" },
            self.last_page.clamp(1, crate::pages::PAGE_COUNT),
        )
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&config_path())
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let pid = std::process::id();
        let tmp = path.with_extension(format!("conf.tmp.{pid}"));
        fs::write(&tmp, self.serialize())?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" | "sim" => Some(true),
        "false" | "0" | "no" | "off" | "nao" | "não" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn default_config_enables_startup_on_page_1() {
        let cfg = WelcomeConfig::default();
        assert!(cfg.show_on_startup);
        assert_eq!(cfg.last_page, 1);
    }

    #[test]
    fn parse_and_serialize_roundtrip() {
        let cfg = WelcomeConfig {
            show_on_startup: false,
            last_page: 5,
        };
        let raw = cfg.serialize();
        let parsed = WelcomeConfig::parse(&raw);
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn parse_tolerates_comments_and_clamps_page() {
        let raw = "# comment\nshow_on_startup = 0\nlast_page = 999\nunknown_key = foo\n";
        let parsed = WelcomeConfig::parse(raw);
        assert!(!parsed.show_on_startup);
        assert_eq!(parsed.last_page, crate::pages::PAGE_COUNT);
    }

    #[test]
    fn atomic_save_and_reload_works() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = env::temp_dir().join(format!("soberano-welcome-cfg-{stamp}"));
        let path = dir.join("welcome.conf");
        let cfg = WelcomeConfig {
            show_on_startup: false,
            last_page: 3,
        };
        cfg.save_to(&path).expect("save_to");
        let loaded = WelcomeConfig::load_from(&path);
        assert_eq!(loaded, cfg);
        let _ = fs::remove_dir_all(&dir);
    }
}
