//! Ferramentas power-user puras: renomeação em lote, uso de disco, busca
//! avançada, comparação de pastas, metadados ricos (ELF + ffprobe) e
//! montagem de servidores remotos via gio.

use crate::fs_model::{human_size, natural_cmp, FileEntry, FileKind};
use crate::fs_ops::{command_exists, validate_entry_name};
use regex::RegexBuilder;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn is_pseudo_fs(path: &Path) -> bool {
    matches!(path.to_str(), Some("/proc" | "/sys" | "/dev" | "/run"))
}

fn split_compound_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.zst", ".tar.xz", ".tar.bz2"] {
        if lower.ends_with(compound) && name.len() > compound.len() {
            let cut = name.len() - compound.len();
            return (&name[..cut], &name[cut + 1..]);
        }
    }
    if let Some(dot) = name.rfind('.') {
        if dot > 0 && dot + 1 < name.len() {
            return (&name[..dot], &name[dot + 1..]);
        }
    }
    (name, "")
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

// ---------------------------------------------------------------------------
// 1. Renomeação em Lote (Bulk Rename)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseMode {
    Unchanged,
    Lower,
    Upper,
    Title,
}

#[derive(Clone, Debug)]
pub struct BulkRenameSpec {
    pub find: String,
    pub replace: String,
    pub use_regex: bool,
    pub case_insensitive: bool,
    pub prefix: String,
    pub suffix: String,
    pub case_mode: CaseMode,
    pub counter_start: Option<u32>,
    pub counter_pad: u8,
    pub preserve_ext: bool,
}

#[derive(Clone, Debug)]
pub struct RenamePreviewRow {
    pub src: PathBuf,
    pub old_name: String,
    pub new_name: String,
    pub dst: PathBuf,
    pub changed: bool,
    pub error: Option<String>,
}

fn apply_case_mode(value: &str, mode: CaseMode) -> String {
    match mode {
        CaseMode::Unchanged => value.to_string(),
        CaseMode::Lower => value.to_lowercase(),
        CaseMode::Upper => value.to_uppercase(),
        CaseMode::Title => value
            .split(' ')
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => {
                        let mut s = first.to_uppercase().collect::<String>();
                        s.extend(chars.flat_map(|c| c.to_lowercase()));
                        s
                    }
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Expande um template com placeholders `{name}`, `{n}` e `{ext}`.
fn expand_template(template: &str, stem: &str, ext: &str, counter: Option<&str>) -> String {
    let mut out = template.to_string();
    out = out.replace("{name}", stem);
    out = out.replace("{ext}", ext);
    if let Some(c) = counter {
        out = out.replace("{n}", c);
    }
    out
}

fn counter_text(start: u32, idx: usize, pad: u8) -> String {
    let value = start.saturating_add(idx as u32);
    let width = pad.max(1) as usize;
    format!("{value:0width$}")
}

/// Normaliza backreferences numéricas `$1_texto` -> `${1}_texto` para que usuários
/// possam combinar grupos numéricos com `_` ou `{n}` sem cair na regra de nome do crate `regex`.
fn normalize_numeric_backrefs(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'$' {
                out.push_str("$$");
                i += 2;
                continue;
            }
            if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if end < bytes.len() && (bytes[end] == b'_' || bytes[end].is_ascii_alphabetic()) {
                    out.push_str("${");
                    out.push_str(&s[start..end]);
                    out.push('}');
                    i = end;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn build_new_name(old_name: &str, spec: &BulkRenameSpec, idx: usize) -> Result<String, String> {
    let (stem_orig, ext_orig) = if spec.preserve_ext {
        split_compound_ext(old_name)
    } else {
        (old_name, "")
    };

    let counter_active = spec.counter_start.is_some();
    let placeholder_in_templates = spec.prefix.contains("{n}")
        || spec.suffix.contains("{n}")
        || spec.replace.contains("{n}");
    let fallback_counter = if counter_active && !placeholder_in_templates {
        let start = spec.counter_start.unwrap_or(0);
        Some(counter_text(start, idx, spec.counter_pad))
    } else {
        None
    };
    let counter_for_placeholders = spec
        .counter_start
        .map(|start| counter_text(start, idx, spec.counter_pad));

    let mut working = stem_orig.to_string();
    if !spec.find.is_empty() {
        if spec.use_regex {
            let re = RegexBuilder::new(&spec.find)
                .case_insensitive(spec.case_insensitive)
                .build()
                .map_err(|e| format!("Regex inválida: {e}"))?;
            let replacement = expand_template(
                &normalize_numeric_backrefs(&spec.replace),
                &working,
                ext_orig,
                counter_for_placeholders.as_deref(),
            );
            working = re.replace_all(&working, replacement.as_str()).into_owned();
        } else {
            let replacement = expand_template(&spec.replace, &working, ext_orig, counter_for_placeholders.as_deref());
            if spec.case_insensitive {
                let re = RegexBuilder::new(&regex::escape(&spec.find))
                    .case_insensitive(true)
                    .build()
                    .map_err(|e| format!("Regex inválida: {e}"))?;
                working = re
                    .replace_all(&working, regex::NoExpand(&replacement))
                    .into_owned();
            } else {
                working = working.replace(&spec.find, &replacement);
            }
        }
    } else {
        // Mesmo sem `find`, placeholders em replace não fazem sentido; mantém stem.
    }

    working = apply_case_mode(&working, spec.case_mode);

    let prefix = expand_template(&spec.prefix, &working, ext_orig, counter_for_placeholders.as_deref());
    let suffix = expand_template(&spec.suffix, &working, ext_orig, counter_for_placeholders.as_deref());

    let mut result = format!("{prefix}{working}{suffix}");
    if let Some(counter) = fallback_counter {
        result.push('_');
        result.push_str(&counter);
    }
    if !ext_orig.is_empty() {
        result.push('.');
        result.push_str(ext_orig);
    }
    Ok(result)
}

pub fn preview_bulk_rename(
    paths: &[PathBuf],
    spec: &BulkRenameSpec,
) -> Result<Vec<RenamePreviewRow>, String> {
    if spec.use_regex && !spec.find.is_empty() {
        RegexBuilder::new(&spec.find)
            .case_insensitive(spec.case_insensitive)
            .build()
            .map_err(|e| format!("Regex inválida: {e}"))?;
    }

    let mut rows = Vec::with_capacity(paths.len());
    let mut src_set: HashSet<PathBuf> = HashSet::new();
    for p in paths {
        src_set.insert(p.clone());
    }

    // Conta destinos por pasta para detectar colisões no mesmo lote.
    let mut dest_counts: HashMap<PathBuf, usize> = HashMap::new();

    for (idx, src) in paths.iter().enumerate() {
        let old_name = match src.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => {
                rows.push(RenamePreviewRow {
                    src: src.clone(),
                    old_name: String::new(),
                    new_name: String::new(),
                    dst: src.clone(),
                    changed: false,
                    error: Some("Caminho sem nome de arquivo.".to_string()),
                });
                continue;
            }
        };
        let parent = src.parent().unwrap_or_else(|| Path::new("/"));
        let computed = build_new_name(&old_name, spec, idx);
        let mut error: Option<String> = None;
        let new_name = match computed {
            Ok(raw) => match validate_entry_name(&raw) {
                Ok(valid) => valid.to_string(),
                Err(e) => {
                    error = Some(e);
                    raw.trim().to_string()
                }
            },
            Err(e) => {
                error = Some(e);
                old_name.clone()
            }
        };
        let dst = parent.join(&new_name);
        *dest_counts.entry(dst.clone()).or_insert(0) += 1;
        rows.push(RenamePreviewRow {
            src: src.clone(),
            old_name,
            new_name,
            dst,
            changed: false,
            error,
        });
    }

    for row in &mut rows {
        if row.error.is_none() {
            let parent = row.src.parent().unwrap_or_else(|| Path::new("/"));
            let mut errs: Vec<String> = Vec::new();
            if let Some(count) = dest_counts.get(&row.dst) {
                if *count > 1 {
                    errs.push(format!("Colisão no lote: '{}' é destino de múltiplos itens.", row.new_name));
                }
            }
            if row.dst != row.src && !src_set.contains(&row.dst) && fs::symlink_metadata(&row.dst).is_ok() {
                errs.push(format!("Já existe um item chamado '{}' em '{}'.", row.new_name, parent.display()));
            }
            if !errs.is_empty() {
                row.error = Some(errs.join(" "));
            }
        }
        row.changed = row.error.is_none() && row.dst != row.src;
    }
    Ok(rows)
}

fn unique_temp_path(parent: &Path, src_name: &str, index: usize) -> PathBuf {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..1000u32 {
        let candidate = parent.join(format!(
            ".soberano-rename-{pid}-{nanos}-{index}-{attempt}-{src_name}.tmp"
        ));
        if fs::symlink_metadata(&candidate).is_err() {
            return candidate;
        }
    }
    parent.join(format!(".soberano-rename-fallback-{pid}-{index}.tmp"))
}

pub fn apply_bulk_rename(rows: &[RenamePreviewRow]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if let Some(bad) = rows.iter().find(|r| r.error.is_some()) {
        return Err(format!(
            "Renomeação recusada: '{}' tem erro: {}",
            bad.old_name,
            bad.error.clone().unwrap_or_default()
        ));
    }

    let active: Vec<(usize, &RenamePreviewRow)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.changed)
        .collect();
    if active.is_empty() {
        return Ok(Vec::new());
    }

    let mut temp_assignments: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(active.len());
    for (pos, (_, row)) in active.iter().enumerate() {
        let parent = row.src.parent().unwrap_or_else(|| Path::new("/"));
        let temp = unique_temp_path(parent, &row.old_name, pos);
        if let Err(e) = fs::rename(&row.src, &temp) {
            // Rollback: devolve os já movidos para o temp à origem, em ordem reversa.
            for (orig_src, moved_temp) in temp_assignments.iter().rev() {
                let _ = fs::rename(moved_temp, orig_src);
            }
            return Err(format!(
                "Falha na fase 1 ao mover '{}' para temporário: {e}",
                row.src.display()
            ));
        }
        temp_assignments.push((row.src.clone(), temp));
    }

    // Fase 2: temp -> destino. Em caso de falha, desfaz tudo (dst->temp, temp->src).
    let mut done: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(active.len());
    for (idx, (_, row)) in active.iter().enumerate() {
        let temp = &temp_assignments[idx].1;
        if let Err(e) = fs::rename(temp, &row.dst) {
            for (orig_src, orig_temp, final_dst) in done.iter().rev() {
                let _ = fs::rename(final_dst, orig_temp);
                let _ = fs::rename(orig_temp, orig_src);
            }
            for (orig_src, orig_temp) in temp_assignments[idx..].iter() {
                if fs::symlink_metadata(orig_temp).is_ok() {
                    let _ = fs::rename(orig_temp, orig_src);
                }
            }
            return Err(format!(
                "Falha ao finalizar renomeação de '{}' para '{}': {e}; alterações revertidas.",
                row.src.display(),
                row.dst.display()
            ));
        }
        done.push((row.src.clone(), temp.clone(), row.dst.clone()));
    }

    Ok(rows
        .iter()
        .filter(|r| r.changed)
        .map(|r| (r.src.clone(), r.dst.clone()))
        .collect())
}

// ---------------------------------------------------------------------------
// 2. Analisador de Uso de Disco
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct UsageNode {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub files: usize,
    pub dirs: usize,
    pub is_dir: bool,
    pub fraction: f64,
}

#[derive(Clone, Debug)]
pub struct DirUsageReport {
    pub root: PathBuf,
    pub total_bytes: u64,
    pub total_files: usize,
    pub total_dirs: usize,
    pub children: Vec<UsageNode>,
    pub top_files: Vec<(PathBuf, u64)>,
}

struct UsageAccum {
    bytes: u64,
    files: usize,
    dirs: usize,
}

fn record_top_file(top: &mut Vec<(PathBuf, u64)>, path: &Path, size: u64) {
    if top.len() < 15 {
        top.push((path.to_path_buf(), size));
        top.sort_by(|a, b| b.1.cmp(&a.1));
    } else if let Some(last) = top.last() {
        if size > last.1 {
            top.pop();
            top.push((path.to_path_buf(), size));
            top.sort_by(|a, b| b.1.cmp(&a.1));
        }
    }
}

fn walk_usage(path: &Path, root_dev: u64, cancel: &AtomicBool, top: &mut Vec<(PathBuf, u64)>) -> UsageAccum {
    let mut acc = UsageAccum {
        bytes: 0,
        files: 0,
        dirs: 0,
    };
    if cancel.load(Ordering::Relaxed) {
        return acc;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return acc;
    };
    if meta.file_type().is_symlink() || meta.dev() != root_dev {
        return acc;
    }
    if meta.is_dir() {
        let Ok(rd) = fs::read_dir(path) else {
            return acc;
        };
        for dent in rd.flatten() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let child = dent.path();
            if is_pseudo_fs(&child) {
                continue;
            }
            let Ok(cmeta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if cmeta.file_type().is_symlink() || cmeta.dev() != root_dev {
                continue;
            }
            if cmeta.is_dir() {
                let sub = walk_usage(&child, root_dev, cancel, top);
                acc.bytes = acc.bytes.saturating_add(sub.bytes);
                acc.files = acc.files.saturating_add(sub.files);
                acc.dirs = acc.dirs.saturating_add(sub.dirs).saturating_add(1);
            } else {
                let size = cmeta.len();
                acc.bytes = acc.bytes.saturating_add(size);
                acc.files = acc.files.saturating_add(1);
                record_top_file(top, &child, size);
            }
        }
    }
    acc
}

pub fn analyze_dir_usage(root: &Path, cancel: &AtomicBool) -> Result<DirUsageReport, String> {
    let root_meta = fs::symlink_metadata(root)
        .map_err(|e| format!("Falha ao ler '{}': {e}", root.display()))?;
    if !root_meta.is_dir() || root_meta.file_type().is_symlink() {
        return Err("O caminho informado não é um diretório válido.".to_string());
    }
    let root_dev = root_meta.dev();
    let mut top_files: Vec<(PathBuf, u64)> = Vec::new();
    let mut children: Vec<UsageNode> = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut total_dirs = 0usize;

    let Ok(rd) = fs::read_dir(root) else {
        return Err(format!("Falha ao listar '{}'.", root.display()));
    };
    for dent in rd.flatten() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let child = dent.path();
        if is_pseudo_fs(&child) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&child) else {
            continue;
        };
        if meta.file_type().is_symlink() || meta.dev() != root_dev {
            continue;
        }
        let name = child
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| child.display().to_string());
        if meta.is_dir() {
            let sub = walk_usage(&child, root_dev, cancel, &mut top_files);
            let bytes = sub.bytes;
            let files = sub.files;
            let dirs = sub.dirs;
            total_bytes = total_bytes.saturating_add(bytes);
            total_files = total_files.saturating_add(files);
            total_dirs = total_dirs.saturating_add(dirs).saturating_add(1);
            children.push(UsageNode {
                path: child,
                name,
                bytes,
                files,
                dirs,
                is_dir: true,
                fraction: 0.0,
            });
        } else {
            let size = meta.len();
            total_bytes = total_bytes.saturating_add(size);
            total_files = total_files.saturating_add(1);
            record_top_file(&mut top_files, &child, size);
            children.push(UsageNode {
                path: child,
                name,
                bytes: size,
                files: 0,
                dirs: 0,
                is_dir: false,
                fraction: 0.0,
            });
        }
    }

    for node in &mut children {
        node.fraction = if total_bytes > 0 {
            (node.bytes as f64 / total_bytes as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    children.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    top_files.sort_by(|a, b| b.1.cmp(&a.1));

    Ok(DirUsageReport {
        root: root.to_path_buf(),
        total_bytes,
        total_files,
        total_dirs,
        children,
        top_files,
    })
}

// ---------------------------------------------------------------------------
// 3. Busca Avançada
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct SearchFilter {
    pub name_query: String,
    pub content_query: String,
    pub min_size_bytes: Option<u64>,
    pub max_size_bytes: Option<u64>,
    pub modified_within_days: Option<u32>,
    pub kind: Option<FileKind>,
    pub case_insensitive: bool,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub entry: FileEntry,
    pub snippet: Option<String>,
    pub line_number: Option<usize>,
}

fn contains_query(haystack: &str, needle: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        haystack.to_lowercase().contains(&needle.to_lowercase())
    } else {
        haystack.contains(needle)
    }
}

fn file_matches_content(
    path: &Path,
    query: &str,
    case_insensitive: bool,
) -> Option<(String, usize)> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let data = fs::read(path).ok()?;
    let probe_len = data.len().min(4096);
    if data[..probe_len].contains(&0u8) {
        return None;
    }
    let text = String::from_utf8_lossy(&data);
    for (idx, line) in text.lines().enumerate() {
        if contains_query(line, query, case_insensitive) {
            let clean = line.trim();
            return Some((truncate_chars(clean, 140), idx + 1));
        }
    }
    None
}

pub fn search_files_advanced(
    root: &Path,
    filter: &SearchFilter,
    show_hidden: bool,
    max_results: usize,
    cancel: &AtomicBool,
) -> Vec<SearchHit> {
    let mut out = Vec::new();
    if max_results == 0 {
        return out;
    }
    let name_q = filter.name_query.trim().to_string();
    let content_q = filter.content_query.trim().to_string();
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let max_age_secs = filter
        .modified_within_days
        .map(|days| (days as i64).saturating_mul(86_400));

    let mut queue: VecDeque<(PathBuf, u8)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), 0u8));

    while let Some((dir, depth)) = queue.pop_front() {
        if cancel.load(Ordering::Relaxed) || out.len() >= max_results {
            break;
        }
        if depth > 14 {
            continue;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for dent in rd.flatten() {
            if cancel.load(Ordering::Relaxed) || out.len() >= max_results {
                break;
            }
            let path = dent.path();
            let Some(name_os) = path.file_name() else {
                continue;
            };
            let name = name_os.to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let is_dir = meta.is_dir();
            if is_dir {
                if is_pseudo_fs(&path) {
                    continue;
                }
                queue.push_back((path, depth + 1));
                continue;
            }

            let Some(entry) = FileEntry::from_path(path.clone()) else {
                continue;
            };
            if let Some(kind) = filter.kind {
                if entry.kind != kind {
                    continue;
                }
            }
            if let Some(min) = filter.min_size_bytes {
                if entry.size < min {
                    continue;
                }
            }
            if let Some(max) = filter.max_size_bytes {
                if entry.size > max {
                    continue;
                }
            }
            if let Some(max_age) = max_age_secs {
                if now_secs.saturating_sub(entry.modified_secs) > max_age {
                    continue;
                }
            }
            if !name_q.is_empty() && !contains_query(&entry.name, &name_q, filter.case_insensitive) {
                continue;
            }

            let mut snippet = None;
            let mut line_number = None;
            if !content_q.is_empty() {
                match file_matches_content(&path, &content_q, filter.case_insensitive) {
                    Some((snip, line)) => {
                        snippet = Some(snip);
                        line_number = Some(line);
                    }
                    None => continue,
                }
            }
            out.push(SearchHit {
                entry,
                snippet,
                line_number,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 4. Comparação de Pastas
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffStatus {
    OnlyLeft,
    OnlyRight,
    NewerLeft,
    NewerRight,
    DifferentSize,
    Identical,
}

#[derive(Clone, Debug)]
pub struct DiffRow {
    pub name: String,
    pub status: DiffStatus,
    pub left: Option<FileEntry>,
    pub right: Option<FileEntry>,
}

fn read_direct_entries(dir: &Path, show_hidden: bool) -> Result<HashMap<String, FileEntry>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("Falha ao listar '{}': {e}", dir.display()))?;
    let mut map = HashMap::new();
    for dent in rd.flatten() {
        let path = dent.path();
        let Some(name_os) = path.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if let Some(entry) = FileEntry::from_path(path) {
            map.insert(name, entry);
        }
    }
    Ok(map)
}

pub fn compare_directories(
    left_dir: &Path,
    right_dir: &Path,
    show_hidden: bool,
) -> Result<Vec<DiffRow>, String> {
    let left = read_direct_entries(left_dir, show_hidden)?;
    let right = read_direct_entries(right_dir, show_hidden)?;
    let mut names: HashSet<String> = HashSet::new();
    names.extend(left.keys().cloned());
    names.extend(right.keys().cloned());

    let mut rows: Vec<DiffRow> = Vec::with_capacity(names.len());
    for name in names {
        let l = left.get(&name).cloned();
        let r = right.get(&name).cloned();
        let status = match (&l, &r) {
            (Some(_), None) => DiffStatus::OnlyLeft,
            (None, Some(_)) => DiffStatus::OnlyRight,
            (Some(le), Some(re)) => {
                if le.is_dir && re.is_dir {
                    if le.modified_secs > re.modified_secs {
                        DiffStatus::NewerLeft
                    } else if re.modified_secs > le.modified_secs {
                        DiffStatus::NewerRight
                    } else {
                        DiffStatus::Identical
                    }
                } else if le.size != re.size || le.is_dir != re.is_dir {
                    DiffStatus::DifferentSize
                } else if le.modified_secs > re.modified_secs {
                    DiffStatus::NewerLeft
                } else if re.modified_secs > le.modified_secs {
                    DiffStatus::NewerRight
                } else {
                    DiffStatus::Identical
                }
            }
            (None, None) => unreachable!(),
        };
        rows.push(DiffRow {
            name,
            status,
            left: l,
            right: r,
        });
    }

    rows.sort_by(|a, b| {
        let a_same = a.status == DiffStatus::Identical;
        let b_same = b.status == DiffStatus::Identical;
        a_same
            .cmp(&b_same)
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(rows)
}

// ---------------------------------------------------------------------------
// 5. Metadados Ricos (ELF/AppImage + ffprobe)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct RichMetadata {
    pub summary_lines: Vec<(String, String)>,
}

impl RichMetadata {
    fn push(&mut self, key: &str, value: impl Into<String>) {
        let value = value.into();
        if !value.trim().is_empty() {
            self.summary_lines.push((key.to_string(), value));
        }
    }
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_endian(bytes: &[u8], off: usize, le: bool) -> Option<u32> {
    let s = bytes.get(off..off + 4)?;
    let arr = [s[0], s[1], s[2], s[3]];
    Some(if le {
        u32::from_le_bytes(arr)
    } else {
        u32::from_be_bytes(arr)
    })
}

fn read_u64_endian(bytes: &[u8], off: usize, le: bool) -> Option<u64> {
    let s = bytes.get(off..off + 8)?;
    let arr = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]];
    Some(if le {
        u64::from_le_bytes(arr)
    } else {
        u64::from_be_bytes(arr)
    })
}

fn elf_arch_name(machine: u16) -> &'static str {
    match machine {
        0x3E => "x86_64",
        0xB7 => "AArch64",
        0xF3 => "RISC-V",
        0x03 => "x86",
        0x28 => "ARM",
        0x08 => "MIPS",
        0x14 => "PowerPC",
        0x16 => "S/390",
        0x2B => "SPARC",
        _ => "Desconhecida",
    }
}

fn elf_type_name(etype: u16) -> &'static str {
    match etype {
        1 => "Relocável (ET_REL)",
        2 => "Executável (ET_EXEC)",
        3 => "PIE / SharedLib (ET_DYN)",
        4 => "Core dump (ET_CORE)",
        _ => "Desconhecido",
    }
}

fn find_squashfs_offset(bytes: &[u8]) -> Option<usize> {
    // Procura o magic "hsqs" (SquashFS little-endian) a partir do byte 0.
    // O cabeçalho ELF de um AppImage ocupa os primeiros bytes, então o
    // SquashFS costuma começar em um offset alinhado.
    if bytes.len() < 4 {
        return None;
    }
    let mut idx = 0usize;
    while idx + 4 <= bytes.len() {
        if &bytes[idx..idx + 4] == b"hsqs" {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn probe_elf(path: &Path, meta: &mut RichMetadata) {
    use std::io::Read;
    let Ok(f) = fs::File::open(path) else {
        return;
    };
    // Bounded read (max 2 MiB) so large AppImages never load hundreds of MB just to probe ELF + SquashFS offset.
    let mut bytes = Vec::new();
    if f.take(2 * 1024 * 1024).read_to_end(&mut bytes).is_err() {
        return;
    }
    if bytes.len() < 20 || &bytes[0..4] != b"\x7fELF" {
        return;
    }
    let class = bytes[4];
    let le = bytes[5] != 2;
    let bits = if class == 2 {
        "64-bit"
    } else if class == 1 {
        "32-bit"
    } else {
        "?"
    };
    let etype = if le {
        read_u16_le(&bytes, 16).unwrap_or(0)
    } else {
        let s = &bytes[16..18];
        u16::from_be_bytes([s[0], s[1]])
    };
    let machine = if le {
        read_u16_le(&bytes, 18).unwrap_or(0)
    } else {
        let s = &bytes[18..20];
        u16::from_be_bytes([s[0], s[1]])
    };
    meta.push("Formato", format!("ELF {bits}"));
    meta.push("Arquitetura", elf_arch_name(machine));
    meta.push("Tipo ELF", elf_type_name(etype));

    if class == 2 && bytes.len() >= 64 {
        if let (Some(entry), Some(shoff), Some(shentsize), Some(shnum)) = (
            read_u64_endian(&bytes, 24, le),
            read_u64_endian(&bytes, 40, le),
            read_u16_le(&bytes, 58),
            read_u16_le(&bytes, 60),
        ) {
            meta.push("Entry point", format!("0x{entry:x}"));
            if shentsize > 0 && shnum > 0 {
                meta.push(
                    "Seções",
                    format!("{shnum} (tabela em 0x{shoff:x})"),
                );
            }
        }
    } else if class == 1 && bytes.len() >= 52 {
        if let (Some(entry), Some(shoff), Some(shentsize), Some(shnum)) = (
            read_u32_endian(&bytes, 24, le),
            read_u32_endian(&bytes, 32, le),
            read_u16_le(&bytes, 46),
            read_u16_le(&bytes, 48),
        ) {
            meta.push("Entry point", format!("0x{entry:x}"));
            if shentsize > 0 && shnum > 0 {
                meta.push("Seções", format!("{shnum} (tabela em 0x{shoff:x})"));
            }
        }
    }

    let is_appimage = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("appimage"))
        .unwrap_or(false);
    if is_appimage {
        meta.push("AppImage", "Sim");
        if let Some(off) = find_squashfs_offset(&bytes) {
            meta.push("SquashFS", format!("hsqs em 0x{off:x} (offset {off})"));
        } else {
            meta.push("SquashFS", "Cabeçalho hsqs não encontrado");
        }
    }
}

fn format_duration_secs(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn is_media_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a"
    )
}

fn probe_ffprobe(path: &Path, meta: &mut RichMetadata) {
    if !command_exists("ffprobe") {
        return;
    }
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "quiet",
            "-print_format",
            "default=nw=1",
            "-show_format",
            "-show_streams",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    let Ok(out) = out else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut duration: Option<f64> = None;
    let mut bitrate: Option<u64> = None;
    let mut video_codec: Option<String> = None;
    let mut video_res: Option<String> = None;
    let mut video_fps: Option<String> = None;
    let mut audio_codec: Option<String> = None;
    let mut sample_rate: Option<String> = None;

    let mut in_video = false;
    let mut in_audio = false;

    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "codec_type" => {
                in_video = value == "video";
                in_audio = value == "audio";
            }
            "duration" => {
                if let Ok(d) = value.parse::<f64>() {
                    if duration.is_none() {
                        duration = Some(d);
                    }
                }
            }
            "bit_rate" => {
                if let Ok(b) = value.parse::<u64>() {
                    if bitrate.is_none() {
                        bitrate = Some(b);
                    }
                }
            }
            "codec_name" if in_video && video_codec.is_none() => {
                video_codec = Some(value.to_string());
            }
            "width" if in_video && video_res.is_none() => {
                video_res = Some(value.to_string());
            }
            "height" if in_video => {
                if let Some(w) = video_res.take() {
                    if !w.contains('x') {
                        video_res = Some(format!("{w}x{value}"));
                    } else {
                        video_res = Some(w);
                    }
                }
            }
            "r_frame_rate" if in_video && video_fps.is_none() => {
                if let Some((num, den)) = value.split_once('/') {
                    if let (Ok(n), Ok(d)) = (num.parse::<f64>(), den.parse::<f64>()) {
                        if d > 0.0 {
                            let fps = n / d;
                            video_fps = Some(format!("{fps:.2}"));
                        }
                    }
                } else {
                    video_fps = Some(value.to_string());
                }
            }
            "codec_name" if in_audio && audio_codec.is_none() => {
                audio_codec = Some(value.to_string());
            }
            "sample_rate" if in_audio && sample_rate.is_none() => {
                sample_rate = Some(format!("{value} Hz"));
            }
            _ => {}
        }
    }

    if let Some(d) = duration {
        meta.push("Duração", format_duration_secs(d));
    }
    if let Some(res) = video_res {
        meta.push("Resolução", res);
    }
    if let Some(codec) = video_codec {
        meta.push("Codec de Vídeo", codec);
    }
    if let Some(fps) = video_fps {
        meta.push("FPS", fps);
    }
    if let Some(codec) = audio_codec {
        meta.push("Codec de Áudio", codec);
    }
    if let Some(sr) = sample_rate {
        meta.push("Sample Rate", sr);
    }
    if let Some(br) = bitrate {
        meta.push("Bitrate", format!("{} kbps", br / 1000));
    }
}

pub fn probe_rich_metadata(path: &Path) -> RichMetadata {
    let mut meta = RichMetadata::default();
    let Ok(fmeta) = fs::metadata(path) else {
        return meta;
    };
    if !fmeta.is_file() {
        return meta;
    }
    meta.push("Tamanho", human_size(fmeta.len()));

    let mut is_elf = false;
    if let Ok(mut f) = fs::File::open(path) {
        use std::io::Read;
        let mut magic = [0u8; 4];
        if f.read_exact(&mut magic).is_ok() && &magic == b"\x7fELF" {
            is_elf = true;
        }
    }

    if is_elf {
        probe_elf(path, &mut meta);
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if is_media_extension(ext) {
            probe_ffprobe(path, &mut meta);
        }
    }
    meta
}

// ---------------------------------------------------------------------------
// 6. Servidor Remoto (SFTP / SMB / WebDAV / FTP via gio)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteProtocol {
    Sftp,
    Smb,
    WebDav,
    WebDavTls,
    Ftp,
}

pub fn build_remote_uri(
    proto: RemoteProtocol,
    host: &str,
    port: Option<u16>,
    user: &str,
    path: &str,
) -> Result<String, String> {
    let host = host.trim();
    if host.is_empty() {
        return Err("Informe o endereço do servidor.".to_string());
    }
    if host.contains('/') || host.contains(char::is_whitespace) || host.contains('@') {
        return Err("Endereço de servidor inválido.".to_string());
    }
    let user = user.trim();
    if user.contains('/') || user.contains('@') || user.contains(char::is_whitespace) {
        return Err("Usuário inválido.".to_string());
    }

    let scheme = match proto {
        RemoteProtocol::Sftp => "sftp",
        RemoteProtocol::Smb => "smb",
        RemoteProtocol::WebDav => "dav",
        RemoteProtocol::WebDavTls => "davs",
        RemoteProtocol::Ftp => "ftp",
    };

    let port_suffix = match port {
        Some(p) if p > 0 => format!(":{p}"),
        _ => String::new(),
    };
    let user_prefix = if user.is_empty() {
        String::new()
    } else {
        format!("{user}@")
    };
    let clean_path = path.trim();
    let path_suffix = if clean_path.is_empty() || clean_path == "/" {
        String::new()
    } else {
        let trimmed = clean_path.trim_start_matches('/');
        format!("/{trimmed}")
    };

    Ok(format!("{scheme}://{user_prefix}{host}{port_suffix}{path_suffix}"))
}

pub fn mount_remote_uri(uri: &str) -> Result<String, String> {
    let trimmed = uri.trim();
    let Some(scheme) = trimmed.split("://").next() else {
        return Err("URI inválida: esquema ausente.".to_string());
    };
    if !matches!(scheme, "sftp" | "smb" | "dav" | "davs" | "ftp") {
        return Err(format!("Esquema remoto não permitido: '{scheme}'."));
    }
    if !command_exists("gio") {
        return Err("Utilitário 'gio' (GLib) não encontrado no sistema.".to_string());
    }
    let out = Command::new("gio")
        .args(["mount", trimmed])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao executar gio: {e}"))?;
    if out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !stdout.is_empty() {
            Ok(stdout)
        } else if !stderr.is_empty() {
            Ok(stderr)
        } else {
            Ok(format!("Montagem solicitada para {trimmed}."))
        }
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("backend") || lower.contains("gvfs") || lower.contains("not supported") {
            Err(format!(
                "Backend gvfs indisponível para este protocolo (instale gvfs/gvfs-backends): {stderr}"
            ))
        } else {
            Err(format!(
                "Falha ao montar servidor remoto: {}",
                if stderr.is_empty() { "erro desconhecido".to_string() } else { stderr }
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::AtomicBool;

    fn temp_case_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "soberano-files-power-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn base_spec() -> BulkRenameSpec {
        BulkRenameSpec {
            find: String::new(),
            replace: String::new(),
            use_regex: false,
            case_insensitive: false,
            prefix: String::new(),
            suffix: String::new(),
            case_mode: CaseMode::Unchanged,
            counter_start: None,
            counter_pad: 0,
            preserve_ext: false,
        }
    }

    #[test]
    fn bulk_rename_literal_regex_counter_and_preserve_ext() {
        let dir = temp_case_dir("bulk");
        let files = vec![
            dir.join("IMG_001.JPG"),
            dir.join("IMG_002.JPG"),
        ];
        for f in &files {
            fs::write(f, "x").unwrap();
        }

        let mut spec = base_spec();
        spec.find = "IMG_".to_string();
        spec.replace = "foto_".to_string();
        spec.preserve_ext = true;
        spec.counter_start = Some(1);
        spec.counter_pad = 3;
        let rows = preview_bulk_rename(&files, &spec).unwrap();
        assert!(rows.iter().all(|r| r.error.is_none()));
        assert_eq!(rows[0].new_name, "foto_001_001.JPG");
        assert_eq!(rows[1].new_name, "foto_002_002.JPG");

        let mut regex_spec = base_spec();
        regex_spec.find = r"(\d+)".to_string();
        regex_spec.replace = "num$1".to_string();
        regex_spec.use_regex = true;
        regex_spec.case_mode = CaseMode::Lower;
        let rows = preview_bulk_rename(&[dir.join("IMG_001.JPG")], &regex_spec).unwrap();
        assert_eq!(rows[0].new_name, "img_num001.jpg");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bulk_rename_blocks_collisions_and_cross_swap_preserves_both_files() {
        let dir = temp_case_dir("swap");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "CONTEUDO_A").unwrap();
        fs::write(&b, "CONTEUDO_B").unwrap();

        // Colisão com arquivo existente que não participa do lote
        let c = dir.join("c.txt");
        fs::write(&c, "C").unwrap();
        let mut spec = base_spec();
        spec.find = "a.txt".to_string();
        spec.replace = "c.txt".to_string();
        spec.preserve_ext = false;
        let rows = preview_bulk_rename(&[a.clone()], &spec).unwrap();
        assert!(rows[0].error.is_some(), "colisão com c.txt deveria bloquear");
        assert!(apply_bulk_rename(&rows).is_err());

        // Troca cruzada a.txt -> b.txt e b.txt -> a.txt precisa usar 2 fases e preservar conteúdo
        let rows = vec![
            RenamePreviewRow {
                src: a.clone(),
                old_name: "a.txt".to_string(),
                new_name: "b.txt".to_string(),
                dst: b.clone(),
                changed: true,
                error: None,
            },
            RenamePreviewRow {
                src: b.clone(),
                old_name: "b.txt".to_string(),
                new_name: "a.txt".to_string(),
                dst: a.clone(),
                changed: true,
                error: None,
            },
        ];
        let pairs = apply_bulk_rename(&rows).unwrap();
        assert_eq!(pairs.len(), 2);
        assert_eq!(fs::read_to_string(&a).unwrap(), "CONTEUDO_B");
        assert_eq!(fs::read_to_string(&b).unwrap(), "CONTEUDO_A");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bulk_rename_rejects_duplicate_destinations_in_batch() {
        let dir = temp_case_dir("dupdest");
        let a = dir.join("a1.txt");
        let b = dir.join("a2.txt");
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        // Regex remove o dígito: a1.txt e a2.txt colidem em "a.txt" dentro do lote.
        let spec = BulkRenameSpec {
            find: r"\d".to_string(),
            replace: String::new(),
            use_regex: true,
            preserve_ext: true,
            ..base_spec()
        };
        let rows = preview_bulk_rename(&[a.clone(), b.clone()], &spec).unwrap();
        assert!(rows.iter().all(|r| r.error.is_some()));
        assert!(apply_bulk_rename(&rows).is_err());
        assert_eq!(fs::read_to_string(&a).unwrap(), "a");
        assert_eq!(fs::read_to_string(&b).unwrap(), "b");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn disk_usage_orders_children_totals_top_files_and_ignores_symlinks() {
        let dir = temp_case_dir("usage");
        let small = dir.join("small");
        let big = dir.join("big");
        fs::create_dir_all(&small).unwrap();
        fs::create_dir_all(&big).unwrap();
        fs::write(small.join("one.bin"), vec![0u8; 100]).unwrap();
        fs::write(big.join("two.bin"), vec![0u8; 500]).unwrap();
        fs::write(big.join("three.bin"), vec![0u8; 250]).unwrap();
        // Symlink para fora/arquivo grande não deve ser seguido
        let outside = temp_case_dir("usage-outside");
        fs::write(outside.join("huge.bin"), vec![0u8; 10_000]).unwrap();
        symlink(outside.join("huge.bin"), dir.join("link_to_huge")).unwrap();
        symlink(&outside, dir.join("link_to_outside_dir")).unwrap();

        let cancel = AtomicBool::new(false);
        let report = analyze_dir_usage(&dir, &cancel).unwrap();
        assert_eq!(report.total_bytes, 850);
        assert_eq!(report.total_files, 3);
        assert_eq!(report.children.len(), 2);
        assert_eq!(report.children[0].name, "big");
        assert_eq!(report.children[0].bytes, 750);
        assert_eq!(report.children[1].name, "small");
        assert_eq!(report.children[1].bytes, 100);
        assert!(report.children[0].fraction > report.children[1].fraction);
        assert_eq!(report.top_files.len(), 3);
        assert_eq!(report.top_files[0].1, 500);
        assert!(report.top_files[0].0.ends_with("two.bin"));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn advanced_search_content_snippet_line_size_and_nul_binary() {
        let dir = temp_case_dir("search");
        let sub = dir.join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(
            dir.join("notes.txt"),
            "linha um\nlinha com AGULHA aqui\nlinha tres\n",
        )
        .unwrap();
        fs::write(dir.join("other.txt"), "nada relevante\n").unwrap();
        // Binário com NUL antes dos 4 KiB: mesmo contendo a agulha, deve ser ignorado
        let mut bin = vec![0u8; 64];
        bin.extend_from_slice(b"AGULHA");
        bin.extend_from_slice(b"\n");
        fs::write(dir.join("bin.dat"), bin).unwrap();

        let cancel = AtomicBool::new(false);
        let filter = SearchFilter {
            content_query: "AGULHA".to_string(),
            case_insensitive: true,
            ..SearchFilter::default()
        };
        let hits = search_files_advanced(&dir, &filter, false, 50, &cancel);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].entry.name, "notes.txt");
        assert_eq!(hits[0].line_number, Some(2));
        assert!(hits[0].snippet.as_ref().unwrap().contains("AGULHA"));

        let min_size_filter = SearchFilter {
            min_size_bytes: Some(30),
            ..SearchFilter::default()
        };
        let hits = search_files_advanced(&dir, &min_size_filter, false, 50, &cancel);
        assert!(hits.iter().all(|h| h.entry.name != "other.txt"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn directory_compare_statuses_and_ordering() {
        let left = temp_case_dir("cmp-l");
        let right = temp_case_dir("cmp-r");

        fs::write(left.join("only_left.txt"), "L").unwrap();
        fs::write(right.join("only_right.txt"), "R").unwrap();
        fs::write(left.join("identical.txt"), "same").unwrap();
        fs::write(right.join("identical.txt"), "same").unwrap();
        let same_time = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for p in [left.join("identical.txt"), right.join("identical.txt")] {
            fs::OpenOptions::new()
                .write(true)
                .open(&p)
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(same_time))
                .unwrap();
        }
        fs::write(left.join("size_diff.txt"), "123456").unwrap();
        fs::write(right.join("size_diff.txt"), "123").unwrap();

        // NewerLeft: altera mtime do esquerdo para o futuro
        fs::write(left.join("newer.txt"), "old").unwrap();
        fs::write(right.join("newer.txt"), "old").unwrap();
        let future = SystemTime::now() + std::time::Duration::from_secs(3600);
        let ft = fs::FileTimes::new().set_modified(future);
        fs::OpenOptions::new()
            .write(true)
            .open(left.join("newer.txt"))
            .unwrap()
            .set_times(ft)
            .unwrap();

        let rows = compare_directories(&left, &right, false).unwrap();
        let by_name = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
        assert_eq!(by_name("only_left.txt").status, DiffStatus::OnlyLeft);
        assert_eq!(by_name("only_right.txt").status, DiffStatus::OnlyRight);
        assert_eq!(by_name("size_diff.txt").status, DiffStatus::DifferentSize);
        assert_eq!(by_name("identical.txt").status, DiffStatus::Identical);
        assert_eq!(by_name("newer.txt").status, DiffStatus::NewerLeft);
        // Diferenças primeiro: a última linha deve ser um Identical
        assert_eq!(rows.last().unwrap().status, DiffStatus::Identical);

        let _ = fs::remove_dir_all(&left);
        let _ = fs::remove_dir_all(&right);
    }

    #[test]
    fn rich_metadata_reads_synthetic_elf64_x86_64_and_appimage_squashfs() {
        let dir = temp_case_dir("elf");
        let path = dir.join("tool.AppImage");
        // Header ELF64 little-endian x86_64 PIE + magic SquashFS hsqs em offset 128
        let mut buf = vec![0u8; 256];
        buf[0..4].copy_from_slice(b"\x7fELF");
        buf[4] = 2; // 64-bit
        buf[5] = 1; // little-endian
        buf[6] = 1; // versão
        buf[16] = 3; // ET_DYN (PIE)
        buf[17] = 0;
        buf[18] = 0x3E; // EM_X86_64
        buf[19] = 0;
        // Entry point (offset 24, u64 LE) = 0x401000
        buf[24..32].copy_from_slice(&0x401000u64.to_le_bytes());
        buf[128..132].copy_from_slice(b"hsqs");
        fs::write(&path, &buf).unwrap();

        let meta = probe_rich_metadata(&path);
        let map: HashMap<&str, &str> = meta
            .summary_lines
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(map.get("Formato").copied(), Some("ELF 64-bit"));
        assert_eq!(map.get("Arquitetura").copied(), Some("x86_64"));
        assert!(map.get("Tipo ELF").copied().unwrap().contains("PIE"));
        assert_eq!(map.get("AppImage").copied(), Some("Sim"));
        assert!(map.get("SquashFS").copied().unwrap().contains("hsqs"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_uri_builds_for_all_protocols_and_rejects_bad_input() {
        let uri = build_remote_uri(
            RemoteProtocol::Sftp,
            "nas.local",
            Some(2222),
            "ana",
            "/home/ana",
        )
        .unwrap();
        assert_eq!(uri, "sftp://ana@nas.local:2222/home/ana");

        let smb = build_remote_uri(RemoteProtocol::Smb, "192.168.0.10", None, "", "share/docs").unwrap();
        assert_eq!(smb, "smb://192.168.0.10/share/docs");

        let dav = build_remote_uri(RemoteProtocol::WebDavTls, "cloud.example", None, "u", "").unwrap();
        assert_eq!(dav, "davs://u@cloud.example");

        let ftp = build_remote_uri(RemoteProtocol::Ftp, "ftp.example", Some(21), "x", "/").unwrap();
        assert_eq!(ftp, "ftp://x@ftp.example:21");

        assert!(build_remote_uri(RemoteProtocol::Sftp, "", None, "u", "/").is_err());
        assert!(build_remote_uri(RemoteProtocol::Sftp, "bad host", None, "u", "/").is_err());
    }

    #[test]
    fn stress_bulk_rename_200_files_regex_5way_cycle_and_undo() {
        let dir = temp_case_dir("bulk-stress");
        let mut paths = Vec::with_capacity(200);
        for i in 1..=200 {
            let p = dir.join(format!("foto_{i:03}.jpg"));
            fs::write(&p, format!("img-{i}")).unwrap();
            paths.push(p);
        }

        let spec = BulkRenameSpec {
            find: r"^foto_(\d+)$".to_string(),
            replace: "album_$1_{n}".to_string(),
            use_regex: true,
            case_insensitive: false,
            prefix: "2026_".to_string(),
            suffix: "_hd".to_string(),
            case_mode: CaseMode::Unchanged,
            preserve_ext: true,
            counter_start: Some(1),
            counter_pad: 4,
        };
        let rows = preview_bulk_rename(&paths, &spec).unwrap();
        assert_eq!(rows.len(), 200);
        assert!(rows.iter().all(|r| r.error.is_none() && r.changed));
        assert_eq!(rows[0].new_name, "2026_album_001_0001_hd.jpg");
        assert_eq!(rows[199].new_name, "2026_album_200_0200_hd.jpg");

        let moved = apply_bulk_rename(&rows).unwrap();
        assert_eq!(moved.len(), 200);
        assert!(dir.join("2026_album_001_0001_hd.jpg").is_file());
        assert!(!dir.join("foto_001.jpg").exists());

        // Ctrl+Z Undo completo deve restaurar os 200 arquivos intactos
        let undone = crate::fs_ops::undo_action(&crate::fs_ops::UndoAction::Moves(moved)).unwrap();
        assert_eq!(undone, 200);
        for i in 1..=200 {
            let p = dir.join(format!("foto_{i:03}.jpg"));
            assert_eq!(fs::read_to_string(&p).unwrap(), format!("img-{i}"));
        }

        // Ciclo de troca 5-vias (n1->n2->n3->n4->n5->n1) sem sobrescrever nenhum arquivo
        let cdir = temp_case_dir("bulk-cycle5");
        let mut cyc = Vec::new();
        for i in 1..=5 {
            let p = cdir.join(format!("n{i}.txt"));
            fs::write(&p, format!("payload-{i}")).unwrap();
            cyc.push(p);
        }
        let cycle_rows: Vec<RenamePreviewRow> = (0..5)
            .map(|i| {
                let next = (i + 1) % 5;
                let dst = cdir.join(format!("n{}.txt", next + 1));
                RenamePreviewRow {
                    src: cyc[i].clone(),
                    old_name: format!("n{}.txt", i + 1),
                    new_name: format!("n{}.txt", next + 1),
                    dst,
                    changed: true,
                    error: None,
                }
            })
            .collect();
        let applied = apply_bulk_rename(&cycle_rows).unwrap();
        assert_eq!(applied.len(), 5);
        assert_eq!(fs::read_to_string(cdir.join("n2.txt")).unwrap(), "payload-1");
        assert_eq!(fs::read_to_string(cdir.join("n3.txt")).unwrap(), "payload-2");
        assert_eq!(fs::read_to_string(cdir.join("n4.txt")).unwrap(), "payload-3");
        assert_eq!(fs::read_to_string(cdir.join("n5.txt")).unwrap(), "payload-4");
        assert_eq!(fs::read_to_string(cdir.join("n1.txt")).unwrap(), "payload-5");

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&cdir);
    }

    #[test]
    fn stress_disk_usage_deep_tree_symlink_cycle_and_advanced_search_cancel() {
        let dir = temp_case_dir("du-search-stress");
        let deep = dir.join("a/b/c/d/e/f");
        fs::create_dir_all(&deep).unwrap();
        // Ciclo de symlink que travaria um scanner ingênuo
        std::os::unix::fs::symlink(&dir, deep.join("loop_back")).unwrap();

        let mut expected_total = 0u64;
        for i in 0..120usize {
            let sub = dir.join(format!("grp_{}", i % 5));
            fs::create_dir_all(&sub).unwrap();
            let sz = (i + 1) * 32;
            let p = sub.join(format!("doc_{i:03}.txt"));
            let mut body = "x".repeat(sz);
            if i % 10 == 0 {
                body = format!("cabecalho\nchave_soberana_{i}\n{}", "y".repeat(sz));
            }
            expected_total += body.len() as u64;
            fs::write(&p, body).unwrap();
        }
        // 20 arquivos binários com NUL e a mesma palavra-chave (devem ser ignorados na busca de conteúdo)
        for i in 0..20usize {
            let p = dir.join(format!("bin_{i:02}.dat"));
            let mut raw = vec![0u8; 64];
            raw[10..24].copy_from_slice(b"chave_soberana");
            expected_total += raw.len() as u64;
            fs::write(&p, raw).unwrap();
        }

        let cancel = AtomicBool::new(false);
        let report = analyze_dir_usage(&dir, &cancel).unwrap();
        assert_eq!(report.total_files, 140);
        assert_eq!(report.total_bytes, expected_total);
        assert!(report.top_files.windows(2).all(|w| w[0].1 >= w[1].1));

        let filter = SearchFilter {
            content_query: "chave_soberana".to_string(),
            kind: Some(FileKind::Code), // .txt é Document, não Code -> deve filtrar
            ..SearchFilter::default()
        };
        let wrong_kind = search_files_advanced(&dir, &filter, false, 200, &cancel);
        assert!(wrong_kind.is_empty());

        let filter_doc = SearchFilter {
            content_query: "chave_soberana".to_string(),
            kind: Some(FileKind::Document),
            ..SearchFilter::default()
        };
        let hits = search_files_advanced(&dir, &filter_doc, false, 200, &cancel);
        assert_eq!(hits.len(), 12, "esperava exatamente 12 arquivos texto com chave_soberana");
        assert!(hits.iter().all(|h| h.line_number == Some(2)));

        // Cancelamento imediato deve retornar vazio
        let pre_canceled = AtomicBool::new(true);
        let aborted = search_files_advanced(&dir, &filter_doc, false, 200, &pre_canceled);
        assert!(aborted.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stress_folder_compare_180_entries_exact_classification() {
        let left = temp_case_dir("cmp-stress-l");
        let right = temp_case_dir("cmp-stress-r");
        let base_t = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let newer_t = UNIX_EPOCH + std::time::Duration::from_secs(1_700_005_000);
        let set_t = |p: &Path, t: SystemTime| {
            fs::OpenOptions::new()
                .write(true)
                .open(p)
                .unwrap()
                .set_times(fs::FileTimes::new().set_modified(t))
                .unwrap();
        };

        for i in 0..50 {
            let l = left.join(format!("eq_{i:02}.txt"));
            let r = right.join(format!("eq_{i:02}.txt"));
            fs::write(&l, "mesmo").unwrap();
            fs::write(&r, "mesmo").unwrap();
            set_t(&l, base_t);
            set_t(&r, base_t);
        }
        for i in 0..40 {
            fs::write(left.join(format!("ol_{i:02}.txt")), "L").unwrap();
        }
        for i in 0..30 {
            fs::write(right.join(format!("or_{i:02}.txt")), "R").unwrap();
        }
        for i in 0..25 {
            let l = left.join(format!("nl_{i:02}.txt"));
            let r = right.join(format!("nl_{i:02}.txt"));
            fs::write(&l, "igual").unwrap();
            fs::write(&r, "igual").unwrap();
            set_t(&l, newer_t);
            set_t(&r, base_t);
        }
        for i in 0..25 {
            let l = left.join(format!("nr_{i:02}.txt"));
            let r = right.join(format!("nr_{i:02}.txt"));
            fs::write(&l, "igual").unwrap();
            fs::write(&r, "igual").unwrap();
            set_t(&l, base_t);
            set_t(&r, newer_t);
        }
        for i in 0..10 {
            fs::write(left.join(format!("sz_{i:02}.txt")), "12345678").unwrap();
            fs::write(right.join(format!("sz_{i:02}.txt")), "12").unwrap();
        }

        let rows = compare_directories(&left, &right, false).unwrap();
        assert_eq!(rows.len(), 180);
        let count = |st: DiffStatus| rows.iter().filter(|r| r.status == st).count();
        assert_eq!(count(DiffStatus::Identical), 50);
        assert_eq!(count(DiffStatus::OnlyLeft), 40);
        assert_eq!(count(DiffStatus::OnlyRight), 30);
        assert_eq!(count(DiffStatus::NewerLeft), 25);
        assert_eq!(count(DiffStatus::NewerRight), 25);
        assert_eq!(count(DiffStatus::DifferentSize), 10);

        let _ = fs::remove_dir_all(&left);
        let _ = fs::remove_dir_all(&right);
    }
}
