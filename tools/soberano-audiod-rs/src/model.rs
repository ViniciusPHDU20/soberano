// language: Rust, file: src/model.rs, target: soberano-audiod-rs
// Data model: config, scenes, channel/app rules and wpctl-compatible volume math.

use serde::{Deserialize, Serialize};

/// Maximum volume ratio (150%), matching `wpctl set-volume` and WirePlumber.
pub const MAX_VOLUME: f32 = 1.5;
/// Prefix of every virtual channel node created by this daemon.
pub const CHANNEL_NODE_PREFIX: &str = "soberano.channel.";
/// `node.group` property stamped on our virtual nodes (for audit/reconciliation).
pub const NODE_GROUP: &str = "soberano-audiod";
/// `factory.name` of the PipeWire null sink used for every channel.
pub const NULL_SINK_FACTORY: &str = "support.null-audio-sink";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefaultSinkMode {
    /// Fail-safe default: hardware sink stays the system default; channels are routes.
    #[default]
    Hardware,
    /// Opt-in scene mode: the scene's default channel becomes the system default sink.
    Channel,
}

impl DefaultSinkMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hardware => "hardware",
            Self::Channel => "channel",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub ui: UiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub default_scene: String,
    pub restore_last_scene: bool,
    pub autosave_scene: bool,
    pub default_sink_mode: DefaultSinkMode,
    pub sample_rate: u32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_scene: "default".to_string(),
            restore_last_scene: true,
            autosave_scene: false,
            default_sink_mode: DefaultSinkMode::Hardware,
            sample_rate: 48_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub window_width: i32,
    pub window_height: i32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            window_width: 980,
            window_height: 640,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub default_sink_mode: Option<DefaultSinkMode>,
    #[serde(default)]
    pub default_channel: Option<String>,
    #[serde(default)]
    pub channels: Vec<ChannelConfig>,
    #[serde(default)]
    pub apps: Vec<AppRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_target")]
    pub target: String,
    #[serde(default = "default_volume", serialize_with = "serialize_volume")]
    pub volume: f32,
    #[serde(default)]
    pub mute: bool,
}

fn default_target() -> String {
    "auto".to_string()
}

fn default_volume() -> f32 {
    1.0
}

// *toml 0.8 serializes f32 through f64, turning 0.4f32 into 0.4000000059604645.
//  Round to 3 decimals (0.1% precision) so hand-editable scene files stay clean.*
fn serialize_volume<S>(volume: &f32, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let rounded = (*volume as f64 * 1000.0).round() / 1000.0;
    serializer.serialize_f64(rounded)
}

impl ChannelConfig {
    pub fn node_name(&self) -> String {
        format!("{CHANNEL_NODE_PREFIX}{}", self.id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_binary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_name: Option<String>,
    pub channel: String,
}

/// Built-in fallback scene used when no scene file exists on disk.
pub fn builtin_default_scene() -> Scene {
    Scene {
        id: "default".to_string(),
        name: "Padrão".to_string(),
        default_sink_mode: None,
        default_channel: Some("mix".to_string()),
        channels: vec![ChannelConfig {
            id: "mix".to_string(),
            // `mix` is kept as the technical id for compatibility with existing scenes,
            // state and app rules; the user-facing name is "Principal".
            name: "Principal".to_string(),
            target: "auto".to_string(),
            volume: 1.0,
            mute: false,
        }],
        apps: Vec::new(),
    }
}

/// Channel/scene ids are stable ASCII slugs (`[a-z0-9_-]+`, 1..=48 chars).
pub fn is_valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub fn validate_config(cfg: &Config) -> Result<(), String> {
    if !is_valid_slug(&cfg.general.default_scene) {
        return Err(format!(
            "general.default_scene must be a slug ([a-z0-9_-]+), got {:?}",
            cfg.general.default_scene
        ));
    }
    if cfg.general.sample_rate < 8_000 || cfg.general.sample_rate > 384_000 {
        return Err(format!(
            "general.sample_rate out of range (8000..=384000): {}",
            cfg.general.sample_rate
        ));
    }
    if cfg.ui.window_width < 400 || cfg.ui.window_height < 300 {
        return Err("ui.window_width/window_height too small".to_string());
    }
    Ok(())
}

pub fn validate_scene(scene: &Scene) -> Result<(), String> {
    if !is_valid_slug(&scene.id) {
        return Err(format!("scene id must be a slug ([a-z0-9_-]+), got {:?}", scene.id));
    }
    let mut seen = std::collections::HashSet::new();
    for ch in &scene.channels {
        if !is_valid_slug(&ch.id) {
            return Err(format!("channel id must be a slug ([a-z0-9_-]+), got {:?}", ch.id));
        }
        if !seen.insert(ch.id.as_str()) {
            return Err(format!("duplicate channel id {:?}", ch.id));
        }
        if ch.target.trim().is_empty() {
            return Err(format!("channel {:?}: target cannot be empty", ch.id));
        }
        if !ch.volume.is_finite() || ch.volume < 0.0 || ch.volume > MAX_VOLUME {
            return Err(format!(
                "channel {:?}: volume must be within 0.0..={MAX_VOLUME}, got {}",
                ch.id, ch.volume
            ));
        }
    }
    if let Some(dc) = &scene.default_channel {
        if !scene.channels.iter().any(|c| &c.id == dc) {
            return Err(format!("default_channel {:?} is not defined in channels", dc));
        }
    }
    for (i, rule) in scene.apps.iter().enumerate() {
        let has_matcher = rule
            .match_binary
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
            || rule
                .match_name
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        if !has_matcher {
            return Err(format!("apps[{i}]: needs match_binary and/or match_name"));
        }
        if !scene.channels.iter().any(|c| c.id == rule.channel) {
            return Err(format!(
                "apps[{i}]: channel {:?} is not defined in channels",
                rule.channel
            ));
        }
    }
    Ok(())
}

/// Case-insensitive glob match supporting `*` (any run) and `?` (one char).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut mark) = (None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A rule matches when every present matcher matches (AND); an empty matcher never matches.
pub fn app_rule_matches(rule: &AppRule, binary: Option<&str>, app_name: Option<&str>) -> bool {
    let bin_pat = rule.match_binary.as_deref().filter(|s| !s.is_empty());
    let name_pat = rule.match_name.as_deref().filter(|s| !s.is_empty());
    if bin_pat.is_none() && name_pat.is_none() {
        return false;
    }
    let bin_ok = match bin_pat {
        None => true,
        Some(p) => binary.map(|b| glob_match(p, b)).unwrap_or(false),
    };
    let name_ok = match name_pat {
        None => true,
        Some(p) => app_name.map(|n| glob_match(p, n)).unwrap_or(false),
    };
    bin_ok && name_ok
}

/// First matching rule's channel id (scene order = priority).
pub fn match_app<'a>(
    rules: &'a [AppRule],
    binary: Option<&str>,
    app_name: Option<&str>,
) -> Option<&'a str> {
    rules
        .iter()
        .find(|r| app_rule_matches(r, binary, app_name))
        .map(|r| r.channel.as_str())
}

pub fn clamp_volume(v: f32) -> f32 {
    if !v.is_finite() {
        return 1.0;
    }
    v.clamp(0.0, MAX_VOLUME)
}

pub fn volume_to_percent(v: f32) -> f32 {
    (clamp_volume(v) * 100.0 * 10.0).round() / 10.0
}

pub fn format_percent(v: f32) -> String {
    let p = volume_to_percent(v);
    if (p - p.round()).abs() < 0.05 {
        format!("{:.0}%", p)
    } else {
        format!("{:.1}%", p)
    }
}

/// CLI volume argument: `80` / `80%` = 80%, `0.8` = 80% (wpctl-style ratio), max 150%.
pub fn parse_volume_arg(raw: &str) -> Result<f32, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("empty volume".to_string());
    }
    if let Some(pct) = s.strip_suffix('%') {
        let v: f32 = pct
            .trim()
            .parse()
            .map_err(|_| format!("invalid volume {raw:?}"))?;
        if !v.is_finite() || v < 0.0 || v > MAX_VOLUME * 100.0 {
            return Err(format!("volume {raw:?} out of range (0..=150%)"));
        }
        return Ok(v / 100.0);
    }
    let v: f32 = s.parse().map_err(|_| format!("invalid volume {raw:?}"))?;
    if !v.is_finite() || v < 0.0 {
        return Err(format!("invalid volume {raw:?}"));
    }
    // Percent form without `%` (e.g. `80` -> 0.80). Ratios are 0.0..=1.5, so values above
    // 1.5 are read as percent only when they look like a real percentage (>= 10); `1.6` is
    // rejected instead of silently becoming 1.6%.
    let ratio = if v > MAX_VOLUME {
        if (10.0..=MAX_VOLUME * 100.0).contains(&v) {
            v / 100.0
        } else {
            return Err(format!("volume {raw:?} out of range (0..=150%)"));
        }
    } else {
        v
    };
    if ratio > MAX_VOLUME {
        return Err(format!("volume {raw:?} out of range (0..=150%)"));
    }
    Ok(ratio)
}

pub fn parse_on_off(raw: &str, current: bool) -> Result<bool, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Ok(true),
        "off" | "0" | "false" | "no" => Ok(false),
        "toggle" => Ok(!current),
        other => Err(format!("expected on|off|toggle, got {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_validation() {
        assert!(is_valid_slug("midia"));
        assert!(is_valid_slug("jogos_2"));
        assert!(is_valid_slug("a-b"));
        assert!(!is_valid_slug(""));
        assert!(!is_valid_slug("Midia"));
        assert!(!is_valid_slug("a b"));
        assert!(!is_valid_slug("a/b"));
        assert!(!is_valid_slug(&"a".repeat(49)));
    }

    #[test]
    fn glob_and_rules() {
        assert!(glob_match("firefox", "Firefox"));
        assert!(glob_match("fire*", "firefox"));
        assert!(glob_match("*fox", "firefox"));
        assert!(glob_match("f?refox", "firefox"));
        assert!(!glob_match("chrome", "firefox"));

        let rules = vec![
            AppRule {
                match_binary: Some("fire*".into()),
                match_name: None,
                channel: "midia".into(),
            },
            AppRule {
                match_binary: Some("steam".into()),
                match_name: Some("Steam".into()),
                channel: "jogos".into(),
            },
            AppRule {
                match_binary: None,
                match_name: None,
                channel: "x".into(),
            },
        ];
        assert_eq!(match_app(&rules, Some("firefox"), None), Some("midia"));
        assert_eq!(match_app(&rules, Some("steam"), Some("Steam")), Some("jogos"));
        assert_eq!(match_app(&rules, Some("steam"), Some("Other")), None);
        assert_eq!(match_app(&rules, Some("mpv"), Some("mpv")), None);
    }

    #[test]
    fn volume_math() {
        assert!((parse_volume_arg("80").unwrap() - 0.8).abs() < 1e-6);
        assert!((parse_volume_arg("80%").unwrap() - 0.8).abs() < 1e-6);
        assert!((parse_volume_arg("0.8").unwrap() - 0.8).abs() < 1e-6);
        assert!((parse_volume_arg("150").unwrap() - 1.5).abs() < 1e-6);
        assert!((parse_volume_arg("1.5").unwrap() - 1.5).abs() < 1e-6);
        assert!(parse_volume_arg("151").is_err());
        assert!(parse_volume_arg("1.6").is_err());
        assert!(parse_volume_arg("-1").is_err());
        assert!(parse_volume_arg("abc").is_err());
        assert_eq!(format_percent(0.85), "85%");
        assert_eq!(format_percent(1.0), "100%");
        assert_eq!(format_percent(0.0), "0%");
    }

    #[test]
    fn scene_validation() {
        let mut s = builtin_default_scene();
        assert!(validate_scene(&s).is_ok());
        s.channels[0].volume = 2.0;
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.apps.push(AppRule {
            match_binary: Some("mpv".into()),
            match_name: None,
            channel: "nope".into(),
        });
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.channels.push(s.channels[0].clone());
        assert!(validate_scene(&s).is_err());
    }

    #[test]
    fn scene_volume_serializes_cleanly() {
        let mut s = builtin_default_scene();
        s.channels[0].volume = parse_volume_arg("40").unwrap();
        s.channels.push(ChannelConfig {
            id: "midia".into(),
            name: "Mídia".into(),
            target: "auto".into(),
            volume: 0.8,
            mute: false,
        });
        let raw = toml::to_string_pretty(&s).unwrap();
        assert!(raw.contains("volume = 0.4\n"), "raw scene: {raw}");
        assert!(raw.contains("volume = 0.8\n"), "raw scene: {raw}");
        let back: Scene = toml::from_str(&raw).unwrap();
        assert_eq!(back, s);
    }
}
