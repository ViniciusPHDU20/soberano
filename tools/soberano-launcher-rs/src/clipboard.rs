//! Visual clipboard integration over `cliphist` + `wl-copy` with image detection
//! and hex/RGB color swatch parsing.

use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub enum ClipKind {
    Text,
    Image { meta: String },
    Color { hex: String },
}

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub id: String,
    pub preview: String,
    pub kind: ClipKind,
}

pub fn list_entries(limit: usize) -> Result<Vec<ClipEntry>, String> {
    let out = Command::new("cliphist")
        .arg("list")
        .output()
        .map_err(|e| format!("cliphist indisponível: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut entries = Vec::new();
    for line in stdout.lines().take(limit) {
        if let Some(entry) = parse_cliphist_line(line) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

pub fn parse_cliphist_line(line: &str) -> Option<ClipEntry> {
    let (id, rest) = line.split_once('\t')?;
    let id = id.trim().to_string();
    let preview = rest.trim().to_string();
    if id.is_empty() {
        return None;
    }

    let kind = if preview.starts_with("[[ binary data ") && preview.ends_with("]]") {
        let meta = preview
            .trim_start_matches("[[ binary data ")
            .trim_end_matches("]]")
            .trim()
            .to_string();
        ClipKind::Image { meta }
    } else if let Some(hex) = detect_color_hex(&preview) {
        ClipKind::Color { hex }
    } else {
        ClipKind::Text
    };

    Some(ClipEntry { id, preview, kind })
}

/// Detects `#RGB`, `#RRGGBB`, `#RRGGBBAA`, or `rgb(r, g, b)` color literals.
pub fn detect_color_hex(s: &str) -> Option<String> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let b = hex.as_bytes();
            return Some(format!(
                "#{}{}{}{}{}{}",
                b[0] as char,
                b[0] as char,
                b[1] as char,
                b[1] as char,
                b[2] as char,
                b[2] as char
            ));
        }
        if (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(format!("#{}", &hex[..6].to_ascii_uppercase()));
        }
    }
    let lower = t.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if parts.len() == 3 {
            return Some(format!("#{:02X}{:02X}{:02X}", parts[0], parts[1], parts[2]));
        }
    }
    None
}

pub fn decode_entry_bytes(id: &str) -> Option<Vec<u8>> {
    let mut child = Command::new("cliphist")
        .arg("decode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{id}\t");
    }
    let out = child.wait_with_output().ok()?;
    if out.status.success() && !out.stdout.is_empty() {
        Some(out.stdout)
    } else {
        None
    }
}

pub fn copy_entry_async(entry: ClipEntry) {
    let Some(bytes) = decode_entry_bytes(&entry.id) else {
        return;
    };
    let mime = match &entry.kind {
        ClipKind::Image { meta } => {
            let lower = meta.to_ascii_lowercase();
            if lower.contains("png") {
                Some("image/png")
            } else if lower.contains("jpeg") || lower.contains("jpg") {
                Some("image/jpeg")
            } else if lower.contains("webp") {
                Some("image/webp")
            } else {
                Some("image/png")
            }
        }
        _ => None,
    };
    spawn_wl_copy_detached(mime, bytes);
}

pub fn copy_text_async(text: String) {
    spawn_wl_copy_detached(Some("text/plain;charset=utf-8"), text.into_bytes());
}

fn spawn_wl_copy_detached(mime: Option<&'static str>, bytes: Vec<u8>) {
    // Write payload into wl-copy via detached setsid so GTK main loop never deadlocks on clipboard grab
    let mut cmd = Command::new("wl-copy");
    if let Some(m) = mime {
        cmd.args(["--type", m]);
    }
    if let Ok(mut child) = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
                drop(stdin);
                let _ = child.wait();
            });
        }
    }
}

pub fn delete_entry(id: &str) -> bool {
    let Ok(mut child) = Command::new("cliphist")
        .arg("delete")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{id}\t");
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

pub fn wipe_history() -> bool {
    Command::new("cliphist")
        .arg("wipe")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_image_and_color_entries() {
        let img = parse_cliphist_line("42\t[[ binary data 142 KiB png 1920x1080 ]]").unwrap();
        assert_eq!(img.id, "42");
        assert!(matches!(img.kind, ClipKind::Image { .. }));

        let col = parse_cliphist_line("43\t#8cb4e8").unwrap();
        assert!(matches!(col.kind, ClipKind::Color { ref hex } if hex == "#8CB4E8"));

        let rgb = detect_color_hex("rgb(255, 128, 0)").unwrap();
        assert_eq!(rgb, "#FF8000");

        let txt = parse_cliphist_line("44\thello world").unwrap();
        assert!(matches!(txt.kind, ClipKind::Text));
    }
}
