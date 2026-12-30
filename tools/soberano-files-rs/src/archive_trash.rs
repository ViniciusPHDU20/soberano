//! Advanced archive handling (AES-256 password compression/extraction via
//! 7z/bsdtar), archive inspection, real Freedesktop Trash (.trashinfo listing,
//! restore and empty), secure deletion (random + zero overwrite) and Linux
//! Btrfs/XFS reflink (FICLONE) support.

use crate::config::home_dir;
use crate::fs_ops::{command_exists, delete_permanent, unique_dest_path, validate_entry_name};
use crate::volumes::trash_files_dir;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::fs::{symlink, OpenOptionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    TarZst,
    Zip,
    TarGz,
    SevenZip,
}

impl ArchiveFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::TarZst => "tar.zst",
            Self::Zip => "zip",
            Self::TarGz => "tar.gz",
            Self::SevenZip => "7z",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TarZst => "Tar + Zstd",
            Self::Zip => "ZIP",
            Self::TarGz => "Tar + Gzip",
            Self::SevenZip => "7-Zip (AES-256)",
        }
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Self::SevenZip | Self::Zip)
    }

    pub fn supports_header_encryption(self) -> bool {
        matches!(self, Self::SevenZip)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompressionLevel {
    Fast,
    Balanced,
    Maximum,
}

impl CompressionLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Rápido",
            Self::Balanced => "Equilibrado",
            Self::Maximum => "Máximo",
        }
    }

    fn seven_zip_level(self) -> u8 {
        match self {
            Self::Fast => 1,
            Self::Balanced => 5,
            Self::Maximum => 9,
        }
    }

    fn zstd_level(self) -> u8 {
        match self {
            Self::Fast => 1,
            Self::Balanced => 6,
            Self::Maximum => 19,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CompressOptions {
    pub archive_name: String,
    pub format: ArchiveFormat,
    pub level: CompressionLevel,
    pub password: Option<String>,
    pub encrypt_headers: bool,
    pub split_mb: Option<u32>,
}

fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn run_tool_output(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
) -> Result<std::process::Output, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LC_ALL", "C");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd.output()
        .map_err(|e| format!("Falha ao executar {program}: {e}"))
}

fn combined_output(out: &std::process::Output) -> String {
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stderr = stderr.trim();
    if !stderr.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(stderr);
    }
    text
}

fn looks_like_password_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("wrong password")
        || lower.contains("can not open encrypted archive")
        || lower.contains("cannot open encrypted archive")
        || lower.contains("enter password")
        || lower.contains("password is required")
        || lower.contains("encrypted file")
        || lower.contains("senha incorreta")
        || lower.contains("senha necessária")
        || lower.contains("digite a senha")
}

fn source_args(sources: &[PathBuf], base: &Path) -> Vec<String> {
    sources
        .iter()
        .map(|src| {
            if let Ok(rel) = src.strip_prefix(base) {
                if rel.as_os_str().is_empty() {
                    ".".to_string()
                } else {
                    rel.to_string_lossy().into_owned()
                }
            } else {
                src.to_string_lossy().into_owned()
            }
        })
        .collect()
}

fn cleanup_archive_outputs(dest: &Path) {
    let _ = fs::remove_file(dest);
    let (Some(parent), Some(name)) = (
        dest.parent(),
        dest.file_name().and_then(|n| n.to_str()),
    ) else {
        return;
    };
    let prefix = format!("{name}.");
    let Ok(rd) = fs::read_dir(parent) else {
        return;
    };
    for dent in rd.flatten() {
        let fname = dent.file_name();
        let Some(fname) = fname.to_str() else {
            continue;
        };
        if let Some(rest) = fname.strip_prefix(&prefix) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                let _ = fs::remove_file(dent.path());
            }
        }
    }
}

fn collect_archive_outputs(dest: &Path, split: bool) -> Result<Vec<PathBuf>, String> {
    if !split {
        if dest.is_file() {
            return Ok(vec![dest.to_path_buf()]);
        }
        return Err("Arquivo compactado não foi criado.".to_string());
    }
    let (Some(parent), Some(name)) = (
        dest.parent(),
        dest.file_name().and_then(|n| n.to_str()),
    ) else {
        return Err("Destino de compactação inválido.".to_string());
    };
    let prefix = format!("{name}.");
    let mut volumes = Vec::new();
    if let Ok(rd) = fs::read_dir(parent) {
        for dent in rd.flatten() {
            let fname = dent.file_name();
            let Some(fname) = fname.to_str() else {
                continue;
            };
            if let Some(rest) = fname.strip_prefix(&prefix) {
                if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                    volumes.push(dent.path());
                }
            }
        }
    }
    volumes.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    if volumes.is_empty() {
        if dest.is_file() {
            return Ok(vec![dest.to_path_buf()]);
        }
        return Err("Nenhum volume do compactado foi criado.".to_string());
    }
    Ok(volumes)
}

fn run_compress_command(
    program: &str,
    args: &[String],
    cwd: &Path,
    dest: &Path,
    split: bool,
) -> Result<Vec<PathBuf>, String> {
    let out = match run_tool_output(program, args, Some(cwd)) {
        Ok(out) => out,
        Err(err) => {
            cleanup_archive_outputs(dest);
            return Err(err);
        }
    };
    if !out.status.success() {
        let msg = combined_output(&out);
        cleanup_archive_outputs(dest);
        return Err(format!("Falha ao compactar: {}", msg.trim()));
    }
    match collect_archive_outputs(dest, split) {
        Ok(paths) => Ok(paths),
        Err(err) => {
            cleanup_archive_outputs(dest);
            Err(err)
        }
    }
}

pub fn compress_advanced(
    sources: &[PathBuf],
    base_dir: &Path,
    opts: &CompressOptions,
) -> Result<Vec<PathBuf>, String> {
    if sources.is_empty() {
        return Err("Nenhuma origem selecionada para compactar.".to_string());
    }
    let base = absolutize(base_dir);
    if !base.is_dir() {
        return Err(format!("Pasta de destino inválida: {}", base.display()));
    }
    let validated_name = validate_entry_name(&opts.archive_name)?;
    let mut archive_name = validated_name.to_string();
    let suffix = format!(".{}", opts.format.ext());
    if !archive_name.to_ascii_lowercase().ends_with(&suffix)
        && Path::new(&archive_name).extension().is_none()
    {
        archive_name.push_str(&suffix);
    }
    let raw_dest = base.join(&archive_name);
    let split = opts.split_mb.filter(|mb| *mb > 0);
    let dest = {
        let collides = fs::symlink_metadata(&raw_dest).is_ok()
            || (split.is_some()
                && fs::symlink_metadata(PathBuf::from(format!("{}.001", raw_dest.display())))
                    .is_ok());
        if collides {
            unique_dest_path(&base, &archive_name)
        } else {
            raw_dest
        }
    };
    let sources = source_args(sources, &base);
    let password = opts.password.as_deref().filter(|pw| !pw.is_empty());

    if let Some(pw) = password {
        if !opts.format.supports_password() {
            return Err(format!(
                "O formato {} não aceita senha. Use .7z ou .zip para compactar com senha AES-256.",
                opts.format.label()
            ));
        }
        if !command_exists("7z") {
            return Err(
                "7z não está instalado. Instale o p7zip para compactar com senha AES-256."
                    .to_string(),
            );
        }
        let mut args = vec!["a".to_string(), "-y".to_string()];
        match opts.format {
            ArchiveFormat::SevenZip => {
                args.push("-t7z".to_string());
                args.push(format!("-mx={}", opts.level.seven_zip_level()));
                args.push(format!("-p{pw}"));
                if opts.encrypt_headers {
                    args.push("-mhe=on".to_string());
                }
            }
            ArchiveFormat::Zip => {
                args.push("-tzip".to_string());
                args.push("-mem=AES256".to_string());
                args.push(format!("-mx={}", opts.level.seven_zip_level()));
                args.push(format!("-p{pw}"));
            }
            _ => {
                return Err(format!(
                    "O formato {} não aceita senha. Use .7z ou .zip.",
                    opts.format.label()
                ));
            }
        }
        if let Some(mb) = split {
            args.push(format!("-v{mb}m"));
        }
        args.push(dest.to_string_lossy().into_owned());
        args.extend(sources);
        return run_compress_command("7z", &args, &base, &dest, split.is_some());
    }

    match opts.format {
        ArchiveFormat::SevenZip => {
            if !command_exists("7z") {
                return Err(
                    "7z não está instalado. Instale o p7zip para criar arquivos .7z."
                        .to_string(),
                );
            }
            let mut args = vec![
                "a".to_string(),
                "-y".to_string(),
                "-t7z".to_string(),
                format!("-mx={}", opts.level.seven_zip_level()),
            ];
            if let Some(mb) = split {
                args.push(format!("-v{mb}m"));
            }
            args.push(dest.to_string_lossy().into_owned());
            args.extend(sources);
            run_compress_command("7z", &args, &base, &dest, split.is_some())
        }
        ArchiveFormat::Zip => {
            if split.is_some() {
                if !command_exists("7z") {
                    return Err(
                        "7z não está instalado. Necessário para dividir arquivos .zip em volumes."
                            .to_string(),
                    );
                }
                let mut args = vec![
                    "a".to_string(),
                    "-y".to_string(),
                    "-tzip".to_string(),
                    format!("-mx={}", opts.level.seven_zip_level()),
                ];
                if let Some(mb) = split {
                    args.push(format!("-v{mb}m"));
                }
                args.push(dest.to_string_lossy().into_owned());
                args.extend(sources);
                run_compress_command("7z", &args, &base, &dest, true)
            } else if command_exists("bsdtar") {
                let mut args = vec![
                    "-a".to_string(),
                    "-cf".to_string(),
                    dest.to_string_lossy().into_owned(),
                ];
                args.extend(sources);
                run_compress_command("bsdtar", &args, &base, &dest, false)
            } else if command_exists("7z") {
                let mut args = vec![
                    "a".to_string(),
                    "-y".to_string(),
                    "-tzip".to_string(),
                    format!("-mx={}", opts.level.seven_zip_level()),
                    dest.to_string_lossy().into_owned(),
                ];
                args.extend(sources);
                run_compress_command("7z", &args, &base, &dest, false)
            } else {
                Err("Nem bsdtar nem 7z estão instalados para criar arquivos .zip.".to_string())
            }
        }
        ArchiveFormat::TarZst => {
            if !command_exists("bsdtar") {
                return Err(
                    "bsdtar não está instalado para criar arquivos .tar.zst.".to_string(),
                );
            }
            let mut with_level = vec![
                "--zstd".to_string(),
                "--options".to_string(),
                format!("zstd:compression-level={}", opts.level.zstd_level()),
                "-cf".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            with_level.extend(sources.clone());
            match run_compress_command("bsdtar", &with_level, &base, &dest, false) {
                Ok(paths) => Ok(paths),
                Err(_) => {
                    let mut fallback = vec![
                        "--zstd".to_string(),
                        "-cf".to_string(),
                        dest.to_string_lossy().into_owned(),
                    ];
                    fallback.extend(sources);
                    run_compress_command("bsdtar", &fallback, &base, &dest, false)
                }
            }
        }
        ArchiveFormat::TarGz => {
            if !command_exists("bsdtar") {
                return Err(
                    "bsdtar não está instalado para criar arquivos .tar.gz.".to_string(),
                );
            }
            let mut args = vec![
                "-czf".to_string(),
                dest.to_string_lossy().into_owned(),
            ];
            args.extend(sources);
            run_compress_command("bsdtar", &args, &base, &dest, false)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntryInfo {
    pub path: String,
    pub size: u64,
    pub is_dir: bool,
    pub encrypted: bool,
}

#[derive(Clone, Debug)]
pub enum ArchiveInspectResult {
    Entries(Vec<ArchiveEntryInfo>),
    PasswordRequired,
}

fn archive_extension(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    for compound in [".tar.zst", ".tar.gz", ".tar.xz", ".tar.bz2"] {
        if name.ends_with(compound) {
            return compound.trim_start_matches('.').to_string();
        }
    }
    if name.ends_with(".tgz") {
        return "tar.gz".to_string();
    }
    if name.ends_with(".tbz2") || name.ends_with(".tbz") {
        return "tar.bz2".to_string();
    }
    if name.ends_with(".tzst") {
        return "tar.zst".to_string();
    }
    match name.rsplit_once('.') {
        Some((_, ext)) => ext.to_string(),
        None => String::new(),
    }
}

fn parse_7z_slt(stdout: &str) -> Vec<ArchiveEntryInfo> {
    let mut entries = Vec::new();
    let mut current: Option<ArchiveEntryInfo> = None;
    for line in stdout.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() {
            if let Some(entry) = current.take() {
                if !entry.path.is_empty() {
                    entries.push(entry);
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        match key.trim() {
            "Path" => {
                if let Some(prev) = current.take() {
                    if !prev.path.is_empty() {
                        entries.push(prev);
                    }
                }
                current = Some(ArchiveEntryInfo {
                    path: value.to_string(),
                    size: 0,
                    is_dir: false,
                    encrypted: false,
                });
            }
            "Size" => {
                if let Some(entry) = current.as_mut() {
                    entry.size = value.trim().parse().unwrap_or(0);
                }
            }
            "Folder" => {
                if let Some(entry) = current.as_mut() {
                    entry.is_dir = value.trim() == "+";
                }
            }
            "Encrypted" => {
                if let Some(entry) = current.as_mut() {
                    entry.encrypted = value.trim() == "+";
                }
            }
            _ => {}
        }
    }
    if let Some(entry) = current {
        if !entry.path.is_empty() {
            entries.push(entry);
        }
    }
    entries
}

fn inspect_with_7z(
    archive: &Path,
    password: Option<&str>,
) -> Result<ArchiveInspectResult, String> {
    let pwd_arg = password
        .map(|pw| format!("-p{pw}"))
        .unwrap_or_else(|| "-p".to_string());
    let args = vec![
        "l".to_string(),
        "-slt".to_string(),
        "-ba".to_string(),
        pwd_arg,
        archive.to_string_lossy().into_owned(),
    ];
    let out = run_tool_output("7z", &args, None)?;
    let combined = combined_output(&out);
    if !out.status.success() {
        if looks_like_password_error(&combined) {
            return Ok(ArchiveInspectResult::PasswordRequired);
        }
        return Err(format!(
            "Falha ao inspecionar compactado: {}",
            combined.trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let entries = parse_7z_slt(&stdout);
    if entries.is_empty() && looks_like_password_error(&combined) {
        return Ok(ArchiveInspectResult::PasswordRequired);
    }
    Ok(ArchiveInspectResult::Entries(entries))
}

fn parse_bsdtar_line(line: &str) -> Option<ArchiveEntryInfo> {
    let mut tokens: Vec<&str> = Vec::with_capacity(8);
    let bytes = line.as_bytes();
    let mut pos = 0usize;
    while tokens.len() < 8 {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        tokens.push(&line[start..pos]);
    }
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let path = line[pos..].trim_end_matches('\r');
    if path.is_empty() {
        return None;
    }
    let size = tokens[4].parse().unwrap_or(0);
    let is_dir = tokens[0].starts_with('d') || path.ends_with('/');
    Some(ArchiveEntryInfo {
        path: path.to_string(),
        size,
        is_dir,
        encrypted: false,
    })
}

fn inspect_with_bsdtar(archive: &Path) -> Result<ArchiveInspectResult, String> {
    let args = vec![
        "-tvf".to_string(),
        archive.to_string_lossy().into_owned(),
    ];
    let out = run_tool_output("bsdtar", &args, None)?;
    if !out.status.success() {
        let combined = combined_output(&out);
        return Err(format!(
            "Falha ao inspecionar compactado: {}",
            combined.trim()
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let entries = stdout.lines().filter_map(parse_bsdtar_line).collect();
    Ok(ArchiveInspectResult::Entries(entries))
}

pub fn inspect_archive(
    archive: &Path,
    password: Option<&str>,
) -> Result<ArchiveInspectResult, String> {
    if !archive.exists() {
        return Err(format!("Compactado não encontrado: {}", archive.display()));
    }
    let ext = archive_extension(archive);
    let password = password.filter(|pw| !pw.is_empty());
    if matches!(ext.as_str(), "7z" | "zip" | "rar") {
        if command_exists("7z") {
            return inspect_with_7z(archive, password);
        }
        if ext == "zip" && command_exists("bsdtar") {
            return inspect_with_bsdtar(archive);
        }
        return Err("7z não está instalado para inspecionar este formato.".to_string());
    }
    if ext.starts_with("tar.") || ext == "tar" {
        if command_exists("bsdtar") {
            return inspect_with_bsdtar(archive);
        }
        if command_exists("7z") {
            return inspect_with_7z(archive, password);
        }
        return Err("bsdtar/7z não está instalado para inspecionar este compactado.".to_string());
    }
    if command_exists("7z") {
        return inspect_with_7z(archive, password);
    }
    if command_exists("bsdtar") {
        return inspect_with_bsdtar(archive);
    }
    Err("Nenhuma ferramenta de compactação (7z/bsdtar) disponível.".to_string())
}

fn archive_stem(archive: &Path) -> String {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "arquivo".to_string());
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.zst",
        ".tar.gz",
        ".tar.xz",
        ".tar.bz2",
        ".tar",
        ".7z",
        ".zip",
        ".rar",
        ".zst",
        ".gz",
    ] {
        if lower.ends_with(suffix) && name.len() > suffix.len() {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    if name.is_empty() {
        "arquivo".to_string()
    } else {
        name
    }
}

fn validate_selected_member(member: &str) -> Result<(), String> {
    if member.is_empty() {
        return Err("Membro selecionado vazio.".to_string());
    }
    if member.starts_with('/')
        || member.starts_with('\\')
        || member.contains('\0')
        || member
            .split(|c| c == '/' || c == '\\')
            .any(|part| part == "..")
    {
        return Err(format!(
            "Membro selecionado inválido (caminho inseguro): {member}"
        ));
    }
    Ok(())
}

pub fn extract_archive_advanced(
    archive: &Path,
    dest_parent: &Path,
    password: Option<&str>,
    selected_members: Option<&[String]>,
    create_subdir: bool,
) -> Result<PathBuf, String> {
    if !archive.exists() {
        return Err(format!("Compactado não encontrado: {}", archive.display()));
    }
    if let Some(members) = selected_members {
        if members.is_empty() {
            return Err("Nenhum membro selecionado para extração.".to_string());
        }
        for member in members {
            validate_selected_member(member)?;
        }
    }
    let password = password.filter(|pw| !pw.is_empty());
    let members: &[String] = selected_members.unwrap_or(&[]);
    fs::create_dir_all(dest_parent)
        .map_err(|e| format!("Falha ao preparar pasta de destino: {e}"))?;
    let (target, created_target) = if create_subdir {
        let stem = archive_stem(archive);
        let target = unique_dest_path(dest_parent, &stem);
        fs::create_dir_all(&target)
            .map_err(|e| format!("Falha ao criar subpasta de extração: {e}"))?;
        (target, true)
    } else {
        (dest_parent.to_path_buf(), false)
    };

    let cleanup_target = |created: bool, target: &Path| {
        if created {
            let _ = fs::remove_dir_all(target);
        }
    };

    let ext = archive_extension(archive);
    let archive_str = archive.to_string_lossy().into_owned();
    let target_str = target.to_string_lossy().into_owned();
    let requires_7z = matches!(ext.as_str(), "7z" | "rar") || password.is_some();

    if requires_7z {
        if !command_exists("7z") {
            cleanup_target(created_target, &target);
            return Err(
                "7z não está instalado. Necessário para extrair este formato ou arquivo com senha."
                    .to_string(),
            );
        }
        let pwd_arg = password
            .map(|pw| format!("-p{pw}"))
            .unwrap_or_else(|| "-p".to_string());
        let mut args = vec![
            "x".to_string(),
            "-y".to_string(),
            format!("-o{target_str}"),
            pwd_arg,
            archive_str,
        ];
        args.extend(members.iter().cloned());
        let out = match run_tool_output("7z", &args, None) {
            Ok(out) => out,
            Err(err) => {
                cleanup_target(created_target, &target);
                return Err(err);
            }
        };
        if out.status.success() {
            return Ok(target);
        }
        let combined = combined_output(&out);
        cleanup_target(created_target, &target);
        if looks_like_password_error(&combined) {
            return Err(format!(
                "SENHA_NECESSARIA: senha ausente ou incorreta para extrair o compactado. {}",
                combined.trim()
            ));
        }
        return Err(format!(
            "Falha ao extrair compactado: {}",
            combined.trim()
        ));
    }

    let mut errors: Vec<String> = Vec::new();
    if command_exists("bsdtar") {
        let mut args = vec![
            "-xf".to_string(),
            archive_str.clone(),
            "-C".to_string(),
            target_str.clone(),
        ];
        args.extend(members.iter().cloned());
        match run_tool_output("bsdtar", &args, None) {
            Ok(out) if out.status.success() => return Ok(target),
            Ok(out) => {
                let combined = combined_output(&out);
                errors.push(format!("bsdtar: {}", combined.trim()));
            }
            Err(err) => errors.push(err),
        }
        if created_target {
            let _ = fs::remove_dir_all(&target);
            let _ = fs::create_dir_all(&target);
        }
    }
    if command_exists("7z") {
        let mut args = vec![
            "x".to_string(),
            "-y".to_string(),
            format!("-o{target_str}"),
            "-p".to_string(),
            archive_str.clone(),
        ];
        args.extend(members.iter().cloned());
        match run_tool_output("7z", &args, None) {
            Ok(out) if out.status.success() => return Ok(target),
            Ok(out) => {
                let combined = combined_output(&out);
                errors.push(format!("7z: {}", combined.trim()));
            }
            Err(err) => errors.push(err),
        }
        if created_target {
            let _ = fs::remove_dir_all(&target);
            let _ = fs::create_dir_all(&target);
        }
    }
    if ext == "zip" && command_exists("unzip") {
        let mut args = vec![
            "-o".to_string(),
            archive_str.clone(),
            "-d".to_string(),
            target_str.clone(),
        ];
        args.extend(members.iter().cloned());
        match run_tool_output("unzip", &args, None) {
            Ok(out) if out.status.success() => return Ok(target),
            Ok(out) => {
                let combined = combined_output(&out);
                errors.push(format!("unzip: {}", combined.trim()));
            }
            Err(err) => errors.push(err),
        }
    }
    let combined_errors = errors.join(" | ");
    if looks_like_password_error(&combined_errors) {
        cleanup_target(created_target, &target);
        return Err(format!(
            "SENHA_NECESSARIA: senha ausente ou incorreta para extrair o compactado. {combined_errors}"
        ));
    }
    cleanup_target(created_target, &target);
    if combined_errors.is_empty() {
        Err("Nenhuma ferramenta disponível para extrair este compactado.".to_string())
    } else {
        Err(format!("Falha ao extrair compactado: {combined_errors}"))
    }
}

#[derive(Clone, Debug)]
pub struct TrashItem {
    pub file_path: PathBuf,
    pub info_path: PathBuf,
    pub name: String,
    pub original_path: PathBuf,
    pub deletion_date: String,
    pub size: u64,
    pub is_dir: bool,
}

pub fn trash_info_dir() -> PathBuf {
    trash_files_dir()
        .parent()
        .map(|p| p.join("info"))
        .unwrap_or_else(|| home_dir().join(".local/share/Trash/info"))
}

pub fn is_inside_trash(path: &Path) -> bool {
    path.starts_with(trash_files_dir()) || path.starts_with(trash_info_dir())
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((high << 4) | low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

pub fn parse_trashinfo(raw: &str) -> Option<(PathBuf, String)> {
    let mut path: Option<PathBuf> = None;
    let mut deletion_date = String::new();
    for line in raw.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(value) = line.strip_prefix("Path=") {
            let decoded = percent_decode(value)?;
            path = Some(PathBuf::from(decoded));
        } else if let Some(value) = line.strip_prefix("DeletionDate=") {
            deletion_date = value.trim().to_string();
        }
    }
    path.map(|p| (p, deletion_date))
}

pub fn list_trash_items() -> Vec<TrashItem> {
    let info_dir = trash_info_dir();
    let files_dir = trash_files_dir();
    let Ok(rd) = fs::read_dir(&info_dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for dent in rd.flatten() {
        let info_path = dent.path();
        if info_path.extension().and_then(|e| e.to_str()) != Some("trashinfo") {
            continue;
        }
        let Some(stem) = info_path.file_stem() else {
            continue;
        };
        let name = stem.to_string_lossy().into_owned();
        let Ok(raw) = fs::read_to_string(&info_path) else {
            continue;
        };
        let Some((original_path, deletion_date)) = parse_trashinfo(&raw) else {
            continue;
        };
        let file_path = files_dir.join(&name);
        let Ok(meta) = fs::symlink_metadata(&file_path) else {
            continue;
        };
        let is_dir = meta.file_type().is_dir();
        items.push(TrashItem {
            file_path,
            info_path,
            name,
            original_path,
            deletion_date,
            size: if is_dir { 0 } else { meta.len() },
            is_dir,
        });
    }
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

fn copy_entry_no_follow(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        symlink(target, dst)
    } else if ft.is_dir() {
        fs::create_dir_all(dst)?;
        for dent in fs::read_dir(src)? {
            let dent = dent?;
            copy_entry_no_follow(&dent.path(), &dst.join(dent.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(src, dst).map(|_| ())
    }
}

fn restore_one_trash_item(file_path: &Path, info_dir: &Path) -> Result<(), String> {
    let name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nome inválido na lixeira.".to_string())?;
    let info_path = info_dir.join(format!("{name}.trashinfo"));
    let raw = fs::read_to_string(&info_path)
        .map_err(|e| format!("Falha ao ler .trashinfo: {e}"))?;
    let (original, _) =
        parse_trashinfo(&raw).ok_or_else(|| "Arquivo .trashinfo inválido.".to_string())?;
    if !original.is_absolute() {
        return Err("Caminho original inválido no .trashinfo.".to_string());
    }
    if fs::symlink_metadata(file_path).is_err() {
        return Err("Item não existe mais na lixeira.".to_string());
    }
    let parent = original
        .parent()
        .ok_or_else(|| "Caminho original sem pasta pai.".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta de destino: {e}"))?;
    let file_name = original
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Nome original inválido.".to_string())?;
    let dest = if fs::symlink_metadata(&original).is_ok() {
        unique_dest_path(parent, file_name)
    } else {
        original.clone()
    };
    match fs::rename(file_path, &dest) {
        Ok(()) => {}
        Err(err) if err.raw_os_error() == Some(libc::EXDEV) => {
            if let Err(copy_err) = copy_entry_no_follow(file_path, &dest) {
                let cleanup_note = if fs::symlink_metadata(&dest).is_ok() {
                    match delete_permanent(&[dest.clone()]) {
                        Ok(_) => String::new(),
                        Err(ce) => format!(" (aviso ao limpar destino parcial: {ce})"),
                    }
                } else {
                    String::new()
                };
                return Err(format!(
                    "Falha ao copiar item restaurado (origem preservada na lixeira): {copy_err}{cleanup_note}"
                ));
            }
            delete_permanent(&[file_path.to_path_buf()])
                .map_err(|e| format!("Falha ao remover item da lixeira: {e}"))?;
        }
        Err(err) => return Err(format!("Falha ao restaurar item: {err}")),
    }
    fs::remove_file(&info_path)
        .map_err(|e| format!("Item restaurado, mas falha ao remover .trashinfo: {e}"))?;
    Ok(())
}

pub fn restore_trash_items(file_paths: &[PathBuf]) -> Result<usize, String> {
    let info_dir = trash_info_dir();
    let mut restored = 0usize;
    let mut errors = Vec::new();
    for file_path in file_paths {
        match restore_one_trash_item(file_path, &info_dir) {
            Ok(()) => restored += 1,
            Err(err) => errors.push(format!("{}: {err}", file_path.display())),
        }
    }
    if errors.is_empty() {
        Ok(restored)
    } else {
        Err(errors.join("\n"))
    }
}

pub fn empty_trash() -> Result<usize, String> {
    let mut total = 0usize;
    let mut errors = Vec::new();
    for dir in [trash_files_dir(), trash_info_dir()] {
        match fs::read_dir(&dir) {
            Ok(rd) => {
                let mut paths = Vec::new();
                for dent in rd {
                    match dent {
                        Ok(dent) => paths.push(dent.path()),
                        Err(err) => errors.push(format!("{}: {err}", dir.display())),
                    }
                }
                if paths.is_empty() {
                    continue;
                }
                match delete_permanent(&paths) {
                    Ok(n) => total += n,
                    Err(err) => errors.push(err),
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => errors.push(format!("{}: {err}", dir.display())),
        }
    }
    if errors.is_empty() {
        Ok(total)
    } else {
        Err(errors.join("\n"))
    }
}

fn overwrite_file(path: &Path, len: u64, passes: u8, cancel: &AtomicBool) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| format!("Falha ao abrir arquivo para sobrescrita: {e}"))?;
    let mut buffer = vec![0u8; 64 * 1024];
    for pass in 0..passes {
        if cancel.load(Ordering::Relaxed) {
            return Err("Operação cancelada.".to_string());
        }
        let zero_pass = pass + 1 == passes;
        file.seek(SeekFrom::Start(0))
            .map_err(|e| format!("Falha ao posicionar escrita: {e}"))?;
        let mut remaining = len;
        while remaining > 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err("Operação cancelada.".to_string());
            }
            let chunk = remaining.min(buffer.len() as u64) as usize;
            if zero_pass {
                buffer[..chunk].fill(0);
            } else {
                getrandom::getrandom(&mut buffer[..chunk])
                    .map_err(|e| format!("Falha ao gerar bytes aleatórios: {e}"))?;
            }
            file.write_all(&buffer[..chunk])
                .map_err(|e| format!("Falha ao sobrescrever arquivo: {e}"))?;
            remaining -= chunk as u64;
        }
        file.sync_all()
            .map_err(|e| format!("Falha ao sincronizar sobrescrita: {e}"))?;
    }
    Ok(())
}

fn secure_delete_path(
    path: &Path,
    passes: u8,
    cancel: &AtomicBool,
) -> Result<usize, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Operação cancelada.".to_string());
    }
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("Falha ao acessar {}: {e}", path.display()))?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        fs::remove_file(path)
            .map_err(|e| format!("Falha ao remover symlink {}: {e}", path.display()))?;
        return Ok(1);
    }
    if ft.is_dir() {
        let mut count = 0usize;
        let rd = fs::read_dir(path)
            .map_err(|e| format!("Falha ao ler pasta {}: {e}", path.display()))?;
        for dent in rd {
            let dent = dent.map_err(|e| format!("Falha ao listar pasta: {e}"))?;
            count += secure_delete_path(&dent.path(), passes, cancel)?;
        }
        fs::remove_dir(path)
            .map_err(|e| format!("Falha ao remover pasta {}: {e}", path.display()))?;
        return Ok(count + 1);
    }
    if ft.is_file() {
        overwrite_file(path, meta.len(), passes, cancel)?;
        fs::remove_file(path)
            .map_err(|e| format!("Falha ao remover arquivo {}: {e}", path.display()))?;
        return Ok(1);
    }
    fs::remove_file(path)
        .map_err(|e| format!("Falha ao remover entrada {}: {e}", path.display()))?;
    Ok(1)
}

pub fn secure_delete(
    paths: &[PathBuf],
    passes: u8,
    cancel: &AtomicBool,
) -> Result<usize, String> {
    let effective_passes = passes.max(1);
    let mut removed = 0usize;
    let mut errors = Vec::new();
    for path in paths {
        match secure_delete_path(path, effective_passes, cancel) {
            Ok(count) => removed += count,
            Err(err) => errors.push(format!("{}: {err}", path.display())),
        }
    }
    if errors.is_empty() {
        Ok(removed)
    } else {
        Err(errors.join("\n"))
    }
}

pub fn try_reflink_file(src: &Path, dst: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        const FICLONE: libc::c_ulong = 0x4004_9409;
        let Ok(src_file) = File::open(src) else {
            return false;
        };
        let Ok(dst_file) = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(dst)
        else {
            return false;
        };
        let rc = unsafe {
            libc::ioctl(
                dst_file.as_raw_fd(),
                FICLONE,
                src_file.as_raw_fd(),
            )
        };
        if rc == 0 {
            true
        } else {
            drop(dst_file);
            let _ = fs::remove_file(dst);
            false
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (src, dst);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!(
            "soberano-archive-trash-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        base
    }

    fn cleanup(base: &Path) {
        let _ = fs::remove_dir_all(base);
    }

    fn percent_encode_path(path: &Path) -> String {
        let raw = path.to_string_lossy();
        let mut out = String::new();
        for byte in raw.as_bytes() {
            if byte.is_ascii_alphanumeric()
                || matches!(*byte, b'/' | b'-' | b'_' | b'.' | b'~')
            {
                out.push(*byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }

    struct XdgDataGuard {
        old: Option<std::ffi::OsString>,
    }

    impl XdgDataGuard {
        fn set(path: &Path) -> Self {
            let old = std::env::var_os("XDG_DATA_HOME");
            std::env::set_var("XDG_DATA_HOME", path);
            Self { old }
        }
    }

    impl Drop for XdgDataGuard {
        fn drop(&mut self) {
            match &self.old {
                Some(value) => std::env::set_var("XDG_DATA_HOME", value),
                None => std::env::remove_var("XDG_DATA_HOME"),
            }
        }
    }

    static TRASH_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn parse_trashinfo_decodes_percent_encoding_and_date() {
        let raw = "[Trash Info]\nPath=/home/usu%C3%A1rio/%C3%A1rea%20de%20Trabalho/arquivo%20final.txt\nDeletionDate=2026-12-28T09:30:00\n";
        let (path, date) = parse_trashinfo(raw).unwrap();
        assert_eq!(
            path,
            PathBuf::from("/home/usuário/área de Trabalho/arquivo final.txt")
        );
        assert_eq!(date, "2026-12-28T09:30:00");
        assert!(parse_trashinfo("[Trash Info]\nDeletionDate=2026-01-01\n").is_none());
    }

    #[test]
    fn trash_restore_roundtrip_creates_parent_and_avoids_conflict() {
        let _guard = TRASH_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = temp_dir("restore");
        let data_home = base.join("data");
        let xdg_guard = XdgDataGuard::set(&data_home);
        fs::create_dir_all(trash_files_dir()).unwrap();
        fs::create_dir_all(trash_info_dir()).unwrap();

        let original = base
            .join("Documentos")
            .join("nova pasta")
            .join("relatório final.txt");
        let trash_file = trash_files_dir().join("item-1.txt");
        let info_path = trash_info_dir().join("item-1.txt.trashinfo");
        fs::write(&trash_file, "conteúdo restaurado").unwrap();
        fs::write(
            &info_path,
            format!(
                "[Trash Info]\nPath={}\nDeletionDate=2026-12-28T10:00:00\n",
                percent_encode_path(&original)
            ),
        )
        .unwrap();

        let items = list_trash_items();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original_path, original);
        assert_eq!(items[0].deletion_date, "2026-12-28T10:00:00");
        assert_eq!(items[0].name, "item-1.txt");

        assert_eq!(restore_trash_items(&[trash_file.clone()]).unwrap(), 1);
        assert!(!trash_file.exists());
        assert!(!info_path.exists());
        assert_eq!(
            fs::read_to_string(&original).unwrap(),
            "conteúdo restaurado"
        );

        let original2 = base.join("conflito").join("doc.txt");
        fs::create_dir_all(original2.parent().unwrap()).unwrap();
        fs::write(&original2, "antigo").unwrap();
        let trash2 = trash_files_dir().join("item-2.txt");
        let info2 = trash_info_dir().join("item-2.txt.trashinfo");
        fs::write(&trash2, "novo").unwrap();
        fs::write(
            &info2,
            format!(
                "[Trash Info]\nPath={}\nDeletionDate=2026-12-28T11:00:00\n",
                percent_encode_path(&original2)
            ),
        )
        .unwrap();
        assert_eq!(restore_trash_items(&[trash2.clone()]).unwrap(), 1);
        assert_eq!(fs::read_to_string(&original2).unwrap(), "antigo");
        assert_eq!(
            fs::read_to_string(original2.parent().unwrap().join("doc (1).txt")).unwrap(),
            "novo"
        );
        assert!(!trash2.exists());
        assert!(!info2.exists());

        drop(xdg_guard);
        cleanup(&base);
    }

    #[test]
    fn secure_delete_overwrites_and_never_follows_symlink_dir() {
        let base = temp_dir("shred");
        let outside = base.join("fora");
        fs::create_dir_all(&outside).unwrap();
        let precious = outside.join("keep.txt");
        fs::write(&precious, "PRECIOSO").unwrap();

        let solo = base.join("solo.dat");
        fs::write(&solo, b"dados sensiveis").unwrap();
        let cancel = AtomicBool::new(false);
        assert_eq!(secure_delete(&[solo.clone()], 3, &cancel).unwrap(), 1);
        assert!(!solo.exists());

        let work = base.join("work");
        fs::create_dir_all(&work).unwrap();
        let secret = work.join("segredo.bin");
        fs::write(&secret, vec![0xABu8; 128 * 1024]).unwrap();
        symlink(&outside, work.join("link_fora")).unwrap();

        let removed = secure_delete(&[work.clone()], 2, &cancel).unwrap();
        assert!(removed >= 3);
        assert!(!work.exists());
        assert!(precious.exists());
        assert_eq!(fs::read_to_string(&precious).unwrap(), "PRECIOSO");
        cleanup(&base);
    }

    fn make_source_tree(root: &Path) {
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("alfa.txt"), "conteudo alfa\n").unwrap();
        fs::write(root.join("sub").join("beta.txt"), "conteudo beta\n").unwrap();
    }

    #[test]
    fn password_on_tar_formats_is_rejected_with_clear_error() {
        let base = temp_dir("tar-password");
        let file = base.join("nota.txt");
        fs::write(&file, "oi").unwrap();
        let opts = CompressOptions {
            archive_name: "saida.tar.zst".to_string(),
            format: ArchiveFormat::TarZst,
            level: CompressionLevel::Fast,
            password: Some("senha123".to_string()),
            encrypt_headers: false,
            split_mb: None,
        };
        let err = compress_advanced(&[file], &base, &opts).unwrap_err();
        assert!(err.contains(".7z") || err.contains(".zip"), "err={err}");
        cleanup(&base);
    }

    #[test]
    fn sevenzip_aes256_header_encryption_and_selective_extract() {
        if !command_exists("7z") {
            return;
        }
        let base = temp_dir("7z-aes");
        let src = base.join("src");
        make_source_tree(&src);
        let password = "Senha!Aes256#2026";
        let opts = CompressOptions {
            archive_name: "cofre.7z".to_string(),
            format: ArchiveFormat::SevenZip,
            level: CompressionLevel::Balanced,
            password: Some(password.to_string()),
            encrypt_headers: true,
            split_mb: None,
        };
        let outputs = compress_advanced(
            &[src.join("alfa.txt"), src.join("sub")],
            &src,
            &opts,
        )
        .unwrap();
        assert_eq!(outputs.len(), 1);
        let archive = outputs[0].clone();
        assert!(archive.is_file());
        assert_eq!(archive.extension().and_then(|e| e.to_str()), Some("7z"));

        assert!(matches!(
            inspect_archive(&archive, None).unwrap(),
            ArchiveInspectResult::PasswordRequired
        ));
        assert!(matches!(
            inspect_archive(&archive, Some("senha-errada")).unwrap(),
            ArchiveInspectResult::PasswordRequired
        ));

        let entries = match inspect_archive(&archive, Some(password)).unwrap() {
            ArchiveInspectResult::Entries(entries) => entries,
            ArchiveInspectResult::PasswordRequired => panic!("senha correta deveria listar"),
        };
        assert!(entries.iter().any(|e| {
            e.path.ends_with("alfa.txt")
                && !e.is_dir
                && e.size == "conteudo alfa\n".len() as u64
                && e.encrypted
        }));
        assert!(entries
            .iter()
            .any(|e| e.path.ends_with("beta.txt") && !e.is_dir && e.encrypted));

        let dest = base.join("out");
        fs::create_dir_all(&dest).unwrap();
        let selected = vec!["alfa.txt".to_string()];
        let target = extract_archive_advanced(
            &archive,
            &dest,
            Some(password),
            Some(&selected),
            true,
        )
        .unwrap();
        assert!(target.is_dir());
        assert_eq!(
            fs::read_to_string(target.join("alfa.txt")).unwrap(),
            "conteudo alfa\n"
        );
        assert!(!target.join("sub").join("beta.txt").exists());

        let traversal = extract_archive_advanced(
            &archive,
            &dest,
            Some(password),
            Some(&["../fora.txt".to_string()]),
            true,
        );
        assert!(traversal.is_err());

        let wrong = extract_archive_advanced(&archive, &dest, Some("errada"), None, true);
        assert!(wrong.is_err());
        let wrong_msg = wrong.unwrap_err();
        assert!(
            wrong_msg.contains("SENHA_NECESSARIA"),
            "mensagem inesperada: {wrong_msg}"
        );

        cleanup(&base);
    }

    #[test]
    fn zip_aes256_password_roundtrip() {
        if !command_exists("7z") {
            return;
        }
        let base = temp_dir("zip-aes");
        let src = base.join("src");
        make_source_tree(&src);
        let password = "OutraSenha!Zip#2026";
        let opts = CompressOptions {
            archive_name: "cofre.zip".to_string(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Fast,
            password: Some(password.to_string()),
            encrypt_headers: false,
            split_mb: None,
        };
        let outputs = compress_advanced(
            &[src.join("alfa.txt"), src.join("sub")],
            &src,
            &opts,
        )
        .unwrap();
        assert_eq!(outputs.len(), 1);
        let archive = outputs[0].clone();
        assert!(archive.is_file());
        assert_eq!(archive.extension().and_then(|e| e.to_str()), Some("zip"));

        let entries = match inspect_archive(&archive, Some(password)).unwrap() {
            ArchiveInspectResult::Entries(entries) => entries,
            ArchiveInspectResult::PasswordRequired => panic!("zip deveria listar com senha"),
        };
        assert!(entries.iter().any(|e| e.path.ends_with("alfa.txt")));
        assert!(entries.iter().any(|e| e.path.ends_with("beta.txt")));

        let dest = base.join("out");
        fs::create_dir_all(&dest).unwrap();
        let target =
            extract_archive_advanced(&archive, &dest, Some(password), None, true).unwrap();
        assert_eq!(
            fs::read_to_string(target.join("alfa.txt")).unwrap(),
            "conteudo alfa\n"
        );
        assert_eq!(
            fs::read_to_string(target.join("sub").join("beta.txt")).unwrap(),
            "conteudo beta\n"
        );

        let wrong = extract_archive_advanced(&archive, &dest, Some("errada"), None, true);
        assert!(wrong.is_err());
        let wrong_msg = wrong.unwrap_err();
        assert!(
            wrong_msg.contains("SENHA_NECESSARIA"),
            "mensagem inesperada: {wrong_msg}"
        );

        cleanup(&base);
    }

    #[test]
    fn torture_split_volumes_aes256_tar_formats_and_traversal_defense() {
        if !command_exists("7z") {
            return;
        }
        let base = temp_dir("split-torture");
        let src = base.join("src");
        fs::create_dir_all(&src).unwrap();

        // Gera 2.3 MiB pseudo-aleatório incompressível para forçar múltiplos volumes de 1 MiB
        let mut blob = Vec::with_capacity(2_350_000);
        let mut s: u64 = 0xD1B5_4A32_D192_ED03;
        for _ in 0..2_350_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            blob.push((s & 0xFF) as u8);
        }
        fs::write(src.join("dados_incompressiveis.bin"), &blob).unwrap();
        fs::write(src.join("relatório_utf8.txt"), "integridade 100%\n").unwrap();

        let pw = "Split!AES256#Soberano";
        let opts = CompressOptions {
            archive_name: "pacote_split".to_string(),
            format: ArchiveFormat::SevenZip,
            level: CompressionLevel::Fast,
            password: Some(pw.to_string()),
            encrypt_headers: true,
            split_mb: Some(1),
        };
        let volumes = compress_advanced(
            &[
                src.join("dados_incompressiveis.bin"),
                src.join("relatório_utf8.txt"),
            ],
            &src,
            &opts,
        )
        .unwrap();
        assert!(
            volumes.len() >= 2,
            "esperava >= 2 volumes divididos, obtido {}",
            volumes.len()
        );
        let first_vol = volumes[0].clone();
        assert!(
            first_vol.to_string_lossy().ends_with(".7z.001"),
            "primeiro volume inesperado: {}",
            first_vol.display()
        );

        // Sem senha com -mhe=on deve exigir senha
        match inspect_archive(&first_vol, None).unwrap() {
            ArchiveInspectResult::PasswordRequired => {}
            ArchiveInspectResult::Entries(_) => panic!("deveria exigir senha com headers cifrados"),
        }

        // Defesa anti path-traversal na extração seletiva
        let bad_sel = extract_archive_advanced(
            &first_vol,
            &base.join("bad_out"),
            Some(pw),
            Some(&["../escape.txt".to_string()]),
            true,
        );
        assert!(bad_sel.is_err());

        // Extração completa com senha correta restaura 2.3 MiB byte-a-byte
        let out_dir = base.join("out");
        fs::create_dir_all(&out_dir).unwrap();
        let extracted =
            extract_archive_advanced(&first_vol, &out_dir, Some(pw), None, true).unwrap();
        assert_eq!(fs::read(extracted.join("dados_incompressiveis.bin")).unwrap(), blob);
        assert_eq!(
            fs::read_to_string(extracted.join("relatório_utf8.txt")).unwrap(),
            "integridade 100%\n"
        );

        // Roundtrip TAR.ZST + TAR.GZ em nível Maximum
        if command_exists("bsdtar") {
            for fmt in [ArchiveFormat::TarZst, ArchiveFormat::TarGz] {
                let topts = CompressOptions {
                    archive_name: "backup".to_string(),
                    format: fmt,
                    level: CompressionLevel::Maximum,
                    password: None,
                    encrypt_headers: false,
                    split_mb: None,
                };
                let arcs =
                    compress_advanced(&[src.join("relatório_utf8.txt")], &src, &topts).unwrap();
                assert_eq!(arcs.len(), 1);
                let ex =
                    extract_archive_advanced(&arcs[0], &out_dir, None, None, true).unwrap();
                assert_eq!(
                    fs::read_to_string(ex.join("relatório_utf8.txt")).unwrap(),
                    "integridade 100%\n"
                );
            }
        }

        cleanup(&base);
    }

    #[test]
    fn compress_advanced_never_overwrites_existing_archive() {
        if !command_exists("bsdtar") {
            return;
        }
        let base = std::env::temp_dir().join(format!(
            "soberano-arc-noclobber-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let src = base.join("doc.txt");
        fs::write(&src, "novo-conteudo").unwrap();
        let existing = base.join("pacote.tar.zst");
        fs::write(&existing, b"ARQUIVO_ANTERIOR_INTACTO").unwrap();

        let opts = CompressOptions {
            archive_name: "pacote".to_string(),
            format: ArchiveFormat::TarZst,
            level: CompressionLevel::Maximum,
            password: None,
            encrypt_headers: false,
            split_mb: None,
        };
        let created = compress_advanced(&[src], &base, &opts).unwrap();
        assert_eq!(created.len(), 1);
        assert_ne!(created[0], existing, "compactação não pode sobrescrever arquivo existente");
        assert_eq!(fs::read(&existing).unwrap(), b"ARQUIVO_ANTERIOR_INTACTO");
        assert!(created[0].is_file());
        cleanup(&base);
    }
}
