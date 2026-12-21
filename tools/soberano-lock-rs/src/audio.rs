//! Per-theme DSP audio feedback for `soberano-lock-rs` (lock, unlock, error).
//!
//! Resolves `.opus` assets from the lockscreen's OWN resolved theme profile
//! (including external Store themes' `sounds/` directory or any of the 23
//! built-in theme sound packs in `~/dotfiles/sounds/themes/<slug>/`) and plays
//! them non-blockingly via `pw-play -P` with `state.restore-props=false` so
//! WirePlumber stream-restore never silences lock audio.

use crate::theme::ResolvedTheme;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockSound {
    Lock,
    Unlock,
    Error,
    Key,
}

/// Maps built-in Soberano theme ID (`1..=23`) to its exact sound pack directory
/// under `<dotfiles>/sounds/themes/<slug>/`.
pub fn builtin_sound_slug(id: u8) -> &'static str {
    match id {
        1 => "nordic-slate",
        2 => "cyberpunk-glow",
        3 => "catppuccin-velvet",
        4 => "japanese-minimalist",
        5 => "everforest-mist",
        6 => "crimson-eclipse",
        7 => "aurora-soundstage",
        8 => "tokyo-sakura",
        9 => "glassmorphism-frost",
        10 => "rog-cyber-hud",
        11 => "swiss-editorial",
        12 => "retro-terminal",
        13 => "archipelago-float",
        14 => "macos-dock",
        15 => "stealth-dark",
        16 => "blueprint-cyanotype",
        17 => "portal-c137",
        18 => "baphomet-sigil",
        19 => "chronos-astrolabe",
        20 => "radar-sonar",
        21 => "origami-paper",
        22 => "synthwave-tape",
        23 => "biolum-reef",
        _ => "nordic-slate",
    }
}

/// Locates `<dotfiles>/sounds/themes` from the running executable path or `$HOME/dotfiles`.
pub fn resolve_sounds_root(home: &Path) -> PathBuf {
    if let Ok(exe) = env::current_exe().and_then(fs::canonicalize) {
        if let Some(root) = exe.parent().and_then(|d| d.parent()) {
            let cand = root.join("sounds/themes");
            if cand.is_dir() {
                return cand;
            }
        }
    }
    home.join("dotfiles/sounds/themes")
}

/// Resolves the `.opus` file for a lock lifecycle event, preferring an external
/// Store theme's `sounds/` directory, then the resolved theme's built-in pack,
/// and finally `nordic-slate` as a guaranteed fallback.
pub fn resolve_event_file(
    sounds_root: &Path,
    sound_slug: &str,
    ext_dir: Option<&Path>,
    event: LockSound,
) -> Option<PathBuf> {
    let names: &[&str] = match event {
        LockSound::Lock => &["lock.opus"],
        LockSound::Error => &["error.opus"],
        LockSound::Unlock => &["open.opus", "theme.opus"],
        LockSound::Key => &["key.opus", "volume.opus"],
    };

    if let Some(dir) = ext_dir {
        let ext_sounds = dir.join("sounds");
        for name in names {
            let cand = ext_sounds.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    let slug_dir = sounds_root.join(sound_slug);
    for name in names {
        let cand = slug_dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }

    let fallback_dir = sounds_root.join("nordic-slate");
    for name in names {
        let cand = fallback_dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }

    None
}

/// Honors global Soberano sound mute (`~/.config/soberano/sound.conf` `enabled=0`)
/// and explicit env override (`SOBERANO_LOCK_MUTE=1`).
fn is_globally_muted(config_home: &Path) -> bool {
    if env::var("SOBERANO_LOCK_MUTE")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
        .unwrap_or(false)
    {
        return true;
    }
    let conf = config_home.join("soberano/sound.conf");
    let Ok(txt) = fs::read_to_string(&conf) else {
        return false;
    };
    for line in txt.lines() {
        let clean = line.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = clean.split_once('=') {
            if k.trim() == "enabled" && matches!(v.trim(), "0" | "false" | "FALSE") {
                return true;
            }
        }
    }
    false
}

const PW_PLAY_PROPS: &str =
    r#"{"application.name":"soberano-lock-sound","state.restore-props":"false"}"#;

/// Plays the theme's DSP sound asynchronously without blocking rendering or PAM.
/// Uses `spawn()` (detached child) for Unlock so playback finishes even after
/// `soberano-lock-rs` exits immediately upon unlocking the Wayland session.
pub fn play(theme: &ResolvedTheme, event: LockSound) {
    let acfg = &theme.config.audio;
    if !acfg.enabled || acfg.volume <= 0.001 {
        return;
    }
    if matches!(event, LockSound::Key) && !acfg.key_sound {
        return;
    }
    if is_globally_muted(&theme.config_home) {
        return;
    }
    let Some(path) = resolve_event_file(
        &theme.sounds_root,
        &theme.sound_slug,
        theme.sound_ext_dir.as_deref(),
        event,
    ) else {
        return;
    };

    let scale = if matches!(event, LockSound::Key) { 0.68 } else { 1.0 };
    let vol = (acfg.volume * scale).clamp(0.0, 1.0);
    let vol_str = format!("{vol:.2}");
    let path_str = path.to_string_lossy().into_owned();

    if matches!(event, LockSound::Unlock) {
        // Detach immediately so the unlock chime plays out smoothly after process exit.
        spawn_detached_audio(&path_str, &vol_str, vol);
    } else {
        thread::spawn(move || {
            run_audio_blocking(&path_str, &vol_str, vol);
        });
    }
}

fn spawn_detached_audio(sound: &str, vol_str: &str, volume: f32) {
    if Command::new("pw-play")
        .args(["-P", PW_PLAY_PROPS, "--volume", vol_str, sound])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
    {
        return;
    }
    let pa_vol = ((volume * 65536.0) as u32).to_string();
    let _ = Command::new("paplay")
        .args(["--volume", &pa_vol, sound])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn run_audio_blocking(sound: &str, vol_str: &str, volume: f32) {
    if let Ok(st) = Command::new("pw-play")
        .args(["-P", PW_PLAY_PROPS, "--volume", vol_str, sound])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if st.success() {
            return;
        }
        if let Ok(st2) = Command::new("pw-play")
            .args(["-P", PW_PLAY_PROPS, sound])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st2.success() {
                return;
            }
        }
    }

    let pa_vol = ((volume * 65536.0) as u32).to_string();
    if let Ok(st) = Command::new("paplay")
        .args(["--volume", &pa_vol, sound])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        if st.success() {
            return;
        }
    }

    let ff_vol = ((volume * 100.0) as u32).to_string();
    let _ = Command::new("ffplay")
        .args([
            "-nodisp",
            "-autoexit",
            "-loglevel",
            "quiet",
            "-volume",
            &ff_vol,
            sound,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_23_builtin_sound_slugs_are_unique_and_non_empty() {
        let mut set = HashSet::new();
        for id in 1..=23u8 {
            let s = builtin_sound_slug(id);
            assert!(!s.is_empty());
            assert!(set.insert(s), "duplicate sound slug {s}");
        }
        assert_eq!(set.len(), 23);
    }

    #[test]
    fn external_theme_sounds_override_builtin_and_fallback_works() {
        let root = env::temp_dir().join(format!(
            "soberano-lock-audio-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let sounds_root = root.join("sounds");
        let ext_dir = root.join("ext-custom");
        fs::create_dir_all(sounds_root.join("radar-sonar")).unwrap();
        fs::create_dir_all(sounds_root.join("nordic-slate")).unwrap();
        fs::create_dir_all(ext_dir.join("sounds")).unwrap();

        fs::write(sounds_root.join("radar-sonar/lock.opus"), b"sonar-lock").unwrap();
        fs::write(sounds_root.join("radar-sonar/open.opus"), b"sonar-open").unwrap();
        fs::write(sounds_root.join("radar-sonar/key.opus"), b"sonar-key").unwrap();
        fs::write(sounds_root.join("nordic-slate/error.opus"), b"nordic-err").unwrap();
        fs::write(ext_dir.join("sounds/lock.opus"), b"ext-lock").unwrap();

        // External lock.opus wins over built-in
        let p_lock = resolve_event_file(&sounds_root, "radar-sonar", Some(&ext_dir), LockSound::Lock).unwrap();
        assert_eq!(p_lock, ext_dir.join("sounds/lock.opus"));

        // Built-in open.opus and key.opus win when external doesn't ship them
        let p_unlock = resolve_event_file(&sounds_root, "radar-sonar", Some(&ext_dir), LockSound::Unlock).unwrap();
        assert_eq!(p_unlock, sounds_root.join("radar-sonar/open.opus"));

        let p_key = resolve_event_file(&sounds_root, "radar-sonar", Some(&ext_dir), LockSound::Key).unwrap();
        assert_eq!(p_key, sounds_root.join("radar-sonar/key.opus"));

        // Nordic fallback wins when neither external nor theme has error.opus
        let p_err = resolve_event_file(&sounds_root, "radar-sonar", Some(&ext_dir), LockSound::Error).unwrap();
        assert_eq!(p_err, sounds_root.join("nordic-slate/error.opus"));

        let _ = fs::remove_dir_all(&root);
    }
}
