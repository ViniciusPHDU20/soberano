//! Zero-dependency parser and serializer for Valve text KeyValues (VDF / ACF).
//! Handles `libraryfolders.vdf`, `appmanifest_*.acf`, `loginusers.vdf`,
//! `localconfig.vdf`, and `remotecache.vdf` safely with atomic disk writes.

use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Obj(VdfObj),
}

impl VdfValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            VdfValue::Str(s) => Some(s.as_str()),
            VdfValue::Obj(_) => None,
        }
    }

    pub fn as_obj(&self) -> Option<&VdfObj> {
        match self {
            VdfValue::Obj(o) => Some(o),
            VdfValue::Str(_) => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VdfObj {
    pub entries: Vec<(String, VdfValue)>,
}

impl VdfObj {
    pub fn get(&self, key: &str) -> Option<&VdfValue> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(VdfValue::as_str)
    }

    pub fn get_u64(&self, key: &str) -> Option<u64> {
        self.get_str(key).and_then(|s| s.trim().parse::<u64>().ok())
    }

    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.get_str(key).and_then(|s| s.trim().parse::<u32>().ok())
    }

    pub fn get_obj(&self, key: &str) -> Option<&VdfObj> {
        self.get(key).and_then(VdfValue::as_obj)
    }

    pub fn set_str(&mut self, key: impl Into<String>, val: impl Into<String>) {
        let k = key.into();
        let v = VdfValue::Str(val.into());
        if let Some((_, existing)) = self.entries.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(&k)) {
            *existing = v;
        } else {
            self.entries.push((k, v));
        }
    }

    pub fn set_obj(&mut self, key: impl Into<String>, obj: VdfObj) {
        let k = key.into();
        let v = VdfValue::Obj(obj);
        if let Some((_, existing)) = self.entries.iter_mut().find(|(ek, _)| ek.eq_ignore_ascii_case(&k)) {
            *existing = v;
        } else {
            self.entries.push((k, v));
        }
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        write_obj(&mut out, self, 0);
        out
    }
}

fn escape_vdf_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn write_obj(out: &mut String, obj: &VdfObj, depth: usize) {
    let indent = "\t".repeat(depth);
    for (k, v) in &obj.entries {
        match v {
            VdfValue::Str(s) => {
                out.push_str(&indent);
                out.push('"');
                out.push_str(&escape_vdf_str(k));
                out.push_str("\"\t\t\"");
                out.push_str(&escape_vdf_str(s));
                out.push_str("\"\n");
            }
            VdfValue::Obj(child) => {
                out.push_str(&indent);
                out.push('"');
                out.push_str(&escape_vdf_str(k));
                out.push_str("\"\n");
                out.push_str(&indent);
                out.push_str("{\n");
                write_obj(out, child, depth + 1);
                out.push_str(&indent);
                out.push_str("}\n");
            }
        }
    }
}

struct Lexer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Tok {
    Str(String),
    LBrace,
    RBrace,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        let bytes = src.strip_prefix('\u{feff}').unwrap_or(src).as_bytes();
        Self { bytes, pos: 0 }
    }

    fn skip_ws_and_comments(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == 0 {
                self.pos += 1;
            } else if b == b'/' && self.pos + 1 < self.bytes.len() && self.bytes[self.pos + 1] == b'/' {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn next_tok(&mut self) -> Result<Option<Tok>, String> {
        self.skip_ws_and_comments();
        if self.pos >= self.bytes.len() {
            return Ok(None);
        }
        match self.bytes[self.pos] {
            b'{' => {
                self.pos += 1;
                Ok(Some(Tok::LBrace))
            }
            b'}' => {
                self.pos += 1;
                Ok(Some(Tok::RBrace))
            }
            b'"' => {
                self.pos += 1;
                let mut buf = Vec::new();
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    self.pos += 1;
                    if b == b'"' {
                        return Ok(Some(Tok::Str(String::from_utf8_lossy(&buf).into_owned())));
                    }
                    if b == b'\\' && self.pos < self.bytes.len() {
                        let esc = self.bytes[self.pos];
                        self.pos += 1;
                        match esc {
                            b'n' => buf.push(b'\n'),
                            b't' => buf.push(b'\t'),
                            b'r' => buf.push(b'\r'),
                            b'\\' => buf.push(b'\\'),
                            b'"' => buf.push(b'"'),
                            other => {
                                buf.push(b'\\');
                                buf.push(other);
                            }
                        }
                    } else {
                        buf.push(b);
                    }
                }
                Err("Unterminated VDF string".to_string())
            }
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len() {
                    let b = self.bytes[self.pos];
                    if b.is_ascii_whitespace() || b == b'{' || b == b'}' || b == b'"' {
                        break;
                    }
                    self.pos += 1;
                }
                let s = String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned();
                Ok(Some(Tok::Str(s)))
            }
        }
    }
}

pub fn parse(src: &str) -> Result<VdfObj, String> {
    let mut lex = Lexer::new(src);
    parse_obj(&mut lex, 0)
}

fn parse_obj(lex: &mut Lexer<'_>, depth: usize) -> Result<VdfObj, String> {
    if depth > 64 {
        return Err("VDF nesting exceeds 64 levels".to_string());
    }
    let mut obj = VdfObj::default();
    while let Some(tok) = lex.next_tok()? {
        match tok {
            Tok::RBrace => return Ok(obj),
            Tok::LBrace => return Err("Unexpected '{' without key in VDF".to_string()),
            Tok::Str(key) => {
                let Some(val_tok) = lex.next_tok()? else {
                    return Err(format!("Expected value after VDF key '{key}'"));
                };
                match val_tok {
                    Tok::Str(val) => obj.entries.push((key, VdfValue::Str(val))),
                    Tok::LBrace => {
                        let child = parse_obj(lex, depth + 1)?;
                        obj.entries.push((key, VdfValue::Obj(child)));
                    }
                    Tok::RBrace => {
                        return Err(format!("Unexpected '}}' after VDF key '{key}'"));
                    }
                }
            }
        }
    }
    Ok(obj)
}

pub fn parse_file(path: &Path) -> Result<VdfObj, String> {
    let txt = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&txt)
}

/// Writes a VDF file atomically via sibling temp file + rename so official Steam never sees a partial file.
pub fn write_atomic(path: &Path, obj: &VdfObj) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("vdf.soberano.tmp");
    let data = obj.serialize();
    let mut f = fs::File::create(&tmp).map_err(|e| format!("create {}: {e}", tmp.display()))?;
    f.write_all(data.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_libraryfolders_and_appmanifest() {
        let sample = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/home/user/.local/share/Steam"
		"apps"
		{
			"431960"		"1231658591"
		}
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
		"apps"
		{
			"1361210"		"109932414971"
		}
	}
}
"#;
        let doc = parse(sample).expect("parse vdf");
        let lf = doc.get_obj("libraryfolders").expect("libraryfolders");
        assert_eq!(lf.entries.len(), 2);
        assert_eq!(
            lf.get_obj("1").and_then(|o| o.get_str("path")),
            Some("/mnt/games/SteamLibrary")
        );
        let roundtrip = parse(&doc.serialize()).expect("reparse");
        assert_eq!(doc, roundtrip);
    }

    #[test]
    fn handles_escaped_backslashes_and_comments() {
        let raw = r#"
// Valve app manifest
"AppState"
{
	"appid"		"431960"
	"name"		"Wallpaper Engine"
	"InstallScripts"
	{
		"431961"		"distribution\\bin\\installscript.vdf"
	}
}
"#;
        let doc = parse(raw).expect("parse acf");
        let app = doc.get_obj("AppState").expect("AppState");
        assert_eq!(app.get_u32("appid"), Some(431960));
        assert_eq!(
            app.get_obj("InstallScripts").and_then(|o| o.get_str("431961")),
            Some(r"distribution\bin\installscript.vdf")
        );
    }

    #[test]
    fn tolerates_nul_terminated_valve_pics_buffers() {
        let raw = "\"appinfo\"\n{\n\t\"appid\"\t\"105600\"\n\t\"common\"\n\t{\n\t\t\"name\"\t\"Terraria\"\n\t}\n}\n\0\0";
        let doc = parse(raw).expect("parse nul-terminated PICS VDF");
        let app = doc.get_obj("appinfo").expect("appinfo");
        assert_eq!(
            app.get_obj("common").and_then(|c| c.get_str("name")),
            Some("Terraria")
        );
    }
}
