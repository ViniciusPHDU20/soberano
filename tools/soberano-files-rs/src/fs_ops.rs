//! Data-safe file operations engine (copy, move with EXDEV fallback, Freedesktop
//! Trash, permanent delete without symlink dereference, rename, undo records,
//! and archive extract/compress via libarchive `bsdtar`).

use gtk4::gio;
use gtk4::prelude::FileExt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ConflictPolicy {
    AutoRename,
    Overwrite,
    Skip,
}

#[derive(Clone, Debug)]
pub struct OpProgress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_items: usize,
    pub total_items: usize,
    pub current_item: String,
}

#[derive(Clone, Debug)]
pub enum UndoAction {
    /// Pairs of `(original_path, moved_path)` to reverse via rename/move back.
    Moves(Vec<(PathBuf, PathBuf)>),
}

pub fn validate_entry_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("O nome não pode ficar vazio.".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Nome reservado inválido ('.' ou '..').".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\0') {
        return Err("O nome não pode conter '/' ou caractere nulo.".to_string());
    }
    Ok(trimmed)
}

pub fn unique_dest_path(dest_dir: &Path, name: &str) -> PathBuf {
    let candidate = dest_dir.join(name);
    if fs::symlink_metadata(&candidate).is_err() {
        return candidate;
    }
    let (stem, ext) = split_stem_ext(name);
    for idx in 1..=9999 {
        let next_name = if ext.is_empty() {
            format!("{stem} ({idx})")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let p = dest_dir.join(&next_name);
        if fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
    dest_dir.join(format!("{name}.copy"))
}

fn split_stem_ext(name: &str) -> (&str, &str) {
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

pub fn create_dir(parent: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let name = validate_entry_name(raw_name)?;
    let target = parent.join(name);
    if fs::symlink_metadata(&target).is_ok() {
        return Err(format!("Já existe um item chamado '{name}'."));
    }
    fs::create_dir(&target).map_err(|e| format!("Falha ao criar pasta: {e}"))?;
    Ok(target)
}

pub fn create_empty_file(parent: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let name = validate_entry_name(raw_name)?;
    let target = parent.join(name);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| format!("Falha ao criar arquivo: {e}"))?;
    Ok(target)
}

pub fn rename_entry(src: &Path, raw_new_name: &str) -> Result<PathBuf, String> {
    let new_name = validate_entry_name(raw_new_name)?;
    let parent = src
        .parent()
        .ok_or_else(|| "Não é possível renomear o diretório raiz.".to_string())?;
    let dst = parent.join(new_name);
    if dst == src {
        return Ok(dst);
    }
    if fs::symlink_metadata(&dst).is_ok() {
        return Err(format!("Já existe um item chamado '{new_name}'."));
    }
    fs::rename(src, &dst).map_err(|e| format!("Falha ao renomear: {e}"))?;
    Ok(dst)
}

pub fn set_executable(path: &Path, executable: bool) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Falha ao ler permissões: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("Não é permitido alterar permissões diretamente em um link simbólico.".into());
    }
    let mut mode = meta.permissions().mode();
    if executable {
        mode |= 0o111;
    } else {
        mode &= !0o111;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("Falha ao aplicar permissões: {e}"))
}

pub fn set_mode(path: &Path, new_mode: u32) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Falha ao ler permissões: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("Não é permitido alterar permissões diretamente em um link simbólico.".into());
    }
    let masked = new_mode & 0o7777;
    fs::set_permissions(path, fs::Permissions::from_mode(masked))
        .map_err(|e| format!("Falha ao aplicar permissões ({:04o}): {e}", masked))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirSummary {
    pub total_bytes: u64,
    pub files: usize,
    pub dirs: usize,
    pub symlinks: usize,
}

/// Off-thread cancellable recursive measurement for single or multiple paths
/// (used by the Properties modal without blocking GTK4). Never dereferences symlinks.
pub fn compute_tree_summary(paths: &[PathBuf], cancel: &AtomicBool) -> DirSummary {
    let mut out = DirSummary::default();
    let mut stack: Vec<(PathBuf, bool)> = paths.iter().cloned().map(|p| (p, true)).collect();
    while let Some((p, is_root)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            out.symlinks += 1;
            continue;
        }
        if meta.is_dir() {
            if !is_root || paths.len() > 1 {
                out.dirs += 1;
            }
            if let Ok(rd) = fs::read_dir(&p) {
                for dent in rd.flatten() {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    stack.push((dent.path(), false));
                }
            }
        } else {
            out.files += 1;
            out.total_bytes = out.total_bytes.saturating_add(meta.len());
        }
    }
    out
}

/// Detects destination collisions prior to starting copy/move operations.
pub fn detect_conflicts(sources: &[PathBuf], dest_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for src in sources {
        let Some(name) = src.file_name() else {
            continue;
        };
        let dst = dest_dir.join(name);
        if dst != *src && fs::symlink_metadata(&dst).is_ok() {
            out.push((src.clone(), dst));
        }
    }
    out
}

/// Computes SHA-256 and MD5 digests off-thread using standard coreutils with cancel support.
pub fn compute_checksums(path: &Path, cancel: &AtomicBool) -> Result<(String, String), String> {
    if !path.is_file() {
        return Err("Checksums estão disponíveis apenas para arquivos regulares.".to_string());
    }
    let sha256 = run_hash_cmd("sha256sum", path, cancel)?;
    let md5 = run_hash_cmd("md5sum", path, cancel)?;
    Ok((sha256, md5))
}

fn run_hash_cmd(bin: &str, path: &Path, cancel: &AtomicBool) -> Result<String, String> {
    if !command_exists(bin) {
        return Err(format!("Utilitário '{bin}' não encontrado no sistema."));
    }
    let mut child = Command::new(bin)
        .arg("--")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Falha ao executar {bin}: {e}"))?;

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cálculo cancelado.".to_string());
        }
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => return Err(format!("Erro aguardando {bin}: {e}")),
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Falha ao ler saída de {bin}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{bin} falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let digest = line
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('\\')
        .to_string();
    if digest.is_empty() {
        return Err(format!("Saída inesperada de {bin}."));
    }
    Ok(digest)
}

/// Sends paths to the Freedesktop Trash via GIO (never silently falls back to unlink).
pub fn trash_paths(paths: &[PathBuf]) -> Result<usize, String> {
    let mut trashed = 0usize;
    let mut errors = Vec::new();
    for p in paths {
        let gfile = gio::File::for_path(p);
        match gfile.trash(gio::Cancellable::NONE) {
            Ok(()) => trashed += 1,
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }
    if errors.is_empty() {
        Ok(trashed)
    } else {
        Err(errors.join("\n"))
    }
}

/// Permanently deletes paths WITHOUT ever following symlink targets.
pub fn delete_permanent(paths: &[PathBuf]) -> Result<usize, String> {
    let mut removed = 0usize;
    let mut errors = Vec::new();
    for p in paths {
        match delete_path_no_follow(p) {
            Ok(()) => removed += 1,
            Err(e) => errors.push(format!("{}: {e}", p.display())),
        }
    }
    if errors.is_empty() {
        Ok(removed)
    } else {
        Err(errors.join("\n"))
    }
}

fn delete_path_no_follow(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        fs::remove_file(path)
    } else {
        // Walk manually so symlinks inside directories are unlinked safely
        // and never dereferenced.
        for dent in fs::read_dir(path)? {
            let dent = dent?;
            delete_path_no_follow(&dent.path())?;
        }
        fs::remove_dir(path)
    }
}

fn measure_tree(paths: &[PathBuf]) -> (u64, usize) {
    let mut bytes = 0u64;
    let mut items = 0usize;
    let mut stack: Vec<PathBuf> = paths.to_vec();
    while let Some(p) = stack.pop() {
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        items += 1;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if let Ok(rd) = fs::read_dir(&p) {
                for dent in rd.flatten() {
                    stack.push(dent.path());
                }
            }
        } else {
            bytes = bytes.saturating_add(meta.len());
        }
    }
    (bytes, items)
}

fn copy_file_streaming(
    src: &Path,
    dst: &Path,
    done_bytes: &mut u64,
    total_bytes: u64,
    done_items: usize,
    total_items: usize,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(OpProgress),
) -> io::Result<()> {
    let mut reader = File::open(src)?;
    let meta = reader.metadata()?;
    let name = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    // Instant zero-copy CoW reflink on Btrfs/XFS when supported by both source and destination.
    if !cancel.load(Ordering::Relaxed) && crate::archive_trash::try_reflink_file(src, dst) {
        let _ = fs::set_permissions(dst, meta.permissions());
        *done_bytes = done_bytes.saturating_add(meta.len());
        on_progress(OpProgress {
            done_bytes: *done_bytes,
            total_bytes,
            done_items,
            total_items,
            current_item: name,
        });
        return Ok(());
    }

    let mut writer = File::create(dst)?;
    let mut buf = vec![0u8; 256 * 1024];

    let copy_res = (|| -> io::Result<()> {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Operação cancelada",
                ));
            }
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            *done_bytes = done_bytes.saturating_add(n as u64);
            on_progress(OpProgress {
                done_bytes: *done_bytes,
                total_bytes,
                done_items,
                total_items,
                current_item: name.clone(),
            });
        }
        writer.flush()?;
        Ok(())
    })();
    drop(writer);
    if let Err(err) = copy_res {
        let _ = fs::remove_file(dst);
        return Err(err);
    }
    let _ = fs::set_permissions(dst, meta.permissions());
    Ok(())
}

fn copy_recursive(
    src: &Path,
    dst: &Path,
    done_bytes: &mut u64,
    total_bytes: u64,
    done_items: &mut usize,
    total_items: usize,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(OpProgress),
) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "Operação cancelada"));
    }
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        if fs::symlink_metadata(dst).is_ok() {
            let _ = fs::remove_file(dst);
        }
        symlink(&target, dst)?;
        *done_items += 1;
        return Ok(());
    }
    if meta.is_dir() {
        // Prevent copying a directory into itself.
        if let (Ok(csrc), Ok(cdst_parent)) = (
            fs::canonicalize(src),
            dst.parent().map(fs::canonicalize).transpose(),
        ) {
            if let Some(cp) = cdst_parent {
                if cp == csrc || cp.starts_with(&csrc) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Não é possível copiar uma pasta para dentro dela mesma.",
                    ));
                }
            }
        }
        fs::create_dir_all(dst)?;
        *done_items += 1;
        for dent in fs::read_dir(src)? {
            let dent = dent?;
            let child_src = dent.path();
            let child_dst = dst.join(dent.file_name());
            copy_recursive(
                &child_src,
                &child_dst,
                done_bytes,
                total_bytes,
                done_items,
                total_items,
                cancel,
                on_progress,
            )?;
        }
        let _ = fs::set_permissions(dst, meta.permissions());
        Ok(())
    } else {
        copy_file_streaming(
            src,
            dst,
            done_bytes,
            total_bytes,
            *done_items,
            total_items,
            cancel,
            on_progress,
        )?;
        *done_items += 1;
        Ok(())
    }
}

pub fn copy_entries(
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(OpProgress),
) -> Result<Vec<PathBuf>, String> {
    if !dest_dir.is_dir() {
        return Err("Diretório de destino inválido.".to_string());
    }
    let (total_bytes, total_items) = measure_tree(sources);
    let mut done_bytes = 0u64;
    let mut done_items = 0usize;
    let mut created = Vec::new();

    for src in sources {
        if cancel.load(Ordering::Relaxed) {
            return Err("Operação cancelada pelo usuário.".to_string());
        }
        let Some(name_os) = src.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy();
        let raw_dst = dest_dir.join(name_os);
        let dst = if fs::symlink_metadata(&raw_dst).is_ok() {
            match policy {
                ConflictPolicy::AutoRename => unique_dest_path(dest_dir, &name),
                ConflictPolicy::Skip => continue,
                ConflictPolicy::Overwrite => {
                    if raw_dst == *src {
                        unique_dest_path(dest_dir, &name)
                    } else {
                        let _ = delete_path_no_follow(&raw_dst);
                        raw_dst
                    }
                }
            }
        } else {
            raw_dst
        };

        copy_recursive(
            src,
            &dst,
            &mut done_bytes,
            total_bytes,
            &mut done_items,
            total_items,
            cancel,
            &mut on_progress,
        )
        .map_err(|e| format!("Falha ao copiar '{}': {e}", src.display()))?;
        created.push(dst);
    }
    Ok(created)
}

/// Moves entries into `dest_dir`, using atomic `rename` when possible and safe
/// verified copy + unlink on cross-device (`EXDEV`) moves. Returns `(old, new)`
/// pairs for Undo (`Ctrl+Z`).
pub fn move_entries(
    sources: &[PathBuf],
    dest_dir: &Path,
    policy: ConflictPolicy,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(OpProgress),
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if !dest_dir.is_dir() {
        return Err("Diretório de destino inválido.".to_string());
    }
    let (total_bytes, total_items) = measure_tree(sources);
    let mut done_bytes = 0u64;
    let mut done_items = 0usize;
    let mut moved = Vec::new();

    for src in sources {
        if cancel.load(Ordering::Relaxed) {
            return Err("Operação cancelada pelo usuário.".to_string());
        }
        let Some(name_os) = src.file_name() else {
            continue;
        };
        let name = name_os.to_string_lossy();
        let raw_dst = dest_dir.join(name_os);
        if raw_dst == *src {
            continue;
        }
        // Prevent moving a folder into itself.
        if let (Ok(csrc), Ok(cdst)) = (fs::canonicalize(src), fs::canonicalize(dest_dir)) {
            if cdst == csrc || cdst.starts_with(&csrc) {
                return Err(format!(
                    "Não é possível mover '{}' para dentro dela mesma.",
                    name
                ));
            }
        }

        let dst = if fs::symlink_metadata(&raw_dst).is_ok() {
            match policy {
                ConflictPolicy::AutoRename => unique_dest_path(dest_dir, &name),
                ConflictPolicy::Skip => continue,
                ConflictPolicy::Overwrite => {
                    let _ = delete_path_no_follow(&raw_dst);
                    raw_dst
                }
            }
        } else {
            raw_dst
        };

        match fs::rename(src, &dst) {
            Ok(()) => {
                done_items += 1;
                on_progress(OpProgress {
                    done_bytes,
                    total_bytes,
                    done_items,
                    total_items,
                    current_item: name.to_string(),
                });
                moved.push((src.clone(), dst));
            }
            Err(e) if e.raw_os_error() == Some(libc::EXDEV) => {
                // Cross-filesystem move: full verified copy first, remove source ONLY on success.
                copy_recursive(
                    src,
                    &dst,
                    &mut done_bytes,
                    total_bytes,
                    &mut done_items,
                    total_items,
                    cancel,
                    &mut on_progress,
                )
                .map_err(|ce| format!("Falha ao mover (cross-fs) '{}': {ce}", src.display()))?;
                delete_path_no_follow(src).map_err(|de| {
                    format!(
                        "Copiado para '{}', mas falhou ao remover origem: {de}",
                        dst.display()
                    )
                })?;
                moved.push((src.clone(), dst));
            }
            Err(e) => {
                return Err(format!("Falha ao mover '{}': {e}", src.display()));
            }
        }
    }
    Ok(moved)
}

pub fn undo_action(action: &UndoAction) -> Result<usize, String> {
    match action {
        UndoAction::Moves(pairs) => {
            let mut restored = 0usize;
            for (orig, current) in pairs.iter().rev() {
                if fs::symlink_metadata(current).is_err() {
                    continue;
                }
                if fs::symlink_metadata(orig).is_ok() {
                    return Err(format!(
                        "Não foi possível desfazer: '{}' já existe.",
                        orig.display()
                    ));
                }
                fs::rename(current, orig)
                    .map_err(|e| format!("Falha ao desfazer '{}': {e}", current.display()))?;
                restored += 1;
            }
            Ok(restored)
        }
    }
}

/// Safely extracts an archive into a dedicated subdirectory (prevents tar bombs).
#[cfg(test)]
pub fn extract_archive(archive: &Path, dest_parent: &Path) -> Result<PathBuf, String> {
    let fname = archive
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Nome de arquivo inválido.".to_string())?;
    let (stem, _) = split_stem_ext(fname);
    let target_dir = unique_dest_path(dest_parent, stem);
    fs::create_dir_all(&target_dir).map_err(|e| format!("Falha ao criar pasta destino: {e}"))?;

    let lower = fname.to_ascii_lowercase();
    let status = if lower.ends_with(".rar") && command_exists("7z") {
        Command::new("7z")
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", target_dir.display()))
            .arg(archive)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
    } else if command_exists("bsdtar") {
        Command::new("bsdtar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&target_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
    } else if lower.ends_with(".zip") && command_exists("unzip") {
        Command::new("unzip")
            .arg("-oq")
            .arg(archive)
            .arg("-d")
            .arg(&target_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
    } else {
        let _ = fs::remove_dir(&target_dir);
        return Err("Nenhum extrator encontrado (instale libarchive/bsdtar ou 7zip).".to_string());
    };

    match status {
        Ok(out) if out.status.success() => Ok(target_dir),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let _ = fs::remove_dir_all(&target_dir);
            Err(if err.is_empty() {
                "Falha ao extrair arquivo compactado.".to_string()
            } else {
                format!("Erro ao extrair: {err}")
            })
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&target_dir);
            Err(format!("Falha ao iniciar extrator: {e}"))
        }
    }
}

/// Compresses `sources` inside `base_dir` into `.zip`, `.tar.zst`, `.tar.gz`, or `.7z`.
#[cfg(test)]
pub fn compress_paths(
    sources: &[PathBuf],
    base_dir: &Path,
    archive_name: &str,
) -> Result<PathBuf, String> {
    if sources.is_empty() {
        return Err("Selecione ao menos um item para compactar.".to_string());
    }
    let clean_name = validate_entry_name(archive_name)?;
    let lower = clean_name.to_ascii_lowercase();
    let dest = unique_dest_path(base_dir, clean_name);

    if lower.ends_with(".7z") {
        if !command_exists("7z") {
            return Err("Utilitário '7z' (7zip) não encontrado.".to_string());
        }
        let mut cmd = Command::new("7z");
        cmd.args(["a", "-y"]).arg(&dest).current_dir(base_dir);
        for src in sources {
            if let Some(rel) = src
                .strip_prefix(base_dir)
                .ok()
                .or_else(|| src.file_name().map(Path::new))
            {
                cmd.arg(rel);
            }
        }
        let out = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("Falha ao executar 7z: {e}"))?;
        return if out.status.success() {
            Ok(dest)
        } else {
            let _ = fs::remove_file(&dest);
            Err(format!(
                "Erro ao compactar (.7z): {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        };
    }

    if !command_exists("bsdtar") {
        return Err("Utilitário bsdtar (libarchive) não encontrado.".to_string());
    }
    let mut cmd = Command::new("bsdtar");
    if lower.ends_with(".zip") {
        cmd.args(["-a", "-cf"]);
    } else if lower.ends_with(".tar.zst") {
        cmd.args(["--zstd", "-cf"]);
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        cmd.args(["-czf"]);
    } else {
        cmd.args(["-a", "-cf"]);
    }
    cmd.arg(&dest).arg("-C").arg(base_dir);
    for src in sources {
        if let Some(rel) = src.strip_prefix(base_dir).ok().or_else(|| src.file_name().map(Path::new)) {
            cmd.arg(rel);
        }
    }
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Falha ao executar bsdtar: {e}"))?;
    if out.status.success() {
        Ok(dest)
    } else {
        let _ = fs::remove_file(&dest);
        Err(format!(
            "Erro ao compactar: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn command_exists(bin: &str) -> bool {
    let Some(path_env) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_env).any(|dir| dir.join(bin).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_name_blocks_traversal_and_empty() {
        assert!(validate_entry_name("").is_err());
        assert!(validate_entry_name("   ").is_err());
        assert!(validate_entry_name(".").is_err());
        assert!(validate_entry_name("..").is_err());
        assert!(validate_entry_name("a/b").is_err());
        assert_eq!(validate_entry_name("notas.md").unwrap(), "notas.md");
    }

    #[test]
    fn delete_permanent_never_follows_symlink_directory() {
        let base = std::env::temp_dir().join(format!("soberano-files-sym-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let real_dir = base.join("real_precious");
        let work_dir = base.join("work");
        fs::create_dir_all(&real_dir).unwrap();
        fs::create_dir_all(&work_dir).unwrap();
        let precious_file = real_dir.join("keep.txt");
        fs::write(&precious_file, "DO_NOT_DELETE").unwrap();
        let link = work_dir.join("link_to_real");
        symlink(&real_dir, &link).unwrap();

        delete_permanent(&[work_dir.clone()]).unwrap();
        assert!(!work_dir.exists());
        assert!(precious_file.is_file(), "symlink target MUST remain untouched!");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn copy_blocks_self_recursion_and_auto_renames_conflicts() {
        let base = std::env::temp_dir().join(format!("soberano-files-cp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let folder = base.join("src_dir");
        let sub = folder.join("inner");
        fs::create_dir_all(&sub).unwrap();
        let f = folder.join("doc.tar.gz");
        fs::write(&f, "payload").unwrap();

        let cancel = AtomicBool::new(false);
        // Self-copy into child must fail cleanly
        assert!(copy_entries(&[folder.clone()], &sub, ConflictPolicy::AutoRename, &cancel, |_| {}).is_err());

        // Auto-rename copy of doc.tar.gz in same directory -> doc (1).tar.gz
        let created = copy_entries(&[f.clone()], &folder, ConflictPolicy::AutoRename, &cancel, |_| {}).unwrap();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].file_name().unwrap(), "doc (1).tar.gz");
        assert_eq!(fs::read_to_string(&created[0]).unwrap(), "payload");

        // Move & Undo roundtrip
        let dst_dir = base.join("dst");
        fs::create_dir_all(&dst_dir).unwrap();
        let pairs = move_entries(&[created[0].clone()], &dst_dir, ConflictPolicy::AutoRename, &cancel, |_| {}).unwrap();
        assert!(!created[0].exists());
        assert!(pairs[0].1.is_file());
        undo_action(&UndoAction::Moves(pairs)).unwrap();
        assert!(created[0].is_file());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn torture_conflicts_cancellation_symlinks_permissions_and_archives() {
        let base = std::env::temp_dir().join(format!("soberano-files-torture-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        let dst = base.join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();

        // 1. Conflict policies: Skip, Overwrite, AutoRename (10 collisions)
        let f_src = src.join("report.txt");
        let f_dst = dst.join("report.txt");
        fs::write(&f_src, "NEW_DATA").unwrap();
        fs::write(&f_dst, "OLD_DATA").unwrap();

        let cancel = AtomicBool::new(false);
        let skipped = copy_entries(&[f_src.clone()], &dst, ConflictPolicy::Skip, &cancel, |_| {}).unwrap();
        assert!(skipped.is_empty());
        assert_eq!(fs::read_to_string(&f_dst).unwrap(), "OLD_DATA");

        let overwrote = copy_entries(&[f_src.clone()], &dst, ConflictPolicy::Overwrite, &cancel, |_| {}).unwrap();
        assert_eq!(overwrote.len(), 1);
        assert_eq!(fs::read_to_string(&f_dst).unwrap(), "NEW_DATA");

        for i in 1..=10 {
            let c = copy_entries(&[f_src.clone()], &dst, ConflictPolicy::AutoRename, &cancel, |_| {}).unwrap();
            assert_eq!(c[0].file_name().unwrap(), format!("report ({i}).txt").as_str());
        }

        // 2. Mid-stream cancellation MUST clean up partial destination file!
        let big = src.join("big_2mb.bin");
        fs::write(&big, vec![0xABu8; 2 * 1024 * 1024]).unwrap();
        let cancel_mid = AtomicBool::new(false);
        let res = copy_entries(&[big.clone()], &dst, ConflictPolicy::Overwrite, &cancel_mid, |p| {
            if p.done_bytes > 0 {
                cancel_mid.store(true, Ordering::Relaxed);
            }
        });
        assert!(res.is_err(), "cancelled copy must return Err");
        assert!(
            !dst.join("big_2mb.bin").exists(),
            "cancelled copy MUST NOT leave partial corrupt file behind!"
        );

        // 3. Symlink cycle + dangling symlink copy & delete MUST NOT hang or follow target
        let tree = src.join("tree");
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("ok.txt"), "hello").unwrap();
        symlink(&tree, tree.join("self_loop")).unwrap();
        symlink("/nonexistent/ghost_file", tree.join("dangling")).unwrap();

        let copied_tree = copy_entries(&[tree.clone()], &dst, ConflictPolicy::AutoRename, &cancel, |_| {}).unwrap();
        let copied_loop = copied_tree[0].join("self_loop");
        let copied_dangling = copied_tree[0].join("dangling");
        assert!(fs::symlink_metadata(&copied_loop).unwrap().file_type().is_symlink());
        assert!(fs::symlink_metadata(&copied_dangling).unwrap().file_type().is_symlink());
        delete_permanent(&[copied_tree[0].clone()]).unwrap();
        assert!(tree.join("ok.txt").is_file(), "original tree must survive symlink delete");

        // 4. Undo refusal when original path was recreated (never clobber!)
        let m1 = src.join("move_me.txt");
        fs::write(&m1, "v1").unwrap();
        let pairs = move_entries(&[m1.clone()], &dst, ConflictPolicy::AutoRename, &cancel, |_| {}).unwrap();
        fs::write(&m1, "v2_recreated").unwrap();
        assert!(undo_action(&UndoAction::Moves(pairs)).is_err());
        assert_eq!(fs::read_to_string(&m1).unwrap(), "v2_recreated");

        // 5. chmod +x / -x toggle
        let script = src.join("run.sh");
        fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
        set_executable(&script, true).unwrap();
        assert_ne!(fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0);
        set_executable(&script, false).unwrap();
        assert_eq!(fs::metadata(&script).unwrap().permissions().mode() & 0o111, 0);

        // 6. Archive compress + tar-bomb safe extract + corrupt archive cleanup
        if command_exists("bsdtar") {
            let bomb_dir = base.join("bomb_src");
            let ext_parent = base.join("ext_out");
            fs::create_dir_all(&bomb_dir).unwrap();
            fs::create_dir_all(&ext_parent).unwrap();
            fs::write(bomb_dir.join("a.txt"), "AAA").unwrap();
            fs::write(bomb_dir.join("b.txt"), "BBB").unwrap();

            for ext_name in ["bundle.zip", "bundle.tar.zst"] {
                let arc = compress_paths(
                    &[bomb_dir.join("a.txt"), bomb_dir.join("b.txt")],
                    &bomb_dir,
                    ext_name,
                )
                .unwrap();
                assert!(arc.is_file());
                let out_sub = extract_archive(&arc, &ext_parent).unwrap();
                assert!(out_sub.is_dir());
                assert_eq!(fs::read_to_string(out_sub.join("a.txt")).unwrap(), "AAA");
                assert_eq!(fs::read_to_string(out_sub.join("b.txt")).unwrap(), "BBB");
                // Parent directory must NOT be polluted by loose files (anti tar-bomb)
                assert!(!ext_parent.join("a.txt").exists());
            }

            // Corrupt archive MUST fail and clean up its empty output directory
            let bad_arc = base.join("corrupt.tar.zst");
            fs::write(&bad_arc, b"NOT_A_VALID_ARCHIVE_PAYLOAD_12345").unwrap();
            let before_cnt = fs::read_dir(&ext_parent).unwrap().count();
            assert!(extract_archive(&bad_arc, &ext_parent).is_err());
            let after_cnt = fs::read_dir(&ext_parent).unwrap().count();
            assert_eq!(before_cnt, after_cnt, "corrupt archive left empty dir behind!");
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn mode_tree_summary_conflicts_and_checksums_work() {
        let base = std::env::temp_dir().join(format!("soberano-files-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let sub = base.join("sub");
        let dst = base.join("dst");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&dst).unwrap();

        let f = base.join("hello.txt");
        fs::write(&f, "soberano").unwrap();
        let f2 = sub.join("nested.bin");
        fs::write(&f2, [1u8, 2, 3, 4, 5]).unwrap();
        fs::write(dst.join("hello.txt"), "old").unwrap();

        set_mode(&f, 0o640).unwrap();
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o640);

        let cancel = AtomicBool::new(false);
        let sum = compute_tree_summary(&[base.clone()], &cancel);
        assert_eq!(sum.files, 3);
        assert_eq!(sum.dirs, 2);
        assert_eq!(sum.total_bytes, 8 + 5 + 3);

        let conflicts = detect_conflicts(&[f.clone(), f2.clone()], &dst);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].0, f);

        if command_exists("sha256sum") && command_exists("md5sum") {
            let (sha, md5) = compute_checksums(&f, &cancel).unwrap();
            assert_eq!(sha.len(), 64);
            assert_eq!(md5.len(), 32);
        }

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn chmod_refuses_symlinks_without_modifying_target() {
        let base = std::env::temp_dir().join(format!(
            "soberano-files-symchmod-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let target = base.join("real.txt");
        fs::write(&target, "dados").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();

        let link = base.join("link.txt");
        symlink(&target, &link).unwrap();
        assert!(set_mode(&link, 0o777).is_err());
        assert!(set_executable(&link, true).is_err());
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o600,
            "target permissions must remain untouched"
        );

        let broken = base.join("broken.txt");
        symlink(base.join("nonexistent"), &broken).unwrap();
        assert!(set_mode(&broken, 0o644).is_err());
        let _ = fs::remove_dir_all(&base);
    }
}
