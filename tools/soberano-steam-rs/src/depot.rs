//! Native Steam Depot cryptography, Manifest parsing, Valve chunk decompression
//! (VZa LZMA, VSZa Zstd, PK ZIP), SHA-1 verification, and concurrent CDN downloader.

use crate::proto::{ChunkData, ContentManifestMetadata, ContentManifestPayload, FileMapping};
use crate::vdf::{self, VdfObj};
use aes::cipher::{
    block_padding::Pkcs7, generic_array::GenericArray, BlockDecryptMut, KeyInit, KeyIvInit,
};
use aes::Aes256;
use base64::Engine;
use prost::Message;
use sha1::{Digest, Sha1};
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read};
use std::os::unix::fs::{FileExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

const CDN_PARALLEL_WORKERS: usize = 16;

type CbcDec = cbc::Decryptor<Aes256>;
type EcbDec = ecb::Decryptor<Aes256>;

const MAGIC_PAYLOAD: u32 = 0x71F6_17D0;
const MAGIC_METADATA: u32 = 0x1F48_12BE;
const MAGIC_SIGNATURE: u32 = 0x1B81_B817;
const MAGIC_END: u32 = 0x32C4_15AB;

const FLAG_EXECUTABLE: u32 = 32;
const FLAG_DIRECTORY: u32 = 64;
const FLAG_SYMLINK: u32 = 512;

const MAX_CHUNK_SIZE: usize = 32 * 1024 * 1024;
const MAX_HTTP_CHUNK_BYTES: usize = 36 * 1024 * 1024;
const MAX_HTTP_MANIFEST_BYTES: usize = 64 * 1024 * 1024;
const MAX_MANIFEST_SIZE: usize = 256 * 1024 * 1024;
const MAX_PREALLOC: usize = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct DepotChunk {
    pub sha: Vec<u8>,
    pub offset: u64,
    pub size: u32,
    pub compressed: u32,
}

#[derive(Debug, Clone)]
pub struct DepotFileEntry {
    pub name: String,
    pub size: u64,
    pub sha: Vec<u8>,
    pub chunks: Vec<DepotChunk>,
    pub directory: bool,
    pub executable: bool,
    pub symlink: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DepotManifest {
    pub depot_id: u32,
    pub gid: u64,
    pub encrypted_names: bool,
    pub files: Vec<DepotFileEntry>,
    pub original_size: u64,
    pub compressed_size: u64,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub app_id: u32,
    pub game_name: String,
    pub depot_id: u32,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub speed_bps: f64,
    pub status: String,
    pub finished: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub checked_files: usize,
    pub ok_files: usize,
    pub missing_files: Vec<String>,
    pub corrupt_files: Vec<String>,
}

/// Steam symmetric decryption: first 16 bytes are AES-256-ECB encrypted IV,
/// remainder is AES-256-CBC with PKCS#7 padding.
pub fn symmetric_decrypt(data: &[u8], key: &[u8]) -> Result<Vec<u8>, String> {
    if key.len() != 32 {
        return Err("Chave de depot inválida (esperado 32 bytes)".to_string());
    }
    if data.len() < 32 || data.len() % 16 != 0 {
        return Err("Ciphertext de depot com tamanho inválido".to_string());
    }
    let mut iv = GenericArray::clone_from_slice(&data[..16]);
    EcbDec::new_from_slice(key)
        .map_err(|e| format!("AES-ECB init: {e}"))?
        .decrypt_block_mut(&mut iv);
    let mut body = data[16..].to_vec();
    let plain = CbcDec::new_from_slices(key, &iv)
        .map_err(|e| format!("AES-CBC init: {e}"))?
        .decrypt_padded_mut::<Pkcs7>(&mut body)
        .map_err(|e| format!("AES-CBC unpad: {e}"))?
        .to_vec();
    Ok(plain)
}

pub fn decrypt_filename(b64: &str, key: &[u8]) -> Result<String, String> {
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    let raw = base64::engine::general_purpose::STANDARD
        .decode(&clean)
        .map_err(|e| format!("Base64 filename: {e}"))?;
    let plain = symmetric_decrypt(&raw, key)?;
    let end = plain.iter().position(|b| *b == 0).unwrap_or(plain.len());
    Ok(String::from_utf8_lossy(&plain[..end]).into_owned())
}

pub fn decompress_chunk(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.starts_with(b"VSZa") {
        let payload = data
            .get(8..)
            .ok_or_else(|| "Chunk VSZa truncado".to_string())?;
        let dec = ruzstd::decoding::StreamingDecoder::new(payload)
            .map_err(|e| format!("Zstd init: {e}"))?;
        let mut out = Vec::new();
        dec.take(MAX_CHUNK_SIZE as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("Zstd decode: {e}"))?;
        if out.len() > MAX_CHUNK_SIZE {
            return Err("Chunk VSZa excede limite de 32 MiB".to_string());
        }
        Ok(out)
    } else if data.starts_with(b"VZa") {
        if data.len() < 22 || !data.ends_with(b"zv") {
            return Err("Chunk VZa malformado".to_string());
        }
        let footer = &data[data.len() - 10..];
        let size = u32::from_le_bytes(footer[4..8].try_into().unwrap()) as u64;
        if size > MAX_CHUNK_SIZE as u64 {
            return Err("Chunk VZa excede limite de 32 MiB".to_string());
        }
        let props = &data[7..12];
        let body = &data[12..data.len() - 10];
        let dict = u32::from_le_bytes(props[1..5].try_into().unwrap());
        let mut dec = lzma_rust2::LzmaReader::new_with_props(
            body,
            size,
            props[0],
            dict.min(size as u32),
            None,
        )
        .map_err(|e| format!("LZMA init: {e}"))?;
        let mut out = Vec::with_capacity((size as usize).min(MAX_PREALLOC));
        dec.by_ref()
            .take(size)
            .read_to_end(&mut out)
            .map_err(|e| format!("LZMA decode: {e}"))?;
        Ok(out)
    } else if data.starts_with(b"PK") {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("ZIP chunk: {e}"))?;
        let file = archive
            .by_index(0)
            .map_err(|e| format!("ZIP entry 0: {e}"))?;
        if file.size() > MAX_CHUNK_SIZE as u64 {
            return Err("Chunk ZIP excede limite de 32 MiB".to_string());
        }
        let mut out = Vec::with_capacity((file.size() as usize).min(MAX_PREALLOC));
        file.take(MAX_CHUNK_SIZE as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("ZIP read: {e}"))?;
        if out.len() > MAX_CHUNK_SIZE {
            return Err("Chunk ZIP excede limite de 32 MiB".to_string());
        }
        Ok(out)
    } else {
        Err("Formato de compressão de chunk desconhecido".to_string())
    }
}

pub fn decode_and_verify_chunk(raw: &[u8], key: &[u8], expected_sha1: &[u8]) -> Result<Vec<u8>, String> {
    let plain = symmetric_decrypt(raw, key)?;
    let decompressed = decompress_chunk(&plain)?;
    if expected_sha1.len() != 20 || Sha1::digest(&decompressed).as_slice() != expected_sha1 {
        return Err("Falha na verificação SHA-1 do chunk".to_string());
    }
    Ok(decompressed)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl DepotManifest {
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let mut pos = 0usize;
        let mut manifest = DepotManifest::default();
        let mut payload = None;
        let read_u32 = |p: usize| -> Option<u32> {
            let slice = data.get(p..p.checked_add(4)?)?;
            Some(u32::from_le_bytes(slice.try_into().unwrap()))
        };
        while let Some(magic) = read_u32(pos) {
            pos += 4;
            if magic == MAGIC_END {
                break;
            }
            let len = read_u32(pos).ok_or_else(|| "Manifest truncado".to_string())? as usize;
            pos += 4;
            let end = pos
                .checked_add(len)
                .ok_or_else(|| "Overflow de seção no manifest".to_string())?;
            let body = data
                .get(pos..end)
                .ok_or_else(|| "Seção truncada no manifest".to_string())?;
            pos = end;
            match magic {
                MAGIC_PAYLOAD => {
                    payload = Some(
                        ContentManifestPayload::decode(body)
                            .map_err(|e| format!("Payload proto: {e}"))?,
                    );
                }
                MAGIC_METADATA => {
                    let meta = ContentManifestMetadata::decode(body)
                        .map_err(|e| format!("Metadata proto: {e}"))?;
                    manifest.depot_id = meta.depot_id.unwrap_or(0);
                    manifest.gid = meta.gid_manifest.unwrap_or(0);
                    manifest.encrypted_names = meta.filenames_encrypted.unwrap_or(false);
                    manifest.original_size = meta.cb_disk_original.unwrap_or(0);
                    manifest.compressed_size = meta.cb_disk_compressed.unwrap_or(0);
                }
                MAGIC_SIGNATURE => {}
                other => return Err(format!("Seção de manifest desconhecida: {other:#x}")),
            }
        }
        let payload = payload.ok_or_else(|| "Manifest sem lista de arquivos".to_string())?;
        manifest.files = payload
            .mappings
            .into_iter()
            .map(|f| {
                let flags = f.flags.unwrap_or(0);
                let mut chunks: Vec<DepotChunk> = f
                    .chunks
                    .into_iter()
                    .map(|c| DepotChunk {
                        sha: c.sha.unwrap_or_default(),
                        offset: c.offset.unwrap_or(0),
                        size: c.cb_original.unwrap_or(0),
                        compressed: c.cb_compressed.unwrap_or(0),
                    })
                    .collect();
                chunks.sort_by_key(|c| c.offset);
                DepotFileEntry {
                    name: f.filename.unwrap_or_default().replace('\\', "/"),
                    size: f.size.unwrap_or(0),
                    sha: f.sha_content.unwrap_or_default(),
                    chunks,
                    directory: flags & FLAG_DIRECTORY != 0,
                    executable: flags & FLAG_EXECUTABLE != 0,
                    symlink: if flags & FLAG_SYMLINK != 0 {
                        f.linktarget.filter(|s| !s.is_empty())
                    } else {
                        None
                    },
                }
            })
            .collect();
        if manifest.original_size == 0 {
            manifest.original_size = manifest.files.iter().map(|f| f.size).sum();
        }
        if manifest.compressed_size == 0 {
            manifest.compressed_size = manifest
                .files
                .iter()
                .flat_map(|f| &f.chunks)
                .map(|c| c.compressed as u64)
                .sum();
        }
        Ok(manifest)
    }

    pub fn from_cdn_zip(zipped: &[u8]) -> Result<Self, String> {
        let mut archive =
            zip::ZipArchive::new(Cursor::new(zipped)).map_err(|e| format!("Manifest zip: {e}"))?;
        let entry = archive
            .by_index(0)
            .map_err(|e| format!("Manifest zip entry: {e}"))?;
        if entry.size() > MAX_MANIFEST_SIZE as u64 {
            return Err("Manifest excede 256 MiB".to_string());
        }
        let mut raw = Vec::with_capacity((entry.size() as usize).min(MAX_PREALLOC));
        entry
            .take(MAX_MANIFEST_SIZE as u64 + 1)
            .read_to_end(&mut raw)
            .map_err(|e| format!("Manifest read: {e}"))?;
        if raw.len() > MAX_MANIFEST_SIZE {
            return Err("Manifest excede 256 MiB".to_string());
        }
        Self::parse(&raw)
    }

    pub fn decrypt_names(&mut self, key: &[u8]) -> Result<(), String> {
        if !self.encrypted_names {
            return Ok(());
        }
        for f in &mut self.files {
            f.name = decrypt_filename(&f.name, key)?.replace('\\', "/");
            if let Some(link) = &f.symlink {
                f.symlink = Some(decrypt_filename(link, key)?);
            }
        }
        self.encrypted_names = false;
        Ok(())
    }

    /// Encodes a clean decrypted manifest suitable for Steam's `depotcache/`.
    pub fn to_depotcache_bytes(&self) -> Vec<u8> {
        let payload = ContentManifestPayload {
            mappings: self
                .files
                .iter()
                .map(|f| {
                    let mut flags = 0u32;
                    if f.directory {
                        flags |= FLAG_DIRECTORY;
                    }
                    if f.executable {
                        flags |= FLAG_EXECUTABLE;
                    }
                    if f.symlink.is_some() {
                        flags |= FLAG_SYMLINK;
                    }
                    FileMapping {
                        filename: Some(f.name.replace('/', "\\")),
                        size: Some(f.size),
                        flags: Some(flags),
                        sha_content: Some(f.sha.clone()),
                        linktarget: f.symlink.clone(),
                        chunks: f
                            .chunks
                            .iter()
                            .map(|c| ChunkData {
                                sha: Some(c.sha.clone()),
                                crc: None,
                                offset: Some(c.offset),
                                cb_original: Some(c.size),
                                cb_compressed: Some(c.compressed),
                            })
                            .collect(),
                    }
                })
                .collect(),
        };
        let meta = ContentManifestMetadata {
            depot_id: Some(self.depot_id),
            gid_manifest: Some(self.gid),
            creation_time: Some(now_unix_u32()),
            filenames_encrypted: Some(false),
            cb_disk_original: Some(self.original_size),
            cb_disk_compressed: Some(self.compressed_size),
            unique_chunks: None,
        };
        let mut out = Vec::new();
        for (magic, body) in [
            (MAGIC_PAYLOAD, payload.encode_to_vec()),
            (MAGIC_METADATA, meta.encode_to_vec()),
            (MAGIC_SIGNATURE, Vec::new()),
        ] {
            out.extend_from_slice(&magic.to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&body);
        }
        out.extend_from_slice(&MAGIC_END.to_le_bytes());
        out
    }
}

fn now_unix_u32() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

/// Validates relative path inside a depot so crafted manifests cannot traverse outside install_dir.
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel_clean = rel.trim_start_matches('/').replace('\\', "/");
    let mut out = root.to_path_buf();
    for comp in Path::new(&rel_clean).components() {
        match comp {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return Err(format!("Caminho inseguro no manifest: '{rel}'")),
        }
    }
    Ok(out)
}

/// Validates a Steam PICS `installdir` folder name strictly as a single safe directory component
/// inside `steamapps/common/` (blocks empty names, `.`, `..`, hidden staging prefixes, separators,
/// NUL bytes and control characters).
pub fn validate_install_dir_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.chars().any(|c| c.is_control())
    {
        return Err(format!(
            "Nome de pasta de instalação inválido nos metadados Steam: '{raw}'"
        ));
    }
    let mut comps = Path::new(name).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(name.to_string()),
        _ => Err(format!(
            "Nome de pasta de instalação não é um componente simples: '{raw}'"
        )),
    }
}

/// Validates that a symlink entry declared by a Steam depot manifest stays strictly inside
/// `install_root` (rejects empty, NUL, absolute targets, drive prefixes, and `..` escapes).
pub fn validate_manifest_symlink(
    install_root: &Path,
    link_path: &Path,
    link_target: &str,
) -> Result<(), String> {
    let trimmed = link_target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Symlink vazio ou inválido no manifest Steam.".to_string());
    }
    let normalized = trimmed.replace('\\', "/");
    if normalized.starts_with('/')
        || (normalized.len() >= 2 && normalized.as_bytes()[1] == b':')
    {
        return Err(format!(
            "Symlink absoluto bloqueado no manifest Steam: '{link_target}'"
        ));
    }
    let rel_parent = link_path
        .parent()
        .and_then(|p| p.strip_prefix(install_root).ok())
        .ok_or_else(|| format!("Caminho de symlink fora da raiz: {}", link_path.display()))?;
    let mut depth_stack: Vec<String> = rel_parent
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(s) => depth_stack.push(s.to_string_lossy().to_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                if depth_stack.pop().is_none() {
                    return Err(format!(
                        "Symlink escapa da pasta de instalação: '{link_target}'"
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "Destino de symlink proibido no manifest Steam: '{link_target}'"
                ));
            }
        }
    }
    Ok(())
}

struct ByteBudget {
    max_bytes: usize,
    received: usize,
}

impl ByteBudget {
    fn new(max_bytes: usize, content_length: Option<u64>, label: &str) -> Result<Self, String> {
        if let Some(len) = content_length {
            if len > max_bytes as u64 {
                return Err(format!(
                    "Resposta HTTP ({label}) excede limite de {max_bytes} B (Content-Length={len} B)"
                ));
            }
        }
        Ok(Self {
            max_bytes,
            received: 0,
        })
    }

    fn record(&mut self, n: usize, label: &str) -> Result<(), String> {
        let next = self
            .received
            .checked_add(n)
            .ok_or_else(|| format!("Overflow de tamanho HTTP em {label}"))?;
        if next > self.max_bytes {
            return Err(format!(
                "Stream HTTP ({label}) excedeu limite máximo de {} B (recebido >= {next} B)",
                self.max_bytes
            ));
        }
        self.received = next;
        Ok(())
    }
}

async fn read_body_limited(
    mut resp: reqwest::Response,
    max_bytes: usize,
    cancel: &AtomicBool,
    label: &str,
    cancel_msg: &str,
) -> Result<Vec<u8>, String> {
    let cl = resp.content_length();
    let mut budget = ByteBudget::new(max_bytes, cl, label)?;
    let initial_cap = cl
        .map(|l| (l as usize).min(max_bytes).min(MAX_PREALLOC))
        .unwrap_or(0);
    let mut out = Vec::with_capacity(initial_cap);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Erro lendo stream HTTP ({label}): {e}"))?
    {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancel_msg.to_string());
        }
        budget.record(chunk.len(), label)?;
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Validates manifest structure and guarantees every non-empty regular file and chunk carries
/// a valid 20-byte SHA-1 hash before starting downloads or reusing paused staging files.
pub fn validate_manifest_integrity(manifest: &DepotManifest) -> Result<(), String> {
    if manifest.encrypted_names {
        return Err(format!(
            "Manifest do depot {} ainda está com nomes criptografados.",
            manifest.depot_id
        ));
    }
    for entry in &manifest.files {
        let _ = safe_join(Path::new("/staging_check"), &entry.name)?;
        if entry.directory || entry.symlink.is_some() {
            continue;
        }
        if entry.size > 0 && entry.sha.len() != 20 {
            return Err(format!(
                "Manifest do depot {} sem SHA-1 válido para '{}' ({} B) — recusando prosseguir sem verificação de hash.",
                manifest.depot_id, entry.name, entry.size
            ));
        }
        for chunk in &entry.chunks {
            if chunk.sha.len() != 20 {
                return Err(format!(
                    "Chunk sem SHA-1 de 20 bytes no depot {} ('{}').",
                    manifest.depot_id, entry.name
                ));
            }
            if chunk.size as usize > MAX_CHUNK_SIZE {
                return Err(format!(
                    "Chunk excede limite de {MAX_CHUNK_SIZE} B no depot {} ('{}').",
                    manifest.depot_id, entry.name
                ));
            }
            let end = chunk
                .offset
                .checked_add(chunk.size as u64)
                .ok_or_else(|| format!("Overflow de offset em '{}'", entry.name))?;
            if end > entry.size {
                return Err(format!(
                    "Chunk fora dos limites do arquivo '{}' ({end} > {}).",
                    entry.name, entry.size
                ));
            }
        }
    }
    Ok(())
}

/// Safely creates directory components under `staging_root` ONE component at a time,
/// rejecting any pre-existing symlink along the path so paused staging reuse can never escape.
fn ensure_confined_staging_dir(
    staging_canon: &Path,
    rel: &str,
    include_leaf: bool,
) -> Result<PathBuf, String> {
    let rel_clean = rel.trim_start_matches('/').replace('\\', "/");
    let comps: Vec<Component<'_>> = Path::new(&rel_clean).components().collect();
    let mut normal_parts = Vec::new();
    for c in comps {
        match c {
            Component::Normal(p) => normal_parts.push(p),
            Component::CurDir => {}
            _ => return Err(format!("Caminho inseguro no manifest: '{rel}'")),
        }
    }
    let dir_count = if include_leaf {
        normal_parts.len()
    } else {
        normal_parts.len().saturating_sub(1)
    };
    let mut cur = staging_canon.to_path_buf();
    for part in &normal_parts[..dir_count] {
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "Symlink preexistente bloqueado no staging: '{}'",
                        cur.display()
                    ));
                }
                if !meta.is_dir() {
                    return Err(format!(
                        "Componente de diretório no staging não é pasta real: '{}'",
                        cur.display()
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&cur)
                    .map_err(|err| format!("mkdir {}: {err}", cur.display()))?;
            }
            Err(e) => return Err(format!("Erro inspecionando '{}': {e}", cur.display())),
        }
        let cur_canon = fs::canonicalize(&cur)
            .map_err(|e| format!("Falha ao canonicalizar '{}': {e}", cur.display()))?;
        if !cur_canon.starts_with(staging_canon) {
            return Err(format!(
                "Diretório escapou da raiz de staging: '{}'",
                cur.display()
            ));
        }
    }
    if !include_leaf {
        if let Some(leaf) = normal_parts.last() {
            cur.push(leaf);
        }
    }
    Ok(cur)
}

fn ensure_parent_confined(root_canon: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| format!("Caminho sem diretório pai: {}", target.display()))?;
    let parent_canon = fs::canonicalize(parent)
        .map_err(|e| format!("Falha ao validar diretório '{}': {e}", parent.display()))?;
    if !parent_canon.starts_with(root_canon) {
        return Err(format!(
            "Escrita bloqueada fora da pasta de staging: {}",
            target.display()
        ));
    }
    if let Ok(meta) = fs::symlink_metadata(target) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Symlink preexistente bloqueado no destino de arquivo: '{}'",
                target.display()
            ));
        }
    }
    Ok(())
}

/// Verifies every regular file declared by `parsed_manifests` inside `staging_root`
/// (existence, non-symlink, exact size, and mandatory full-file SHA-1 digest for non-empty files).
pub fn verify_staged_manifests(
    staging_root: &Path,
    parsed_manifests: &[(DepotManifest, Vec<u8>)],
) -> Result<(), String> {
    let root_canon = fs::canonicalize(staging_root)
        .map_err(|e| format!("Pasta de staging inacessível: {e}"))?;
    for (manifest, _) in parsed_manifests {
        for entry in &manifest.files {
            if entry.directory || entry.symlink.is_some() {
                continue;
            }
            let target = safe_join(&root_canon, &entry.name)?;
            let meta = fs::symlink_metadata(&target).map_err(|_| {
                format!(
                    "Arquivo ausente na verificação pós-download: '{}'",
                    entry.name
                )
            })?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!(
                    "Tipo de arquivo inesperado no staging: '{}'",
                    entry.name
                ));
            }
            let target_canon = fs::canonicalize(&target)
                .map_err(|e| format!("Falha ao validar '{}': {e}", entry.name))?;
            if !target_canon.starts_with(&root_canon) {
                return Err(format!("Arquivo fora do staging: '{}'", entry.name));
            }
            if meta.len() != entry.size {
                return Err(format!(
                    "Tamanho divergente em '{}': esperado {} B, gravado {} B",
                    entry.name,
                    entry.size,
                    meta.len()
                ));
            }
            if entry.size > 0 && entry.sha.len() != 20 {
                return Err(format!(
                    "Verificação SHA-1 indisponível (hash ausente/inválido no manifest) para '{}'.",
                    entry.name
                ));
            }
            if entry.sha.len() == 20 {
                let mut f = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(&target)
                    .map_err(|e| format!("Falha ao ler '{}' para SHA-1: {e}", entry.name))?;
                let mut hasher = Sha1::new();
                let mut buf = [0u8; 65536];
                loop {
                    let n = f
                        .read(&mut buf)
                        .map_err(|e| format!("Erro lendo '{}': {e}", entry.name))?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                if hasher.finalize().as_slice() != entry.sha.as_slice() {
                    return Err(format!(
                        "SHA-1 corrompido na verificação final de '{}'",
                        entry.name
                    ));
                }
            }
        }
    }
    Ok(())
}

struct StagingDirGuard {
    path: PathBuf,
    committed: bool,
    keep_on_pause: Arc<AtomicBool>,
}

impl StagingDirGuard {
    fn new(path: PathBuf, keep_on_pause: Arc<AtomicBool>) -> Self {
        Self {
            path,
            committed: false,
            keep_on_pause,
        }
    }

    fn disarm(&mut self) {
        self.committed = true;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if !self.committed
            && !self.keep_on_pause.load(Ordering::Relaxed)
            && self.path.exists()
        {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Returns the user-facing stop message distinguishing an explicit pause (staging kept)
/// from a cancellation (staging removed).
pub fn cancel_reason(keep_staging_on_pause: &AtomicBool) -> &'static str {
    if keep_staging_on_pause.load(Ordering::Relaxed) {
        "Download pausado pelo usuário"
    } else {
        "Download cancelado pelo usuário"
    }
}

/// Safely removes `<library_root>/steamapps/downloading/<app_id>` with strict canonical
/// confinement (must be a non-symlink direct child of `steamapps/downloading/`).
pub fn discard_paused_staging(library_root: &Path, app_id: u32) -> Result<u64, String> {
    if app_id == 0 {
        return Err("AppID inválido.".to_string());
    }
    let dl_root = library_root.join("steamapps").join("downloading");
    if !dl_root.is_dir() {
        return Ok(0);
    }
    let dl_canon = fs::canonicalize(&dl_root)
        .map_err(|e| format!("Pasta downloading inacessível: {e}"))?;
    let target = dl_canon.join(app_id.to_string());
    let Ok(meta) = fs::symlink_metadata(&target) else {
        return Ok(0);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Recusando remover staging inválido ou symlink.".to_string());
    }
    let target_canon = fs::canonicalize(&target)
        .map_err(|e| format!("Falha ao resolver staging: {e}"))?;
    if target_canon.parent() != Some(dl_canon.as_path()) {
        return Err("Caminho de staging escapou de steamapps/downloading.".to_string());
    }
    let mut bytes = 0u64;
    let mut stack = vec![target_canon.clone()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = fs::read_dir(&cur) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            if let Ok(m) = fs::symlink_metadata(&p) {
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_dir() {
                    stack.push(p);
                } else if m.is_file() {
                    bytes = bytes.saturating_add(m.len());
                }
            }
        }
    }
    fs::remove_dir_all(&target_canon)
        .map_err(|e| format!("Falha ao descartar staging pausado: {e}"))?;
    Ok(bytes)
}

/// Atomically publishes a verified `staging_root` to `final_install_root`.
/// If `final_install_root` already exists (repair/update), moves it to `backup_root`
/// first and restores it automatically if publishing fails.
pub fn publish_staged_install(
    staging_root: &Path,
    final_install_root: &Path,
    backup_root: &Path,
) -> Result<bool, String> {
    if let Some(parent) = final_install_root.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar {}: {e}", parent.display()))?;
    }
    let mut had_backup = false;
    if final_install_root.exists() {
        if backup_root.exists() {
            let _ = fs::remove_dir_all(backup_root);
        }
        fs::rename(final_install_root, backup_root).map_err(|e| {
            format!(
                "Falha ao mover instalação anterior para backup temporário: {e}"
            )
        })?;
        had_backup = true;
    }
    if let Err(e) = fs::rename(staging_root, final_install_root) {
        if had_backup {
            let _ = fs::rename(backup_root, final_install_root);
        }
        return Err(format!(
            "Falha ao publicar pasta verificada em {}: {e}",
            final_install_root.display()
        ));
    }
    Ok(had_backup)
}

/// Verifies an installed game against any cached `depotcache/<depot>_<manifest>.manifest`.
pub fn verify_installed_game(
    library_root: &Path,
    install_dir: &Path,
    installed_depots: &[(u32, u64)],
) -> Result<VerifyReport, String> {
    let mut report = VerifyReport {
        checked_files: 0,
        ok_files: 0,
        missing_files: Vec::new(),
        corrupt_files: Vec::new(),
    };
    let depotcache = library_root.join("depotcache");
    let alt_depotcache = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".local/share/Steam/depotcache"));

    let mut found_any_manifest = false;
    for &(depot_id, gid) in installed_depots {
        let fname = format!("{depot_id}_{gid}.manifest");
        let cand = if depotcache.join(&fname).is_file() {
            Some(depotcache.join(&fname))
        } else {
            alt_depotcache
                .as_ref()
                .map(|d| d.join(&fname))
                .filter(|p| p.is_file())
        };
        let Some(mpath) = cand else { continue };
        found_any_manifest = true;
        let bytes = fs::read(&mpath).map_err(|e| format!("{}: {e}", mpath.display()))?;
        let manifest = DepotManifest::parse(&bytes)?;
        if manifest.encrypted_names {
            continue;
        }
        for entry in &manifest.files {
            if entry.directory || entry.symlink.is_some() {
                continue;
            }
            let target = safe_join(install_dir, &entry.name)?;
            report.checked_files += 1;
            if !target.is_file() {
                report.missing_files.push(entry.name.clone());
                continue;
            }
            if entry.sha.len() == 20 {
                let mut f = File::open(&target).map_err(|e| format!("{}: {e}", target.display()))?;
                let mut hasher = Sha1::new();
                let mut buf = [0u8; 65536];
                loop {
                    let n = f.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
                if hasher.finalize().as_slice() == entry.sha.as_slice() {
                    report.ok_files += 1;
                } else {
                    report.corrupt_files.push(entry.name.clone());
                }
            } else {
                let len = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
                if len == entry.size {
                    report.ok_files += 1;
                } else {
                    report.corrupt_files.push(entry.name.clone());
                }
            }
        }
    }

    if !found_any_manifest {
        // Fallback: verify install directory exists and count files
        if !install_dir.is_dir() {
            return Err(format!(
                "Diretório de instalação ausente: {}",
                install_dir.display()
            ));
        }
        let mut count = 0usize;
        fn count_files(dir: &Path, acc: &mut usize) {
            if let Ok(rd) = fs::read_dir(dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.is_dir() {
                        count_files(&p, acc);
                    } else if p.is_file() {
                        *acc += 1;
                    }
                }
            }
        }
        count_files(install_dir, &mut count);
        report.checked_files = count;
        report.ok_files = count;
    }

    Ok(report)
}

#[derive(Debug, Clone)]
pub struct DepotDownloadSpec {
    pub depot_id: u32,
    pub manifest_id: u64,
    pub manifest_request_code: u64,
    pub depot_key: Vec<u8>,
}

/// Downloads and installs one or more Steam depots directly from Steam CDN servers
/// using a 16-worker concurrent async HTTP pool, multi-threaded AES-256/Zstd/LZMA/SHA-1
/// decoding, lock-free `pwrite64` (`FileExt::write_all_at`) offset writes, and SHA-1 resume,
/// then writes a valid official `appmanifest_<appid>.acf` + `depotcache/*.manifest`.
#[allow(dead_code)]
pub async fn download_and_install_depots<F>(
    http: &reqwest::Client,
    cdn_hosts: &[String],
    app_id: u32,
    game_name: &str,
    install_dir_name: &str,
    build_id: u32,
    owner_steam_id: u64,
    library_root: &Path,
    specs: &[DepotDownloadSpec],
    cancel: Arc<AtomicBool>,
    progress_cb: F,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    download_and_install_depots_ex(
        http,
        cdn_hosts,
        app_id,
        game_name,
        install_dir_name,
        build_id,
        owner_steam_id,
        library_root,
        specs,
        cancel,
        Arc::new(AtomicBool::new(false)),
        progress_cb,
    )
    .await
}

/// Extended depot downloader with Pause/SHA-1-Resume staging semantics:
/// - Downloads exclusively into `<library_root>/steamapps/downloading/<app_id>/`
/// - On explicit Pause (`keep_staging_on_pause == true`), preserves staged files cleanly
///   so Phase A's SHA-1 chunk resume skips already-downloaded chunks on next launch
/// - On Cancel or any error (`keep_staging_on_pause == false`), RAII `StagingDirGuard`
///   deletes the staging directory completely so zero partial files remain on disk
/// - Verifies full-file SHA-1 + size before atomically publishing to `steamapps/common/`.
pub async fn download_and_install_depots_ex<F>(
    http: &reqwest::Client,
    cdn_hosts: &[String],
    app_id: u32,
    game_name: &str,
    install_dir_name: &str,
    build_id: u32,
    owner_steam_id: u64,
    library_root: &Path,
    specs: &[DepotDownloadSpec],
    cancel: Arc<AtomicBool>,
    keep_staging_on_pause: Arc<AtomicBool>,
    progress_cb: F,
) -> Result<(), String>
where
    F: Fn(DownloadProgress) + Send + Sync + 'static,
{
    if cdn_hosts.is_empty() {
        return Err("Nenhum servidor CDN disponível da Steam".to_string());
    }
    let safe_dir_name = validate_install_dir_name(install_dir_name)?;
    let progress_cb = Arc::new(progress_cb);
    let common_dir = library_root.join("steamapps").join("common");
    let final_install_root = common_dir.join(&safe_dir_name);
    let staging_root = library_root
        .join("steamapps")
        .join("downloading")
        .join(app_id.to_string());
    let resuming_existing = staging_root.is_dir();
    fs::create_dir_all(&staging_root)
        .map_err(|e| format!("Falha criando staging {}: {e}", staging_root.display()))?;
    let mut staging_guard =
        StagingDirGuard::new(staging_root.clone(), Arc::clone(&keep_staging_on_pause));
    let staging_canon = fs::canonicalize(&staging_root)
        .map_err(|e| format!("Falha ao resolver pasta de staging: {e}"))?;
    let install_root = staging_root;

    if resuming_existing {
        progress_cb(DownloadProgress {
            app_id,
            game_name: game_name.to_string(),
            depot_id: specs.first().map(|s| s.depot_id).unwrap_or(0),
            bytes_done: 0,
            bytes_total: 0,
            speed_bps: 0.0,
            status: "Retomando staging pausado (verificando chunks via SHA-1)...".to_string(),
            finished: false,
            error: None,
        });
    }

    let mut parsed_manifests: Vec<(DepotManifest, Vec<u8>)> = Vec::new();
    let mut total_bytes = 0u64;

    for (idx, spec) in specs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(cancel_reason(&keep_staging_on_pause).to_string());
        }
        progress_cb(DownloadProgress {
            app_id,
            game_name: game_name.to_string(),
            depot_id: spec.depot_id,
            bytes_done: 0,
            bytes_total: 0,
            speed_bps: 0.0,
            status: format!("Baixando manifest do depot {}...", spec.depot_id),
            finished: false,
            error: None,
        });
        // Try multiple Steam CDN hosts (plus official Fastly CDN fallback) so one unreachable
        // regional cache server never aborts the install.
        let mut try_hosts: Vec<String> = Vec::new();
        for offset in 0..cdn_hosts.len().min(4) {
            try_hosts.push(cdn_hosts[(idx + offset) % cdn_hosts.len()].clone());
        }
        let fallback_cdn = "fastly.cdn.steampipe.steamcontent.com".to_string();
        if !try_hosts.contains(&fallback_cdn) {
            try_hosts.push(fallback_cdn);
        }
        let mut zipped_opt = None;
        let mut last_err = String::from("Nenhum CDN respondeu");
        for host in &try_hosts {
            let url = if spec.manifest_request_code > 0 {
                format!(
                    "https://{host}/depot/{}/manifest/{}/5/{}",
                    spec.depot_id, spec.manifest_id, spec.manifest_request_code
                )
            } else {
                format!(
                    "https://{host}/depot/{}/manifest/{}/5",
                    spec.depot_id, spec.manifest_id
                )
            };
            match http.get(&url).timeout(std::time::Duration::from_secs(15)).send().await {
                Ok(resp) => match resp.error_for_status() {
                    Ok(ok_resp) => {
                        let cancel_msg = if keep_staging_on_pause.load(Ordering::Relaxed) {
                            "Download pausado pelo usuário"
                        } else {
                            "Download cancelado pelo usuário"
                        };
                        match read_body_limited(
                            ok_resp,
                            MAX_HTTP_MANIFEST_BYTES,
                            &cancel,
                            &format!("manifest {}", spec.depot_id),
                            cancel_msg,
                        )
                        .await
                        {
                            Ok(b) if !b.is_empty() => {
                                zipped_opt = Some(b);
                                break;
                            }
                            Ok(_) => last_err = format!("CDN {host}: manifest vazio"),
                            Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
                            Err(e) => last_err = format!("CDN {host} body: {e}"),
                        }
                    }
                    Err(e) => last_err = format!("CDN {host} HTTP: {e}"),
                },
                Err(e) => last_err = format!("CDN {host}: {e}"),
            }
        }
        let zipped = zipped_opt.ok_or_else(|| format!("CDN manifest {}: {last_err}", spec.depot_id))?;
        let mut manifest = DepotManifest::from_cdn_zip(&zipped)?;
        manifest.decrypt_names(&spec.depot_key)?;
        validate_manifest_integrity(&manifest)?;
        total_bytes = total_bytes.saturating_add(manifest.original_size);
        parsed_manifests.push((manifest, spec.depot_key.clone()));
    }

    struct ChunkJob {
        depot_id: u32,
        key: Arc<Vec<u8>>,
        target_path: Arc<PathBuf>,
        file_label: Arc<str>,
        sha: Vec<u8>,
        offset: u64,
        seq: usize,
    }

    let mut jobs: Vec<ChunkJob> = Vec::new();
    let mut exec_files: Vec<PathBuf> = Vec::new();
    let mut skipped_bytes = 0u64;
    let mut seq_counter = 0usize;

    // Phase A: Prepare directories, symlinks, pre-sized files & SHA-1 resume check
    let mut phase_a_emit = Instant::now() - std::time::Duration::from_secs(1);
    for (manifest, key) in &parsed_manifests {
        let key_arc = Arc::new(key.clone());
        for entry in &manifest.files {
            if cancel.load(Ordering::Relaxed) {
                return Err(cancel_reason(&keep_staging_on_pause).to_string());
            }
            if resuming_existing && phase_a_emit.elapsed() >= std::time::Duration::from_millis(200) {
                phase_a_emit = Instant::now();
                progress_cb(DownloadProgress {
                    app_id,
                    game_name: game_name.to_string(),
                    depot_id: manifest.depot_id,
                    bytes_done: skipped_bytes,
                    bytes_total: total_bytes.max(skipped_bytes),
                    speed_bps: 0.0,
                    status: format!("Verificando staging via SHA-1: {}", entry.name),
                    finished: false,
                    error: None,
                });
            }
            if entry.directory {
                let _ = ensure_confined_staging_dir(&staging_canon, &entry.name, true)?;
                continue;
            }
            let target = ensure_confined_staging_dir(&staging_canon, &entry.name, false)?;
            if let Some(link) = &entry.symlink {
                validate_manifest_symlink(&staging_canon, &target, link)?;
                ensure_parent_confined(&staging_canon, &target)?;
                if let Ok(meta) = fs::symlink_metadata(&target) {
                    if meta.file_type().is_symlink() {
                        let _ = fs::remove_file(&target);
                    }
                }
                std::os::unix::fs::symlink(link, &target)
                    .map_err(|e| format!("symlink {}: {e}", target.display()))?;
                continue;
            }
            ensure_parent_confined(&staging_canon, &target)?;
            if entry.executable {
                exec_files.push(target.clone());
            }

            let existed_same_size = fs::symlink_metadata(&target)
                .map(|m| !m.file_type().is_symlink() && m.is_file() && m.len() == entry.size)
                .unwrap_or(false);
            let target_arc = Arc::new(target.clone());
            let label_arc: Arc<str> = Arc::from(entry.name.as_str());

            {
                let file = OpenOptions::new()
                    .create(true)
                    .read(true)
                    .write(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(&target)
                    .map_err(|e| format!("open {}: {e}", target.display()))?;
                if !existed_same_size {
                    let _ = file.set_len(entry.size);
                }
                for chunk in &entry.chunks {
                    // Fast SHA-1 resume: skip chunk if already intact on disk
                    if existed_same_size && chunk.size > 0 && chunk.size <= MAX_CHUNK_SIZE as u32 {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(cancel_reason(&keep_staging_on_pause).to_string());
                        }
                        let mut existing = vec![0u8; chunk.size as usize];
                        if file.read_exact_at(&mut existing, chunk.offset).is_ok()
                            && Sha1::digest(&existing).as_slice() == chunk.sha.as_slice()
                        {
                            skipped_bytes = skipped_bytes.saturating_add(chunk.size as u64);
                            if phase_a_emit.elapsed() >= std::time::Duration::from_millis(200) {
                                phase_a_emit = Instant::now();
                                progress_cb(DownloadProgress {
                                    app_id,
                                    game_name: game_name.to_string(),
                                    depot_id: manifest.depot_id,
                                    bytes_done: skipped_bytes,
                                    bytes_total: total_bytes.max(skipped_bytes),
                                    speed_bps: 0.0,
                                    status: format!("Verificando staging via SHA-1: {}", entry.name),
                                    finished: false,
                                    error: None,
                                });
                            }
                            continue;
                        }
                    }
                    jobs.push(ChunkJob {
                        depot_id: manifest.depot_id,
                        key: Arc::clone(&key_arc),
                        target_path: Arc::clone(&target_arc),
                        file_label: Arc::clone(&label_arc),
                        sha: chunk.sha.clone(),
                        offset: chunk.offset,
                        seq: seq_counter,
                    });
                    seq_counter = seq_counter.wrapping_add(1);
                }
                // `file` drops immediately here — at most 1 FD open during Phase A (zero EMFILE!)
            }
        }
    }

    // Phase B: 16-worker concurrent async download + parallel CPU decode + pwrite64
    let started = Instant::now();
    let done_bytes = Arc::new(AtomicU64::new(skipped_bytes));
    let downloaded_bytes = Arc::new(AtomicU64::new(0));
    let last_emit = Arc::new(Mutex::new(Instant::now() - std::time::Duration::from_secs(1)));
    let mut all_hosts = cdn_hosts.to_vec();
    let fallback_cdn = "fastly.cdn.steampipe.steamcontent.com".to_string();
    if !all_hosts.contains(&fallback_cdn) {
        all_hosts.push(fallback_cdn);
    }
    let hosts_arc = Arc::new(all_hosts);
    let fd_pool: Arc<Mutex<std::collections::HashMap<PathBuf, Arc<File>>>> =
        Arc::new(Mutex::new(std::collections::HashMap::with_capacity(32)));
    let sem = Arc::new(Semaphore::new(CDN_PARALLEL_WORKERS));
    let game_name_arc: Arc<str> = Arc::from(game_name);

    progress_cb(DownloadProgress {
        app_id,
        game_name: game_name.to_string(),
        depot_id: specs.first().map(|s| s.depot_id).unwrap_or(0),
        bytes_done: skipped_bytes,
        bytes_total: total_bytes.max(skipped_bytes),
        speed_bps: 0.0,
        status: format!(
            "Baixando {} chunks em paralelo ({} workers CDN)...",
            jobs.len(),
            CDN_PARALLEL_WORKERS
        ),
        finished: false,
        error: None,
    });

    let mut join_set: JoinSet<Result<(), String>> = JoinSet::new();
    let mut first_err: Option<String> = None;

    for job in jobs {
        if cancel.load(Ordering::Relaxed) {
            first_err = Some(cancel_reason(&keep_staging_on_pause).to_string());
            break;
        }
        // Drain any completed tasks while acquiring worker slot to surface errors early
        let permit = loop {
            tokio::select! {
                p = Arc::clone(&sem).acquire_owned() => {
                    break p.map_err(|_| "Semáforo CDN fechado".to_string())?;
                }
                Some(res) = join_set.join_next(), if !join_set.is_empty() => {
                    match res {
                        Ok(Ok(())) => {}
                        Ok(Err(e)) => {
                            cancel.store(true, Ordering::Relaxed);
                            first_err = Some(e);
                            break Arc::clone(&sem).acquire_owned().await.map_err(|_| "Semáforo CDN fechado".to_string())?;
                        }
                        Err(e) => {
                            cancel.store(true, Ordering::Relaxed);
                            first_err = Some(format!("Worker CDN falhou: {e}"));
                            break Arc::clone(&sem).acquire_owned().await.map_err(|_| "Semáforo CDN fechado".to_string())?;
                        }
                    }
                }
            }
        };
        if first_err.is_some() {
            drop(permit);
            break;
        }

        let http_c = http.clone();
        let hosts_c = Arc::clone(&hosts_arc);
        let fd_pool_c = Arc::clone(&fd_pool);
        let cancel_c = Arc::clone(&cancel);
        let pause_c = Arc::clone(&keep_staging_on_pause);
        let done_c = Arc::clone(&done_bytes);
        let dl_c = Arc::clone(&downloaded_bytes);
        let emit_c = Arc::clone(&last_emit);
        let cb_c = Arc::clone(&progress_cb);
        let gname_c = Arc::clone(&game_name_arc);

        join_set.spawn(async move {
            let _permit = permit;
            if cancel_c.load(Ordering::Relaxed) {
                return Err(cancel_reason(&pause_c).to_string());
            }
            let sha_hex = hex_encode(&job.sha);
            let mut last_err = String::new();
            let mut plain_opt = None;

            for attempt in 0..4 {
                if cancel_c.load(Ordering::Relaxed) {
                    return Err(cancel_reason(&pause_c).to_string());
                }
                let host = &hosts_c[(job.seq + attempt) % hosts_c.len()];
                let url = format!("https://{host}/depot/{}/chunk/{sha_hex}", job.depot_id);
                match http_c
                    .get(&url)
                    .timeout(std::time::Duration::from_secs(20))
                    .send()
                    .await
                {
                    Ok(resp) if resp.status().is_success() => {
                        match read_body_limited(
                            resp,
                            MAX_HTTP_CHUNK_BYTES,
                            &cancel_c,
                            &format!("chunk {sha_hex}"),
                            cancel_reason(&pause_c),
                        )
                        .await
                        {
                            Ok(raw) => {
                                let key_b = Arc::clone(&job.key);
                                let sha_b = job.sha.clone();
                                let dec_res = tokio::task::spawn_blocking(move || {
                                    decode_and_verify_chunk(&raw, &key_b, &sha_b)
                                })
                                .await
                                .map_err(|e| format!("join decode: {e}"))?;
                                match dec_res {
                                    Ok(plain) => {
                                        plain_opt = Some(plain);
                                        break;
                                    }
                                    Err(e) => last_err = e,
                                }
                            }
                            Err(e) if cancel_c.load(Ordering::Relaxed) => return Err(e),
                            Err(e) => last_err = e,
                        }
                    }
                    Ok(resp) => last_err = format!("HTTP {}", resp.status()),
                    Err(e) => last_err = e.to_string(),
                }
            }

            let plain = plain_opt.ok_or_else(|| {
                format!(
                    "Falha baixando chunk {sha_hex} ({}): {last_err}",
                    job.file_label
                )
            })?;
            let plain_len = plain.len() as u64;
            let path_w = Arc::clone(&job.target_path);
            let pool_w = Arc::clone(&fd_pool_c);
            let cancel_w = Arc::clone(&cancel_c);
            let pause_w = Arc::clone(&pause_c);
            let off = job.offset;
            tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                if cancel_w.load(Ordering::Relaxed) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        cancel_reason(&pause_w),
                    ));
                }
                let file_arc = {
                    let mut guard = pool_w.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(existing) = guard.get(path_w.as_ref()) {
                        Arc::clone(existing)
                    } else {
                        if guard.len() >= 32 {
                            guard.clear();
                        }
                        let opened = Arc::new(
                            OpenOptions::new()
                                .write(true)
                                .custom_flags(libc::O_NOFOLLOW)
                                .open(path_w.as_ref())?,
                        );
                        guard.insert((*path_w).clone(), Arc::clone(&opened));
                        opened
                    }
                };
                if cancel_w.load(Ordering::Relaxed) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        cancel_reason(&pause_w),
                    ));
                }
                file_arc.write_all_at(&plain, off)
            })
            .await
            .map_err(|e| format!("join pwrite: {e}"))?
            .map_err(|e| format!("pwrite {}: {e}", job.file_label))?;

            let total_done = done_c.fetch_add(plain_len, Ordering::Relaxed) + plain_len;
            let net_done = dl_c.fetch_add(plain_len, Ordering::Relaxed) + plain_len;
            let should_emit = {
                if let Ok(mut guard) = emit_c.try_lock() {
                    if guard.elapsed() >= std::time::Duration::from_millis(120) {
                        *guard = Instant::now();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if should_emit {
                let secs = started.elapsed().as_secs_f64().max(0.05);
                cb_c(DownloadProgress {
                    app_id,
                    game_name: gname_c.to_string(),
                    depot_id: job.depot_id,
                    bytes_done: total_done,
                    bytes_total: total_bytes.max(total_done),
                    speed_bps: net_done as f64 / secs,
                    status: format!(
                        "{} workers CDN · Gravando {}",
                        CDN_PARALLEL_WORKERS, job.file_label
                    ),
                    finished: false,
                    error: None,
                });
            }
            Ok(())
        });
    }

    // Drain remaining in-flight workers
    while let Some(res) = join_set.join_next().await {
        if first_err.is_none() {
            match res {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    cancel.store(true, Ordering::Relaxed);
                    first_err = Some(e);
                }
                Err(e) => {
                    cancel.store(true, Ordering::Relaxed);
                    first_err = Some(format!("Worker CDN falhou: {e}"));
                }
            }
        }
    }
    // Release all pooled file descriptors BEFORE returning on pause/cancel/error or verifying
    if let Ok(mut guard) = fd_pool.lock() {
        guard.clear();
    }
    drop(fd_pool);

    if let Some(err) = first_err {
        if keep_staging_on_pause.load(Ordering::Relaxed) {
            return Err("Download pausado pelo usuário".to_string());
        }
        return Err(err);
    }

    for exe in exec_files {
        let _ = fs::set_permissions(&exe, fs::Permissions::from_mode(0o755));
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(cancel_reason(&keep_staging_on_pause).to_string());
    }

    // Verify staged files (size + full-file SHA-1) BEFORE publishing to steamapps/common
    progress_cb(DownloadProgress {
        app_id,
        game_name: game_name.to_string(),
        depot_id: 0,
        bytes_done: total_bytes,
        bytes_total: total_bytes,
        speed_bps: 0.0,
        status: "Verificando integridade SHA-1 no staging...".to_string(),
        finished: false,
        error: None,
    });
    let verify_root = install_root.clone();
    let verify_manifests: Vec<(DepotManifest, Vec<u8>)> = parsed_manifests
        .iter()
        .map(|(m, _)| {
            (
                DepotManifest {
                    depot_id: m.depot_id,
                    gid: m.gid,
                    encrypted_names: m.encrypted_names,
                    files: m.files.clone(),
                    original_size: m.original_size,
                    compressed_size: m.compressed_size,
                },
                Vec::new(),
            )
        })
        .collect();
    tokio::task::spawn_blocking(move || verify_staged_manifests(&verify_root, &verify_manifests))
        .await
        .map_err(|e| format!("Falha na tarefa de verificação: {e}"))??;

    if cancel.load(Ordering::Relaxed) {
        return Err(cancel_reason(&keep_staging_on_pause).to_string());
    }

    // Atomically publish staged directory to steamapps/common/<safe_dir_name>
    let backup_root = common_dir.join(format!(".soberano-backup-{app_id}-{}", std::process::id()));
    let had_backup = publish_staged_install(&install_root, &final_install_root, &backup_root)?;
    staging_guard.disarm();

    // Persist decrypted manifests to depotcache so verify + official Steam recognize them
    let dc_dir = library_root.join("depotcache");
    let _ = fs::create_dir_all(&dc_dir);
    for (manifest, _) in &parsed_manifests {
        let dc_file = dc_dir.join(format!("{}_{}.manifest", manifest.depot_id, manifest.gid));
        let _ = fs::write(&dc_file, manifest.to_depotcache_bytes());
    }

    // Write valid official Steam appmanifest_<appid>.acf atomically; rollback publish on failure
    let mut app_state = VdfObj::default();
    app_state.set_str("appid", app_id.to_string());
    app_state.set_str("Universe", "1");
    app_state.set_str("name", game_name);
    app_state.set_str("StateFlags", "4");
    app_state.set_str("installdir", &safe_dir_name);
    app_state.set_str("LastUpdated", now_unix_u32().to_string());
    app_state.set_str("LastPlayed", "0");
    app_state.set_str("SizeOnDisk", total_bytes.to_string());
    app_state.set_str("StagingSize", "0");
    app_state.set_str("buildid", build_id.to_string());
    app_state.set_str("LastOwner", owner_steam_id.to_string());
    app_state.set_str("UpdateResult", "0");
    app_state.set_str("BytesToDownload", total_bytes.to_string());
    app_state.set_str("BytesDownloaded", total_bytes.to_string());
    let mut depots_obj = VdfObj::default();
    for (m, _) in &parsed_manifests {
        let mut d = VdfObj::default();
        d.set_str("manifest", m.gid.to_string());
        d.set_str("size", m.original_size.to_string());
        depots_obj.set_obj(m.depot_id.to_string(), d);
    }
    app_state.set_obj("InstalledDepots", depots_obj);
    let mut root_vdf = VdfObj::default();
    root_vdf.set_obj("AppState", app_state);
    let acf_path = library_root
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    if let Err(e) = vdf::write_atomic(&acf_path, &root_vdf) {
        let _ = fs::remove_dir_all(&final_install_root);
        if had_backup {
            let _ = fs::rename(&backup_root, &final_install_root);
        }
        return Err(format!("Falha ao gravar appmanifest após publicação: {e}"));
    }
    if had_backup {
        let _ = fs::remove_dir_all(&backup_root);
    }

    progress_cb(DownloadProgress {
        app_id,
        game_name: game_name.to_string(),
        depot_id: 0,
        bytes_done: total_bytes,
        bytes_total: total_bytes,
        speed_bps: 0.0,
        status: "Instalação concluída (SHA-1 verificado)".to_string(),
        finished: true,
        error: None,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockEncryptMut;
    use std::io::Write;

    fn encrypt_test(plain: &[u8], key: &[u8], iv: [u8; 16]) -> Vec<u8> {
        type CbcEnc = cbc::Encryptor<Aes256>;
        type EcbEnc = ecb::Encryptor<Aes256>;
        let mut enc_iv = GenericArray::clone_from_slice(&iv);
        EcbEnc::new_from_slice(key)
            .unwrap()
            .encrypt_block_mut(&mut enc_iv);
        let mut buf = vec![0u8; plain.len() + 16];
        buf[..plain.len()].copy_from_slice(plain);
        let body = CbcEnc::new_from_slices(key, &iv)
            .unwrap()
            .encrypt_padded_mut::<Pkcs7>(&mut buf, plain.len())
            .unwrap()
            .to_vec();
        let mut out = enc_iv.to_vec();
        out.extend(body);
        out
    }

    #[test]
    fn crypto_chunk_zip_and_manifest_roundtrip() {
        let key = [0x42u8; 32];
        let mut zbuf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut zbuf);
            zw.start_file(
                "chunk",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            zw.write_all(b"soberano-steam-depot-payload").unwrap();
            zw.finish().unwrap();
        }
        let enc = encrypt_test(zbuf.get_ref(), &key, [0x11u8; 16]);
        let sha = Sha1::digest(b"soberano-steam-depot-payload");
        let dec = decode_and_verify_chunk(&enc, &key, sha.as_slice()).expect("decode chunk");
        assert_eq!(dec, b"soberano-steam-depot-payload");
        assert!(decode_and_verify_chunk(&enc, &key, &[0u8; 20]).is_err());

        let m = DepotManifest {
            depot_id: 431961,
            gid: 1252967860308314978,
            encrypted_names: false,
            files: vec![DepotFileEntry {
                name: "bin/game.x86_64".to_string(),
                size: 28,
                sha: sha.to_vec(),
                chunks: vec![DepotChunk {
                    sha: sha.to_vec(),
                    offset: 0,
                    size: 28,
                    compressed: 32,
                }],
                directory: false,
                executable: true,
                symlink: None,
            }],
            original_size: 28,
            compressed_size: 32,
        };
        let encoded = m.to_depotcache_bytes();
        let reparsed = DepotManifest::parse(&encoded).expect("reparse manifest");
        assert_eq!(reparsed.depot_id, 431961);
        assert_eq!(reparsed.files.len(), 1);
        assert_eq!(reparsed.files[0].name, "bin/game.x86_64");
        assert!(reparsed.files[0].executable);
    }

    #[test]
    fn safe_join_blocks_traversal() {
        let root = Path::new("/tmp/game");
        assert!(safe_join(root, "../../etc/passwd").is_err());
        assert_eq!(
            safe_join(root, "bin\\game.exe").unwrap(),
            PathBuf::from("/tmp/game/bin/game.exe")
        );
    }

    #[test]
    fn install_dir_name_and_symlink_validators_block_escapes() {
        assert_eq!(
            validate_install_dir_name("Space Marine 2").unwrap(),
            "Space Marine 2"
        );
        assert!(validate_install_dir_name("").is_err());
        assert!(validate_install_dir_name(".").is_err());
        assert!(validate_install_dir_name("..").is_err());
        assert!(validate_install_dir_name("../escape").is_err());
        assert!(validate_install_dir_name("sub/dir").is_err());
        assert!(validate_install_dir_name("sub\\dir").is_err());
        assert!(validate_install_dir_name(".hidden").is_err());

        let root = Path::new("/tmp/stage_game");
        assert!(validate_manifest_symlink(root, &root.join("bin/lib.so"), "../lib/lib.so.1").is_ok());
        assert!(validate_manifest_symlink(root, &root.join("bin/lib.so"), "../../etc/passwd").is_err());
        assert!(validate_manifest_symlink(root, &root.join("bin/lib.so"), "/etc/passwd").is_err());
        assert!(validate_manifest_symlink(root, &root.join("a"), "..").is_err());
        assert!(validate_manifest_symlink(root, &root.join("a"), "").is_err());
    }

    #[test]
    fn staging_verify_publish_and_guard_cleanup_work() {
        let base = std::env::temp_dir().join(format!(
            "soberano_steam_stage_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let common = base.join("steamapps/common");
        let downloading = base.join("steamapps/downloading");
        let stage_ok = downloading.join(".soberano-stage-100");
        let stage_bad = downloading.join(".soberano-stage-101");
        fs::create_dir_all(stage_ok.join("bin")).unwrap();
        fs::create_dir_all(stage_bad.join("bin")).unwrap();
        fs::create_dir_all(&common).unwrap();

        let payload = b"verified-game-binary";
        let sha = Sha1::digest(payload).to_vec();
        fs::write(stage_ok.join("bin/app"), payload).unwrap();
        fs::write(stage_bad.join("bin/app"), b"corrupted-game-bin!!").unwrap();

        let manifest = DepotManifest {
            depot_id: 1,
            gid: 2,
            encrypted_names: false,
            files: vec![DepotFileEntry {
                name: "bin/app".to_string(),
                size: payload.len() as u64,
                sha,
                chunks: vec![],
                directory: false,
                executable: true,
                symlink: None,
            }],
            original_size: payload.len() as u64,
            compressed_size: 0,
        };

        // Bad staging fails verification and RAII guard deletes partial content
        {
            let _guard = StagingDirGuard::new(stage_bad.clone(), Arc::new(AtomicBool::new(false)));
            assert!(verify_staged_manifests(&stage_bad, &[(manifest.clone(), vec![])]).is_err());
        }
        assert!(!stage_bad.exists());

        // Paused staging preserves staged files for SHA-1 resume
        let stage_paused = downloading.join("102");
        fs::create_dir_all(&stage_paused).unwrap();
        fs::write(stage_paused.join("chunk.bin"), b"keep-for-resume").unwrap();
        {
            let _guard = StagingDirGuard::new(stage_paused.clone(), Arc::new(AtomicBool::new(true)));
        }
        assert!(stage_paused.join("chunk.bin").is_file());

        // Good staging verifies and publishes atomically, replacing existing dir safely
        assert!(verify_staged_manifests(&stage_ok, &[(manifest, vec![])]).is_ok());
        let final_dir = common.join("GameA");
        let backup_dir = common.join(".soberano-backup-100");
        fs::create_dir_all(&final_dir).unwrap();
        fs::write(final_dir.join("old.txt"), b"old").unwrap();

        let mut guard = StagingDirGuard::new(stage_ok.clone(), Arc::new(AtomicBool::new(false)));
        let had_backup = publish_staged_install(&stage_ok, &final_dir, &backup_dir).unwrap();
        guard.disarm();
        assert!(had_backup);
        assert!(final_dir.join("bin/app").is_file());
        assert!(backup_dir.join("old.txt").is_file());
        assert!(!stage_ok.exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn cancel_reason_and_discard_paused_staging_behave_safely() {
        assert_eq!(
            cancel_reason(&AtomicBool::new(false)),
            "Download cancelado pelo usuário"
        );
        assert_eq!(
            cancel_reason(&AtomicBool::new(true)),
            "Download pausado pelo usuário"
        );

        let base = std::env::temp_dir().join(format!(
            "soberano_steam_discard_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let dl = base.join("steamapps/downloading");
        let st = dl.join("555");
        fs::create_dir_all(st.join("sub")).unwrap();
        fs::write(st.join("sub/data.bin"), vec![1u8; 4096]).unwrap();

        assert_eq!(discard_paused_staging(&base, 999).unwrap(), 0);
        assert_eq!(discard_paused_staging(&base, 555).unwrap(), 4096);
        assert!(!st.exists());

        // Symlink inside downloading/<appid> MUST be refused
        let outside = base.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), b"important").unwrap();
        std::os::unix::fs::symlink(&outside, dl.join("777")).unwrap();
        assert!(discard_paused_staging(&base, 777).is_err());
        assert!(outside.join("keep.txt").is_file());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn staging_blocks_preexisting_dir_symlink_and_missing_sha1_and_http_budget() {
        // 1) Pre-existing symlink directory inside paused staging MUST be rejected before mkdir/write
        let base = std::env::temp_dir().join(format!(
            "soberano_steam_sym_stage_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let stage = base.join("stage");
        let outside = base.join("outside");
        fs::create_dir_all(&stage).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let stage_canon = fs::canonicalize(&stage).unwrap();
        std::os::unix::fs::symlink(&outside, stage_canon.join("bin")).unwrap();

        assert!(ensure_confined_staging_dir(&stage_canon, "bin/evil_dir", true).is_err());
        assert!(ensure_confined_staging_dir(&stage_canon, "bin/evil.bin", false).is_err());
        assert!(!outside.join("evil_dir").exists());
        assert!(!outside.join("evil.bin").exists());

        // Safe non-symlink nested directory creation works
        let ok_file = ensure_confined_staging_dir(&stage_canon, "data/sub/file.pak", false).unwrap();
        assert!(ok_file.starts_with(&stage_canon));
        assert!(stage_canon.join("data/sub").is_dir());

        // 2) Manifest without valid SHA-1 for non-empty file MUST fail integrity validation & staging verify
        let bad_manifest = DepotManifest {
            depot_id: 99,
            gid: 1,
            encrypted_names: false,
            files: vec![DepotFileEntry {
                name: "data/sub/file.pak".to_string(),
                size: 10,
                sha: vec![], // missing SHA-1!
                chunks: vec![],
                directory: false,
                executable: false,
                symlink: None,
            }],
            original_size: 10,
            compressed_size: 10,
        };
        assert!(validate_manifest_integrity(&bad_manifest).is_err());
        fs::write(&ok_file, b"0123456789").unwrap();
        assert!(verify_staged_manifests(&stage_canon, &[(bad_manifest, vec![])]).is_err());

        // 3) ByteBudget enforces Content-Length AND streaming byte count when header is absent/spoofed
        assert!(ByteBudget::new(1024, Some(2048), "chunk").is_err());
        let mut b = ByteBudget::new(100, None, "chunk").unwrap();
        assert!(b.record(60, "chunk").is_ok());
        assert!(b.record(40, "chunk").is_ok());
        assert!(b.record(1, "chunk").is_err());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn parallel_pwrite_multi_chunk_reassembly() {
        let tmp_path = std::env::temp_dir().join(format!(
            "soberano_steam_pwrite_test_{}.bin",
            std::process::id()
        ));
        let file = Arc::new(
            OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(&tmp_path)
                .unwrap(),
        );
        file.set_len(64).unwrap();
        let handles: Vec<_> = [
            (48u64, b"CHUNK_03_ABCDEFG"),
            (0u64, b"CHUNK_00_0123456"),
            (32u64, b"CHUNK_02_WXYZ987"),
            (16u64, b"CHUNK_01_7890123"),
        ]
        .into_iter()
        .map(|(off, data)| {
            let f = Arc::clone(&file);
            std::thread::spawn(move || f.write_all_at(data, off).unwrap())
        })
        .collect();
        for h in handles {
            h.join().unwrap();
        }
        let got = fs::read(&tmp_path).unwrap();
        let _ = fs::remove_file(&tmp_path);
        assert_eq!(
            got.as_slice(),
            b"CHUNK_00_0123456CHUNK_01_7890123CHUNK_02_WXYZ987CHUNK_03_ABCDEFG"
        );
    }
}
