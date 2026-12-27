// language: Rust, file: src/model.rs, target: soberano-audiod-rs
// Data model: config, scenes, channel/app rules and wpctl-compatible volume math.

use serde::{Deserialize, Serialize};

/// Maximum volume ratio (150%), matching `wpctl set-volume` and WirePlumber.
pub const MAX_VOLUME: f32 = 1.5;
/// Prefix of every virtual channel node created by this daemon.
pub const CHANNEL_NODE_PREFIX: &str = "soberano.channel.";
/// Prefix of every virtual microphone source node created by this daemon.
pub const MIC_NODE_PREFIX: &str = "soberano.mic.";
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
    /// Automatic profiles: when the physical default sink/source pair matches, load the scene.
    #[serde(default)]
    pub profiles: Vec<ProfileConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub default_scene: String,
    pub restore_last_scene: bool,
    pub autosave_scene: bool,
    pub default_sink_mode: DefaultSinkMode,
    pub sample_rate: u32,
    /// Remember the last channel an app was routed to and reuse it for new streams.
    pub remember_last_channel: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_scene: "default".to_string(),
            restore_last_scene: true,
            autosave_scene: false,
            default_sink_mode: DefaultSinkMode::Hardware,
            sample_rate: 48_000,
            remember_last_channel: false,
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
    pub mics: Vec<MicConfig>,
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

/// Virtual microphone source (`Audio/Source/Virtual` + `monitor.passthrough=true`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MicConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Primary source feeding the virtual mic: `auto` (default physical source), a physical
    /// source node.name, or a channel (`soberano.channel.<id>` or the channel id).
    #[serde(default = "default_target")]
    pub source: String,
    /// Extra sources mixed into the same virtual mic inputs (physical source node.name or
    /// channel id/node.name). Multiple links into an input port are summed by PipeWire.
    #[serde(default)]
    pub mix: Vec<String>,
    #[serde(default = "default_volume", serialize_with = "serialize_volume")]
    pub volume: f32,
    #[serde(default)]
    pub mute: bool,
}

impl MicConfig {
    pub fn node_name(&self) -> String {
        format!("{MIC_NODE_PREFIX}{}", self.id)
    }
}

/// Automatic scene profile matched against the physical default sink/source node names.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProfileConfig {
    pub scene: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sink: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default)]
    pub priority: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_binary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_name: Option<String>,
    pub channel: String,
    /// Higher priority wins; ties keep scene order.
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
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
        mics: vec![MicConfig {
            id: "mic".to_string(),
            name: "Microfone".to_string(),
            source: "auto".to_string(),
            mix: Vec::new(),
            volume: 1.0,
            mute: false,
        }],
        apps: Vec::new(),
    }
}

/// Strip PipeWire/WirePlumber numeric disambiguation suffixes (e.g. `.2`, `.99`)
/// from hardware node names (`alsa_output.usb-foo.analog-stereo.99` ->
/// `alsa_output.usb-foo.analog-stereo`) so pinned targets survive USB re-enumeration.
pub fn strip_pw_node_suffix(name: &str) -> &str {
    let is_hw = name.starts_with("alsa_output.")
        || name.starts_with("alsa_input.")
        || name.starts_with("bluez_output.")
        || name.starts_with("bluez_input.");
    if !is_hw {
        return name;
    }
    if let Some((head, tail)) = name.rsplit_once('.') {
        if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    name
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
    for (i, p) in cfg.profiles.iter().enumerate() {
        if !is_valid_slug(&p.scene) {
            return Err(format!(
                "profiles[{i}]: scene must be a slug ([a-z0-9_-]+), got {:?}",
                p.scene
            ));
        }
        let has_matcher = p
            .sink
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
            || p
                .source
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
        if !has_matcher {
            return Err(format!("profiles[{i}]: needs sink and/or source glob"));
        }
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
    let mut seen_mics = std::collections::HashSet::new();
    for mic in &scene.mics {
        if !is_valid_slug(&mic.id) {
            return Err(format!("mic id must be a slug ([a-z0-9_-]+), got {:?}", mic.id));
        }
        if !seen_mics.insert(mic.id.as_str()) {
            return Err(format!("duplicate mic id {:?}", mic.id));
        }
        if mic.source.trim().is_empty() {
            return Err(format!("mic {:?}: source cannot be empty", mic.id));
        }
        let mut seen_mix = std::collections::HashSet::new();
        for extra in &mic.mix {
            let trimmed = extra.trim();
            if trimmed.is_empty() {
                return Err(format!("mic {:?}: mix source cannot be empty", mic.id));
            }
            if !seen_mix.insert(trimmed) {
                return Err(format!(
                    "mic {:?}: duplicate mix source {:?}",
                    mic.id, extra
                ));
            }
        }
        if !mic.volume.is_finite() || mic.volume < 0.0 || mic.volume > MAX_VOLUME {
            return Err(format!(
                "mic {:?}: volume must be within 0.0..={MAX_VOLUME}, got {}",
                mic.id, mic.volume
            ));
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

/// Best enabled matching rule: highest `priority`, ties keep scene order.
pub fn match_app_rule<'a>(
    rules: &'a [AppRule],
    binary: Option<&str>,
    app_name: Option<&str>,
) -> Option<&'a AppRule> {
    let mut best: Option<&AppRule> = None;
    for rule in rules {
        if !rule.enabled || !app_rule_matches(rule, binary, app_name) {
            continue;
        }
        match best {
            None => best = Some(rule),
            Some(b) if rule.priority > b.priority => best = Some(rule),
            _ => {}
        }
    }
    best
}

/// Best matching rule's channel id (priority, then scene order).
pub fn match_app<'a>(
    rules: &'a [AppRule],
    binary: Option<&str>,
    app_name: Option<&str>,
) -> Option<&'a str> {
    match_app_rule(rules, binary, app_name).map(|r| r.channel.as_str())
}

/// Stable per-app key used by manual overrides and last-channel memory.
pub fn app_identity(binary: Option<&str>, app_name: Option<&str>) -> Option<String> {
    let raw = binary
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| app_name.map(str::trim).filter(|s| !s.is_empty()))?;
    Some(raw.to_ascii_lowercase())
}

/// A profile matches when every present matcher matches (AND); empty profiles never match.
pub fn profile_matches(
    profile: &ProfileConfig,
    sink: Option<&str>,
    source: Option<&str>,
) -> bool {
    let sink_pat = profile.sink.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let source_pat = profile.source.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if sink_pat.is_none() && source_pat.is_none() {
        return false;
    }
    let sink_ok = match sink_pat {
        None => true,
        Some(pat) => sink.map(|s| glob_match(pat, s)).unwrap_or(false),
    };
    let source_ok = match source_pat {
        None => true,
        Some(pat) => source.map(|s| glob_match(pat, s)).unwrap_or(false),
    };
    sink_ok && source_ok
}

/// Best matching profile: highest priority, ties keep config order.
pub fn match_profile<'a>(
    profiles: &'a [ProfileConfig],
    sink: Option<&str>,
    source: Option<&str>,
) -> Option<&'a ProfileConfig> {
    let mut best: Option<&ProfileConfig> = None;
    for p in profiles {
        if !profile_matches(p, sink, source) {
            continue;
        }
        match best {
            None => best = Some(p),
            Some(b) if p.priority > b.priority => best = Some(p),
            _ => {}
        }
    }
    best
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
                priority: 0,
                enabled: true,
            },
            AppRule {
                match_binary: Some("steam".into()),
                match_name: Some("Steam".into()),
                channel: "jogos".into(),
                priority: 0,
                enabled: true,
            },
            AppRule {
                match_binary: None,
                match_name: None,
                channel: "x".into(),
                priority: 0,
                enabled: true,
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
            priority: 0,
            enabled: true,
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

    #[test]
    fn app_rule_priority_and_enabled() {
        let mk = |bin: &str, ch: &str, prio: i32, enabled: bool| AppRule {
            match_binary: Some(bin.into()),
            match_name: None,
            channel: ch.into(),
            priority: prio,
            enabled,
        };
        let rules = vec![
            mk("fire*", "baixo", 0, true),
            mk("firefox", "alto", 10, true),
            mk("*", "desligado", 99, false),
        ];
        assert_eq!(match_app(&rules, Some("firefox"), None), Some("alto"));
        assert_eq!(match_app(&rules, Some("firebird"), None), Some("baixo"));
        // Ties keep scene order.
        let tie = vec![mk("fire*", "primeiro", 5, true), mk("firefox", "segundo", 5, true)];
        assert_eq!(match_app(&tie, Some("firefox"), None), Some("primeiro"));
        assert_eq!(app_identity(Some("Firefox"), Some("Mozilla")), Some("firefox".into()));
        assert_eq!(app_identity(None, Some("Spotify")), Some("spotify".into()));
        assert_eq!(app_identity(Some(""), Some("  ")), None);
    }

    #[test]
    fn profile_matching_and_validation() {
        let profiles = vec![
            ProfileConfig {
                scene: "fone".into(),
                sink: Some("*usb*".into()),
                source: None,
                priority: 5,
            },
            ProfileConfig {
                scene: "hdmi".into(),
                sink: Some("alsa_output.pci*hdmi*".into()),
                source: Some("*fifine*".into()),
                priority: 1,
            },
        ];
        assert_eq!(
            match_profile(&profiles, Some("alsa_output.usb-headset"), None).map(|p| p.scene.as_str()),
            Some("fone")
        );
        assert_eq!(
            match_profile(&profiles, Some("alsa_output.pci-0000.hdmi-stereo"), Some("alsa_input.usb-fifine"))
                .map(|p| p.scene.as_str()),
            Some("hdmi")
        );
        assert_eq!(match_profile(&profiles, Some("alsa_output.pci-0000.hdmi-stereo"), None), None);
        assert_eq!(match_profile(&profiles, None, None), None);
        let mut cfg = Config::default();
        cfg.profiles.push(ProfileConfig {
            scene: "fone".into(),
            sink: Some("usb*".into()),
            source: None,
            priority: 0,
        });
        assert!(validate_config(&cfg).is_ok());
        cfg.profiles.push(ProfileConfig {
            scene: "vazio".into(),
            sink: None,
            source: None,
            priority: 0,
        });
        assert!(validate_config(&cfg).is_err());
    }

    #[test]
    fn mic_validation_and_node_name() {
        let mut s = builtin_default_scene();
        assert_eq!(s.mics[0].node_name(), "soberano.mic.mic");
        assert!(validate_scene(&s).is_ok());
        s.mics.push(MicConfig {
            id: "mic".into(),
            name: "dup".into(),
            source: "auto".into(),
            mix: Vec::new(),
            volume: 1.0,
            mute: false,
        });
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.mics[0].volume = 2.0;
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.mics[0].source = "  ".into();
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.mics[0].mix = vec!["soberano.channel.mix".into(), "alsa_input.usb".into()];
        assert!(validate_scene(&s).is_ok());
        s.mics[0].mix.push("alsa_input.usb".into());
        assert!(validate_scene(&s).is_err());
        let mut s = builtin_default_scene();
        s.mics[0].mix = vec!["  ".into()];
        assert!(validate_scene(&s).is_err());
    }

    #[test]
    fn strip_pw_node_suffix_handles_usb_renumbering_safely() {
        assert_eq!(
            strip_pw_node_suffix("alsa_output.usb-3142_fifine_Microphone-00.analog-stereo.99"),
            "alsa_output.usb-3142_fifine_Microphone-00.analog-stereo"
        );
        assert_eq!(
            strip_pw_node_suffix("alsa_input.usb-Jieli_Captain_400-00.mono-fallback.2"),
            "alsa_input.usb-Jieli_Captain_400-00.mono-fallback"
        );
        assert_eq!(
            strip_pw_node_suffix("alsa_output.pci-0000_01_00.1.hdmi-stereo"),
            "alsa_output.pci-0000_01_00.1.hdmi-stereo"
        );
        assert_eq!(
            strip_pw_node_suffix("bluez_output.AA_BB_CC.1"),
            "bluez_output.AA_BB_CC"
        );
        assert_eq!(
            strip_pw_node_suffix("soberano.channel.mix"),
            "soberano.channel.mix"
        );
    }
}
