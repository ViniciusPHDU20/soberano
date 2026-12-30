#![allow(dead_code)]
//! Motor puro do Soberano Vault (.svault).
//!
//! Formato do arquivo:
//!   [0..4]   magic = b"SVLT"
//!   [4]      version = 1
//!   [5..9]   m_kib  (u32 LE)
//!   [9..13]  t_cost (u32 LE)
//!   [13..17] p_cost (u32 LE)
//!   [17..49] salt   ([u8; 32], CSPRNG)
//!   [49..73] nonce  ([u8; 24], CSPRNG)
//!   [73..81] ct_len (u64 LE)
//!   [81..]   ciphertext XChaCha20-Poly1305 com AAD = header[0..81]
//!
//! O payload descriptografado usa um arquivo interno determinístico:
//!   magic b"SVAR0001"
//!   entradas sequenciais: kind(u8), path_len(u32), path, mode(u32),
//!   e para arquivo regular size(u64)+dados; para symlink target_len(u32)+alvo.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

pub const VAULT_EXT: &str = "svault";
pub const DEFAULT_MEM_KIB: u32 = 65536;
pub const DEFAULT_T_COST: u32 = 3;
pub const DEFAULT_P_COST: u32 = 1;

const MAGIC: &[u8; 4] = b"SVLT";
const VERSION: u8 = 1;
const HEADER_LEN: usize = 81;
const SALT_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;

const ARCHIVE_MAGIC: &[u8; 8] = b"SVAR0001";
const KIND_DIR: u8 = 1;
const KIND_FILE: u8 = 2;
const KIND_SYMLINK: u8 = 3;

const MAX_MEM_KIB: u32 = 1024 * 1024;
const MAX_T_COST: u32 = 64;
const MAX_P_COST: u32 = 16;

const AUTH_ERROR: &str = "Senha incorreta ou cofre corrompido/adulterado.";

#[derive(Clone, Debug)]
pub struct VaultHeaderInfo {
    pub version: u8,
    pub mem_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub file_size: u64,
    pub payload_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct VaultStats {
    pub files: usize,
    pub dirs: usize,
    pub encrypted_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct VaultSession {
    pub vault_path: PathBuf,
    pub work_dir: PathBuf,
    pub name: String,
    pub mem_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

#[derive(Clone, Debug)]
struct ParsedHeader {
    version: u8,
    mem_kib: u32,
    t_cost: u32,
    p_cost: u32,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
    ct_len: u64,
}

pub fn is_vault_file(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if ext.eq_ignore_ascii_case(VAULT_EXT) {
            return true;
        }
    }
    match File::open(path) {
        Ok(mut f) => {
            let mut magic = [0u8; 5];
            f.read_exact(&mut magic).is_ok() && &magic == b"SVLT\x01"
        }
        Err(_) => false,
    }
}

pub fn inspect_vault_header(vault_path: &Path) -> Result<VaultHeaderInfo, String> {
    let mut file = File::open(vault_path)
        .map_err(|e| format!("Não foi possível abrir o cofre '{}': {e}", vault_path.display()))?;
    let file_size = file
        .metadata()
        .map_err(|e| format!("Não foi possível ler os metadados do cofre: {e}"))?
        .len();
    if file_size < HEADER_LEN as u64 {
        return Err("Cabeçalho do cofre inválido ou truncado.".to_string());
    }
    let mut header = [0u8; HEADER_LEN];
    file.read_exact(&mut header)
        .map_err(|e| format!("Não foi possível ler o cabeçalho do cofre: {e}"))?;
    let parsed = parse_header(&header)?;
    let expected = (HEADER_LEN as u64)
        .checked_add(parsed.ct_len)
        .ok_or_else(|| "Tamanho de payload inválido no cabeçalho.".to_string())?;
    if expected != file_size {
        return Err("Cabeçalho do cofre inconsistente com o tamanho do arquivo.".to_string());
    }
    Ok(VaultHeaderInfo {
        version: parsed.version,
        mem_kib: parsed.mem_kib,
        t_cost: parsed.t_cost,
        p_cost: parsed.p_cost,
        file_size,
        payload_bytes: parsed.ct_len,
    })
}

pub fn create_vault(
    vault_path: &Path,
    initial_sources: &[PathBuf],
    password: &str,
    mem_kib: u32,
) -> Result<VaultStats, String> {
    validate_password(password)?;
    validate_kdf_params(mem_kib, DEFAULT_T_COST, DEFAULT_P_COST)?;
    if fs::symlink_metadata(vault_path).is_ok() {
        return Err(format!(
            "Já existe um cofre ou arquivo em '{}'. Escolha outro nome para evitar sobrescrita.",
            vault_path.display()
        ));
    }
    let (archive, mut stats) = pack_sources(initial_sources)?;
    let encrypted = encrypt_payload(
        &archive,
        password,
        mem_kib,
        DEFAULT_T_COST,
        DEFAULT_P_COST,
    )?;
    write_atomic_exclusive(vault_path, &encrypted)?;
    stats.encrypted_bytes = encrypted.len() as u64;
    Ok(stats)
}

/// Independently re-reads the on-disk `.svault` file, validates header + length,
/// authenticates XChaCha20-Poly1305 AEAD over ciphertext + AAD header, and verifies
/// the internal `SVAR0001` archive header before callers may destroy originals.
pub fn verify_vault_integrity(vault_path: &Path, password: &str) -> Result<VaultHeaderInfo, String> {
    let info = inspect_vault_header(vault_path)?;
    let bytes = fs::read(vault_path)
        .map_err(|e| format!("Falha ao reler cofre gravado '{}': {e}", vault_path.display()))?;
    let (payload, _header) = decrypt_vault_bytes(&bytes, password)
        .map_err(|e| format!("Verificação pós-gravação do cofre falhou: {e}"))?;
    if payload.len() < ARCHIVE_MAGIC.len() || &payload[..ARCHIVE_MAGIC.len()] != ARCHIVE_MAGIC {
        return Err("Verificação pós-gravação falhou: cabeçalho interno SVAR0001 ausente.".to_string());
    }
    Ok(info)
}

pub fn unlock_vault(vault_path: &Path, password: &str) -> Result<VaultSession, String> {
    let bytes = fs::read(vault_path)
        .map_err(|_| AUTH_ERROR.to_string())?;
    let (payload, header) =
        decrypt_vault_bytes(&bytes, password).map_err(|_| AUTH_ERROR.to_string())?;

    let work_dir = create_session_dir()?;
    if let Err(err) = unpack_archive(&payload, &work_dir) {
        let _ = wipe_directory(&work_dir);
        return Err(format!("Falha ao extrair o conteúdo do cofre: {err}"));
    }

    let name = vault_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("cofre")
        .to_string();

    Ok(VaultSession {
        vault_path: vault_path.to_path_buf(),
        work_dir,
        name,
        mem_kib: header.mem_kib,
        t_cost: header.t_cost,
        p_cost: header.p_cost,
    })
}

pub fn lock_and_save_vault(session: &VaultSession, password: &str) -> Result<VaultStats, String> {
    validate_password(password)?;
    let (archive, mut stats) = pack_work_dir(&session.work_dir)?;
    let encrypted = encrypt_payload(
        &archive,
        password,
        session.mem_kib,
        session.t_cost,
        session.p_cost,
    )?;
    write_atomic(&session.vault_path, &encrypted)?;
    stats.encrypted_bytes = encrypted.len() as u64;
    wipe_directory(&session.work_dir).map_err(|e| {
        format!("Cofre salvo, mas falhou a limpeza segura da sessão: {e}")
    })?;
    Ok(stats)
}

pub fn discard_vault_session(session: &VaultSession) -> Result<(), String> {
    wipe_directory(&session.work_dir)
}

pub fn change_vault_password(
    vault_path: &Path,
    old_password: &str,
    new_password: &str,
) -> Result<(), String> {
    validate_password(new_password)?;
    let bytes = fs::read(vault_path)
        .map_err(|_| AUTH_ERROR.to_string())?;
    let (payload, header) =
        decrypt_vault_bytes(&bytes, old_password).map_err(|_| AUTH_ERROR.to_string())?;
    let encrypted = encrypt_payload(
        payload.as_slice(),
        new_password,
        header.mem_kib,
        header.t_cost,
        header.p_cost,
    )?;
    write_atomic(vault_path, &encrypted)
}

pub fn password_strength_score(pass: &str) -> (u8, &'static str) {
    let len = pass.chars().count();
    if len < 4 {
        return (0, "Muito fraca");
    }
    let mut lower = false;
    let mut upper = false;
    let mut digit = false;
    let mut symbol = false;
    for c in pass.chars() {
        if c.is_lowercase() {
            lower = true;
        } else if c.is_uppercase() {
            upper = true;
        } else if c.is_numeric() {
            digit = true;
        } else {
            symbol = true;
        }
    }
    let classes = lower as u8 + upper as u8 + digit as u8 + symbol as u8;
    if (len >= 16 && classes >= 4) || (len >= 20 && classes >= 3) {
        (4, "Soberana")
    } else if len >= 12 && classes >= 3 {
        (3, "Forte")
    } else if len >= 8 && classes >= 2 {
        (2, "Boa")
    } else {
        (1, "Fraca")
    }
}

fn validate_password(password: &str) -> Result<(), String> {
    if password.chars().count() < 4 {
        return Err("A senha deve ter pelo menos 4 caracteres.".to_string());
    }
    Ok(())
}

fn validate_kdf_params(mem_kib: u32, t_cost: u32, p_cost: u32) -> Result<(), String> {
    if !(8..=MAX_MEM_KIB).contains(&mem_kib) {
        return Err(format!("mem_kib inválido: use um valor entre 8 e {MAX_MEM_KIB}."));
    }
    if t_cost == 0 || t_cost > MAX_T_COST {
        return Err(format!("t_cost inválido: use um valor entre 1 e {MAX_T_COST}."));
    }
    if p_cost == 0 || p_cost > MAX_P_COST {
        return Err(format!("p_cost inválido: use um valor entre 1 e {MAX_P_COST}."));
    }
    if mem_kib < 8u32.saturating_mul(p_cost) {
        return Err("mem_kib insuficiente para o p_cost informado.".to_string());
    }
    Ok(())
}

fn derive_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    mem_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let params = Params::new(mem_kib, t_cost, p_cost, Some(32))
        .map_err(|e| format!("Parâmetros Argon2id inválidos: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| format!("Falha ao derivar chave Argon2id: {e}"))?;
    Ok(key)
}

fn build_header(
    mem_kib: u32,
    t_cost: u32,
    p_cost: u32,
    salt: &[u8; SALT_LEN],
    nonce: &[u8; NONCE_LEN],
    payload_len: u64,
) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    header[0..4].copy_from_slice(MAGIC);
    header[4] = VERSION;
    header[5..9].copy_from_slice(&mem_kib.to_le_bytes());
    header[9..13].copy_from_slice(&t_cost.to_le_bytes());
    header[13..17].copy_from_slice(&p_cost.to_le_bytes());
    header[17..49].copy_from_slice(salt);
    header[49..73].copy_from_slice(nonce);
    header[73..81].copy_from_slice(&payload_len.to_le_bytes());
    header
}

fn parse_header(header: &[u8]) -> Result<ParsedHeader, String> {
    if header.len() < HEADER_LEN {
        return Err("Cabeçalho do cofre truncado.".to_string());
    }
    if &header[0..4] != MAGIC {
        return Err("Cabeçalho inválido: magic SVLT ausente.".to_string());
    }
    let version = header[4];
    if version != VERSION {
        return Err(format!("Versão de cofre não suportada: {version}."));
    }
    let mem_kib = u32::from_le_bytes([header[5], header[6], header[7], header[8]]);
    let t_cost = u32::from_le_bytes([header[9], header[10], header[11], header[12]]);
    let p_cost = u32::from_le_bytes([header[13], header[14], header[15], header[16]]);
    validate_kdf_params(mem_kib, t_cost, p_cost)?;
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&header[17..49]);
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&header[49..73]);
    let mut ct_len_bytes = [0u8; 8];
    ct_len_bytes.copy_from_slice(&header[73..81]);
    let ct_len = u64::from_le_bytes(ct_len_bytes);
    Ok(ParsedHeader {
        version,
        mem_kib,
        t_cost,
        p_cost,
        salt,
        nonce,
        ct_len,
    })
}

fn encrypt_payload(
    payload: &[u8],
    password: &str,
    mem_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<Vec<u8>, String> {
    validate_kdf_params(mem_kib, t_cost, p_cost)?;
    let mut salt = [0u8; SALT_LEN];
    random_bytes(&mut salt)?;
    let mut nonce = [0u8; NONCE_LEN];
    random_bytes(&mut nonce)?;
    let ct_len = (payload.len() as u64)
        .checked_add(TAG_LEN as u64)
        .ok_or_else(|| "Payload grande demais para criptografar.".to_string())?;
    let header = build_header(mem_kib, t_cost, p_cost, &salt, &nonce, ct_len);
    let key = derive_key(password, &salt, mem_kib, t_cost, p_cost)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&*key)
        .map_err(|_| "Falha ao inicializar XChaCha20-Poly1305.".to_string())?;
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: payload,
                aad: &header[..],
            },
        )
        .map_err(|_| "Falha ao criptografar o cofre.".to_string())?;
    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt_vault_bytes(
    bytes: &[u8],
    password: &str,
) -> Result<(Zeroizing<Vec<u8>>, ParsedHeader), String> {
    if bytes.len() < HEADER_LEN {
        return Err("Cofre truncado.".to_string());
    }
    let header_bytes = &bytes[..HEADER_LEN];
    let header = parse_header(header_bytes)?;
    let expected = (HEADER_LEN as u64)
        .checked_add(header.ct_len)
        .ok_or_else(|| "Tamanho de payload inválido.".to_string())?;
    if expected != bytes.len() as u64 {
        return Err("Tamanho do cofre inconsistente com o cabeçalho.".to_string());
    }
    let key = derive_key(
        password,
        &header.salt,
        header.mem_kib,
        header.t_cost,
        header.p_cost,
    )?;
    let cipher = XChaCha20Poly1305::new_from_slice(&*key)
        .map_err(|_| "Falha ao inicializar XChaCha20-Poly1305.".to_string())?;
    let plaintext = cipher
        .decrypt(
            XNonce::from_slice(&header.nonce),
            Payload {
                msg: &bytes[HEADER_LEN..],
                aad: header_bytes,
            },
        )
        .map_err(|_| "Falha de autenticação do cofre.".to_string())?;
    Ok((Zeroizing::new(plaintext), header))
}

fn random_bytes(buf: &mut [u8]) -> Result<(), String> {
    getrandom::getrandom(buf).map_err(|e| format!("Falha no CSPRNG do sistema: {e}"))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn current_uid() -> u32 {
    // SAFETY: geteuid não recebe ponteiros e não tem efeitos colaterais.
    unsafe { libc::geteuid() }
}

fn sync_parent_dir(parent: &Path) {
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
}

fn write_atomic_inner(path: &Path, data: &[u8], exclusive: bool) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| "Caminho de cofre inválido.".to_string())?;
    for _ in 0..8 {
        let mut rnd = [0u8; 8];
        random_bytes(&mut rnd)?;
        let tmp = parent.join(format!(
            ".{}.tmp-{}",
            file_name.to_string_lossy(),
            hex_encode(&rnd)
        ));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true).mode(0o600);
        let mut file = match opts.open(&tmp) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "Não foi possível criar arquivo temporário em '{}': {e}",
                    parent.display()
                ))
            }
        };
        let write_result = (|| -> Result<(), String> {
            file.write_all(data)
                .map_err(|e| format!("Falha ao gravar o cofre: {e}"))?;
            file.sync_all()
                .map_err(|e| format!("Falha ao sincronizar o cofre: {e}"))?;
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("Falha ao ajustar permissões do cofre: {e}"))?;
            Ok(())
        })();
        drop(file);
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        if exclusive {
            // Atomic no-clobber publication via hard_link(2); fails with AlreadyExists on collision.
            match fs::hard_link(&tmp, path) {
                Ok(()) => {
                    let _ = fs::remove_file(&tmp);
                    sync_parent_dir(parent);
                    return Ok(());
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    let _ = fs::remove_file(&tmp);
                    return Err(format!(
                        "Já existe um cofre ou arquivo em '{}'. Criação abortada para evitar sobrescrita.",
                        path.display()
                    ));
                }
                Err(_) => {
                    // Fallback for filesystems without hard-link support (e.g. FAT32/exFAT)
                    if fs::symlink_metadata(path).is_ok() {
                        let _ = fs::remove_file(&tmp);
                        return Err(format!(
                            "Já existe um cofre ou arquivo em '{}'. Criação abortada para evitar sobrescrita.",
                            path.display()
                        ));
                    }
                    if let Err(e) = fs::rename(&tmp, path) {
                        let _ = fs::remove_file(&tmp);
                        return Err(format!("Falha ao gravar cofre atomicamente: {e}"));
                    }
                    sync_parent_dir(parent);
                    return Ok(());
                }
            }
        }
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Falha ao gravar cofre atomicamente: {e}"));
        }
        sync_parent_dir(parent);
        return Ok(());
    }
    Err("Não foi possível reservar um nome temporário único para o cofre.".to_string())
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    write_atomic_inner(path, data, false)
}

fn write_atomic_exclusive(path: &Path, data: &[u8]) -> Result<(), String> {
    write_atomic_inner(path, data, true)
}

fn create_session_dir() -> Result<PathBuf, String> {
    let uid = current_uid();
    let mut bases: Vec<PathBuf> = Vec::new();
    let shm = PathBuf::from("/dev/shm");
    if shm.is_dir() {
        bases.push(shm);
    }
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR") {
        if !xdg.is_empty() {
            let candidate = PathBuf::from(xdg);
            if candidate.is_dir() && !bases.iter().any(|p| p == &candidate) {
                bases.push(candidate);
            }
        }
    }
    let tmp_base = std::env::temp_dir();
    if !bases.iter().any(|p| p == &tmp_base) {
        bases.push(tmp_base);
    }

    for base in bases {
        for _ in 0..8 {
            let mut rnd = [0u8; 16];
            random_bytes(&mut rnd)?;
            let candidate = base.join(format!(
                "soberano-vault-{uid}-{}",
                hex_encode(&rnd)
            ));
            let mut builder = DirBuilder::new();
            builder.mode(0o700);
            match builder.create(&candidate) {
                Ok(()) => {
                    fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700))
                        .map_err(|e| format!("Falha ao ajustar permissões da sessão: {e}"))?;
                    return Ok(candidate);
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(_) => break,
            }
        }
    }
    Err("Não foi possível criar diretório de sessão temporário.".to_string())
}

fn validate_archive_path(raw: &[u8]) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.contains(&0) || raw[0] == b'/' {
        return Err(format!(
            "Caminho inválido no arquivo interno: '{}'",
            String::from_utf8_lossy(raw)
        ));
    }
    let mut out = PathBuf::new();
    for segment in raw.split(|&b| b == b'/') {
        if segment.is_empty() || segment == b"." || segment == b".." {
            return Err(format!(
                "Caminho inválido no arquivo interno: '{}'",
                String::from_utf8_lossy(raw)
            ));
        }
        out.push(OsStr::from_bytes(segment));
    }
    if out.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!(
            "Caminho inválido no arquivo interno: '{}'",
            String::from_utf8_lossy(raw)
        ));
    }
    Ok(out)
}

fn push_path_mode(out: &mut Vec<u8>, rel: &[u8], mode: u32) {
    out.extend_from_slice(&(rel.len() as u32).to_le_bytes());
    out.extend_from_slice(rel);
    out.extend_from_slice(&mode.to_le_bytes());
}

fn pack_sources(sources: &[PathBuf]) -> Result<(Vec<u8>, VaultStats), String> {
    let mut out = Vec::new();
    out.extend_from_slice(ARCHIVE_MAGIC);
    let mut stats = VaultStats {
        files: 0,
        dirs: 0,
        encrypted_bytes: 0,
    };
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    for src in sources {
        let meta = fs::symlink_metadata(src)
            .map_err(|e| format!("Não foi possível ler '{}': {e}", src.display()))?;
        let name = src.file_name().ok_or_else(|| {
            format!("Origem sem nome de arquivo utilizável: '{}'", src.display())
        })?;
        let rel = name.as_bytes().to_vec();
        validate_archive_path(&rel)?;
        pack_node(src, &rel, &meta, &mut out, &mut stats, &mut seen)?;
    }
    Ok((out, stats))
}

fn pack_work_dir(work_dir: &Path) -> Result<(Vec<u8>, VaultStats), String> {
    let meta = fs::symlink_metadata(work_dir).map_err(|e| {
        format!(
            "Diretório de trabalho da sessão indisponível '{}': {e}",
            work_dir.display()
        )
    })?;
    if !meta.is_dir() {
        return Err("Diretório de trabalho da sessão não é um diretório.".to_string());
    }
    let mut children: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(work_dir)
        .map_err(|e| format!("Falha ao listar sessão '{}': {e}", work_dir.display()))?
    {
        let entry = entry.map_err(|e| format!("Falha ao ler entrada da sessão: {e}"))?;
        children.push(entry.path());
    }
    children.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
    pack_sources(&children)
}

fn pack_node(
    path: &Path,
    rel: &[u8],
    meta: &Metadata,
    out: &mut Vec<u8>,
    stats: &mut VaultStats,
    seen: &mut HashSet<Vec<u8>>,
) -> Result<(), String> {
    if !seen.insert(rel.to_vec()) {
        return Err(format!(
            "Entrada duplicada no cofre: '{}'",
            String::from_utf8_lossy(rel)
        ));
    }
    let mode = (meta.permissions().mode() & 0o777) as u32;
    let ft = meta.file_type();
    if ft.is_dir() {
        out.push(KIND_DIR);
        push_path_mode(out, rel, mode);
        stats.dirs += 1;
        let mut children: Vec<PathBuf> = Vec::new();
        for entry in fs::read_dir(path)
            .map_err(|e| format!("Falha ao listar diretório '{}': {e}", path.display()))?
        {
            let entry = entry
                .map_err(|e| format!("Falha ao ler entrada em '{}': {e}", path.display()))?;
            children.push(entry.path());
        }
        children.sort_by(|a, b| a.as_os_str().as_bytes().cmp(b.as_os_str().as_bytes()));
        for child in children {
            let child_name = child.file_name().ok_or_else(|| {
                format!("Entrada sem nome em '{}'.", path.display())
            })?;
            let name_bytes = child_name.as_bytes();
            let mut child_rel = Vec::with_capacity(rel.len() + 1 + name_bytes.len());
            child_rel.extend_from_slice(rel);
            child_rel.push(b'/');
            child_rel.extend_from_slice(name_bytes);
            let child_meta = fs::symlink_metadata(&child).map_err(|e| {
                format!("Não foi possível ler '{}': {e}", child.display())
            })?;
            pack_node(&child, &child_rel, &child_meta, out, stats, seen)?;
        }
    } else if ft.is_file() {
        let data = fs::read(path)
            .map_err(|e| format!("Falha ao ler arquivo '{}': {e}", path.display()))?;
        out.push(KIND_FILE);
        push_path_mode(out, rel, mode);
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
        out.extend_from_slice(&data);
        stats.files += 1;
    } else if ft.is_symlink() {
        let target = fs::read_link(path)
            .map_err(|e| format!("Falha ao ler symlink '{}': {e}", path.display()))?;
        let target_bytes = target.as_os_str().as_bytes();
        if target_bytes.is_empty() || target_bytes.len() > u32::MAX as usize {
            return Err(format!("Alvo de symlink inválido em '{}'.", path.display()));
        }
        out.push(KIND_SYMLINK);
        push_path_mode(out, rel, mode);
        out.extend_from_slice(&(target_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(target_bytes);
    } else {
        return Err(format!(
            "Tipo de arquivo não suportado no cofre: '{}'",
            path.display()
        ));
    }
    Ok(())
}

fn read_u32(data: &[u8], cursor: &mut usize) -> Result<u32, String> {
    if data.len().saturating_sub(*cursor) < 4 {
        return Err("Arquivo interno truncado.".to_string());
    }
    let mut buf = [0u8; 4];
    buf.copy_from_slice(&data[*cursor..*cursor + 4]);
    *cursor += 4;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64(data: &[u8], cursor: &mut usize) -> Result<u64, String> {
    if data.len().saturating_sub(*cursor) < 8 {
        return Err("Arquivo interno truncado.".to_string());
    }
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&data[*cursor..*cursor + 8]);
    *cursor += 8;
    Ok(u64::from_le_bytes(buf))
}

fn prepare_destination(dest: &Path, rel: &Path) -> Result<PathBuf, String> {
    let mut names = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(name) => names.push(name),
            _ => return Err("Caminho inválido durante a extração.".to_string()),
        }
    }
    if names.is_empty() {
        return Err("Caminho vazio durante a extração.".to_string());
    }
    let last = names.len() - 1;
    let mut current = dest.to_path_buf();
    for (idx, name) in names.iter().enumerate() {
        current.push(name);
        if idx < last {
            match fs::symlink_metadata(&current) {
                Ok(md) => {
                    if md.file_type().is_symlink() {
                        return Err(format!(
                            "Caminho atravessa symlink durante a extração: '{}'",
                            rel.display()
                        ));
                    }
                    if !md.is_dir() {
                        return Err(format!(
                            "Componente de caminho não é diretório: '{}'",
                            rel.display()
                        ));
                    }
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    let mut builder = DirBuilder::new();
                    builder.mode(0o700);
                    builder.create(&current).map_err(|ce| {
                        format!("Falha ao criar diretório de extração: {ce}")
                    })?;
                }
                Err(e) => return Err(format!("Falha ao inspecionar destino: {e}")),
            }
        } else {
            match fs::symlink_metadata(&current) {
                Ok(_) => {
                    return Err(format!(
                        "Entrada duplicada ou já existente: '{}'",
                        rel.display()
                    ))
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Falha ao inspecionar destino: {e}")),
            }
        }
    }
    Ok(current)
}

fn unpack_archive(archive: &[u8], dest: &Path) -> Result<(), String> {
    if archive.len() < ARCHIVE_MAGIC.len() || &archive[..ARCHIVE_MAGIC.len()] != ARCHIVE_MAGIC {
        return Err("Formato interno do cofre inválido.".to_string());
    }
    let mut cursor = ARCHIVE_MAGIC.len();
    let mut dir_modes: Vec<(PathBuf, u32)> = Vec::new();
    while cursor < archive.len() {
        let kind = archive[cursor];
        cursor += 1;
        let path_len = read_u32(archive, &mut cursor)? as usize;
        if path_len == 0 || path_len > archive.len().saturating_sub(cursor) {
            return Err("Entrada truncada ou caminho inválido no arquivo interno.".to_string());
        }
        let raw_path = &archive[cursor..cursor + path_len];
        cursor += path_len;
        let rel = validate_archive_path(raw_path)?;
        let mode = read_u32(archive, &mut cursor)?;
        match kind {
            KIND_DIR => {
                let target = prepare_destination(dest, &rel)?;
                let mut builder = DirBuilder::new();
                builder.mode(0o700);
                builder
                    .create(&target)
                    .map_err(|e| format!("Falha ao criar diretório extraído: {e}"))?;
                dir_modes.push((target, mode));
            }
            KIND_FILE => {
                let size_u64 = read_u64(archive, &mut cursor)?;
                let size = usize::try_from(size_u64)
                    .map_err(|_| "Arquivo interno grande demais para a plataforma.".to_string())?;
                if size > archive.len().saturating_sub(cursor) {
                    return Err("Conteúdo de arquivo truncado no arquivo interno.".to_string());
                }
                let data = &archive[cursor..cursor + size];
                cursor += size;
                let target = prepare_destination(dest, &rel)?;
                let mut opts = OpenOptions::new();
                opts.write(true).create_new(true).mode(0o600);
                let mut file = opts
                    .open(&target)
                    .map_err(|e| format!("Falha ao criar arquivo extraído: {e}"))?;
                file.write_all(data)
                    .map_err(|e| format!("Falha ao escrever arquivo extraído: {e}"))?;
                drop(file);
                fs::set_permissions(&target, fs::Permissions::from_mode(mode & 0o777))
                    .map_err(|e| format!("Falha ao restaurar permissões do arquivo: {e}"))?;
            }
            KIND_SYMLINK => {
                let target_len = read_u32(archive, &mut cursor)? as usize;
                if target_len == 0 || target_len > archive.len().saturating_sub(cursor) {
                    return Err("Alvo de symlink truncado no arquivo interno.".to_string());
                }
                let target_bytes = &archive[cursor..cursor + target_len];
                cursor += target_len;
                if target_bytes.contains(&0) {
                    return Err("Alvo de symlink contém byte nulo.".to_string());
                }
                let target = prepare_destination(dest, &rel)?;
                let link_target = Path::new(OsStr::from_bytes(target_bytes));
                symlink(link_target, &target)
                    .map_err(|e| format!("Falha ao recriar symlink: {e}"))?;
            }
            _ => return Err(format!("Tipo de entrada desconhecido no arquivo interno: {kind}.")),
        }
    }
    for (dir, mode) in dir_modes.into_iter().rev() {
        fs::set_permissions(&dir, fs::Permissions::from_mode(mode & 0o777))
            .map_err(|e| format!("Falha ao restaurar permissões do diretório: {e}"))?;
    }
    Ok(())
}

fn wipe_file_zeros(path: &Path) -> Result<(), String> {
    let md = fs::symlink_metadata(path)
        .map_err(|e| format!("Falha ao inspecionar '{}' para limpeza: {e}", path.display()))?;
    if md.file_type().is_symlink() || !md.file_type().is_file() {
        fs::remove_file(path)
            .map_err(|e| format!("Falha ao remover '{}': {e}", path.display()))?;
        return Ok(());
    }
    let len = md.len();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("Falha ao liberar escrita em '{}': {e}", path.display()))?;
    let mut file = OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("Falha ao abrir '{}' para wipe: {e}", path.display()))?;
    let zeros = [0u8; 65536];
    let mut remaining = len;
    while remaining > 0 {
        let chunk = remaining.min(zeros.len() as u64) as usize;
        file.write_all(&zeros[..chunk])
            .map_err(|e| format!("Falha ao sobrescrever '{}' com zeros: {e}", path.display()))?;
        remaining -= chunk as u64;
    }
    let _ = file.flush();
    let _ = file.sync_data();
    drop(file);
    fs::remove_file(path)
        .map_err(|e| format!("Falha ao remover '{}' após wipe: {e}", path.display()))?;
    Ok(())
}

fn wipe_dir_contents(dir: &Path) -> Result<(), String> {
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Falha ao ajustar permissões de '{}': {e}", dir.display()))?;
    let mut children = Vec::new();
    for entry in fs::read_dir(dir)
        .map_err(|e| format!("Falha ao listar '{}' para limpeza: {e}", dir.display()))?
    {
        let entry = entry.map_err(|e| format!("Falha ao ler entrada para limpeza: {e}"))?;
        children.push(entry.path());
    }
    for child in children {
        let md = fs::symlink_metadata(&child).map_err(|e| {
            format!("Falha ao inspecionar '{}' para limpeza: {e}", child.display())
        })?;
        if md.file_type().is_dir() && !md.file_type().is_symlink() {
            wipe_dir_contents(&child)?;
            fs::remove_dir(&child)
                .map_err(|e| format!("Falha ao remover diretório '{}': {e}", child.display()))?;
        } else {
            wipe_file_zeros(&child)?;
        }
    }
    Ok(())
}

fn wipe_directory(dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(format!(
                "Falha ao inspecionar diretório de sessão '{}': {e}",
                dir.display()
            ))
        }
        Ok(md) => {
            if md.file_type().is_symlink() {
                fs::remove_file(dir).map_err(|e| {
                    format!("Falha ao remover symlink de sessão '{}': {e}", dir.display())
                })?;
                return Ok(());
            }
            if !md.is_dir() {
                return Err(format!(
                    "Caminho de sessão não é diretório: '{}'",
                    dir.display()
                ));
            }
        }
    }
    wipe_dir_contents(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Falha ao ajustar permissões de '{}': {e}", dir.display()))?;
    fs::remove_dir(dir)
        .map_err(|e| format!("Falha ao remover diretório de sessão '{}': {e}", dir.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use std::sync::{Mutex, MutexGuard};

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn test_guard() -> MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    struct TestDir(PathBuf);

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn test_root(tag: &str) -> TestDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "soberano-vault-test-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("criar diretório de teste");
        TestDir(path)
    }

    fn shm_session_dirs() -> Vec<std::ffi::OsString> {
        let prefix = format!("soberano-vault-{}-", current_uid());
        let mut names = Vec::new();
        if let Ok(entries) = fs::read_dir("/dev/shm") {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with(&prefix) {
                        names.push(entry.file_name());
                    }
                }
            }
        }
        names.sort();
        names
    }

    fn push_raw_entry(
        buf: &mut Vec<u8>,
        kind: u8,
        path: &[u8],
        mode: u32,
        payload: &[u8],
    ) {
        buf.push(kind);
        buf.extend_from_slice(&(path.len() as u32).to_le_bytes());
        buf.extend_from_slice(path);
        buf.extend_from_slice(&mode.to_le_bytes());
        if kind == KIND_FILE {
            buf.extend_from_slice(&(payload.len() as u64).to_le_bytes());
            buf.extend_from_slice(payload);
        } else if kind == KIND_SYMLINK {
            buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            buf.extend_from_slice(payload);
        }
    }

    #[test]
    fn roundtrip_pack_unlock_relock() {
        let _guard = test_guard();
        let root = test_root("roundtrip");
        let source = root.0.join("origem");
        fs::create_dir_all(source.join("docs")).unwrap();
        fs::create_dir_all(source.join("vazia")).unwrap();

        let hello = source.join("docs/hello.txt");
        fs::write(&hello, "olá cofre").unwrap();
        fs::set_permissions(&hello, fs::Permissions::from_mode(0o640)).unwrap();

        let script = source.join("run.sh");
        fs::write(&script, "#!/bin/sh\necho ok\n").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o751)).unwrap();

        let link = source.join("atalho");
        symlink(Path::new("docs/hello.txt"), &link).unwrap();

        let vault_path = root.0.join("meu.svault");
        let password = "S0berana!Senha#2026";

        let stats = create_vault(&vault_path, &[source.clone()], password, 4096)
            .expect("create_vault");
        assert_eq!(stats.files, 2);
        assert_eq!(stats.dirs, 3);
        assert!(stats.encrypted_bytes > 0);
        assert!(is_vault_file(&vault_path));
        assert_eq!(
            fs::metadata(&vault_path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        let info = inspect_vault_header(&vault_path).expect("inspect");
        assert_eq!(info.version, 1);
        assert_eq!(info.mem_kib, 4096);
        assert_eq!(info.t_cost, DEFAULT_T_COST);
        assert_eq!(info.p_cost, DEFAULT_P_COST);
        assert_eq!(info.file_size, fs::metadata(&vault_path).unwrap().len());
        assert_eq!(info.payload_bytes + 81, info.file_size);

        let session = unlock_vault(&vault_path, password).expect("unlock");
        assert_eq!(session.vault_path, vault_path);
        assert_eq!(session.name, "meu");
        assert_eq!(session.mem_kib, 4096);
        assert_eq!(session.t_cost, DEFAULT_T_COST);
        assert_eq!(session.p_cost, DEFAULT_P_COST);
        assert!(session.work_dir.is_dir());
        assert_eq!(
            fs::metadata(&session.work_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        if Path::new("/dev/shm").is_dir() {
            assert!(session.work_dir.starts_with("/dev/shm"));
        }

        let work_source = session.work_dir.join("origem");
        assert_eq!(
            fs::read_to_string(work_source.join("docs/hello.txt")).unwrap(),
            "olá cofre"
        );
        assert_eq!(
            fs::metadata(work_source.join("docs/hello.txt"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o640
        );
        assert_eq!(
            fs::metadata(work_source.join("run.sh"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o751
        );
        assert!(work_source.join("vazia").is_dir());
        assert!(work_source.join("vazia").read_dir().unwrap().next().is_none());
        let link_md = fs::symlink_metadata(work_source.join("atalho")).unwrap();
        assert!(link_md.file_type().is_symlink());
        assert_eq!(
            fs::read_link(work_source.join("atalho")).unwrap(),
            PathBuf::from("docs/hello.txt")
        );

        fs::write(work_source.join("docs/novo.txt"), "arquivo novo").unwrap();
        fs::write(work_source.join("docs/hello.txt"), "editado").unwrap();

        let work_dir = session.work_dir.clone();
        let stats2 = lock_and_save_vault(&session, password).expect("lock_and_save");
        assert_eq!(stats2.files, 3);
        assert_eq!(stats2.dirs, 3);
        assert!(stats2.encrypted_bytes > 0);
        assert!(!work_dir.exists());
        assert_eq!(
            fs::metadata(&vault_path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        let session2 = unlock_vault(&vault_path, password).expect("unlock 2");
        let work2 = session2.work_dir.join("origem");
        assert_eq!(
            fs::read_to_string(work2.join("docs/novo.txt")).unwrap(),
            "arquivo novo"
        );
        assert_eq!(
            fs::read_to_string(work2.join("docs/hello.txt")).unwrap(),
            "editado"
        );

        let vault_before = fs::read(&vault_path).unwrap();
        discard_vault_session(&session2).expect("discard");
        assert!(!session2.work_dir.exists());
        assert_eq!(fs::read(&vault_path).unwrap(), vault_before);
    }

    #[test]
    fn wrong_password_fails_without_leaking_session_dir() {
        let _guard = test_guard();
        let root = test_root("wrongpass");
        let source = root.0.join("doc.txt");
        fs::write(&source, "conteúdo secreto").unwrap();
        let vault_path = root.0.join("cofre.svault");
        let password = "SenhaCorreta!42";
        create_vault(&vault_path, &[source], password, 4096).expect("create_vault");

        let before = shm_session_dirs();
        let err = unlock_vault(&vault_path, "SenhaErrada!42").expect_err("deve falhar");
        assert_eq!(err, AUTH_ERROR);
        let after = shm_session_dirs();
        assert_eq!(before, after, "senha errada não pode deixar pasta em /dev/shm");

        let err_short = create_vault(&root.0.join("curto.svault"), &[], "abc", 4096)
            .expect_err("senha curta deve falhar");
        assert!(err_short.contains("pelo menos 4"));
    }

    #[test]
    fn tamper_ciphertext_and_header_aad_fail_authentication() {
        let _guard = test_guard();
        let root = test_root("tamper");
        let source = root.0.join("dado.txt");
        fs::write(&source, "dado autenticado").unwrap();
        let vault_path = root.0.join("base.svault");
        let password = "Autenticidade!777";
        create_vault(&vault_path, &[source], password, 4096).expect("create_vault");
        let original = fs::read(&vault_path).unwrap();

        let mut ct_tampered = original.clone();
        let last = ct_tampered.len() - 1;
        ct_tampered[last] ^= 0x01;
        let ct_path = root.0.join("ct.svault");
        fs::write(&ct_path, &ct_tampered).unwrap();
        let err_ct = unlock_vault(&ct_path, password).expect_err("ciphertext adulterado");
        assert_eq!(err_ct, AUTH_ERROR);

        let mut header_tampered = original.clone();
        header_tampered[17] ^= 0x01;
        let hdr_path = root.0.join("hdr.svault");
        fs::write(&hdr_path, &header_tampered).unwrap();
        let err_hdr = unlock_vault(&hdr_path, password).expect_err("cabeçalho adulterado");
        assert_eq!(err_hdr, AUTH_ERROR);

        let session = unlock_vault(&vault_path, password).expect("original abre");
        discard_vault_session(&session).unwrap();
    }

    #[test]
    fn change_password_roundtrip() {
        let _guard = test_guard();
        let root = test_root("changepass");
        let source = root.0.join("nota.txt");
        fs::write(&source, "conteúdo persistente").unwrap();
        let vault_path = root.0.join("troca.svault");
        let old_password = "AntigaSenha!123";
        let new_password = "NovaSenha!9876";
        create_vault(&vault_path, &[source], old_password, 4096).expect("create_vault");
        let old_bytes = fs::read(&vault_path).unwrap();

        let short = change_vault_password(&vault_path, old_password, "abc")
            .expect_err("nova senha curta deve falhar");
        assert!(short.contains("pelo menos 4"));

        change_vault_password(&vault_path, old_password, new_password)
            .expect("change_vault_password");

        let err = unlock_vault(&vault_path, old_password).expect_err("senha antiga falha");
        assert_eq!(err, AUTH_ERROR);

        let session = unlock_vault(&vault_path, new_password).expect("senha nova abre");
        assert_eq!(
            fs::read_to_string(session.work_dir.join("nota.txt")).unwrap(),
            "conteúdo persistente"
        );
        discard_vault_session(&session).unwrap();

        let new_bytes = fs::read(&vault_path).unwrap();
        assert_ne!(old_bytes, new_bytes);
        assert_ne!(old_bytes[17..49], new_bytes[17..49]);
        assert_ne!(old_bytes[49..73], new_bytes[49..73]);
        assert_eq!(
            fs::metadata(&vault_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn unpack_rejects_path_traversal_and_symlink_escape() {
        let _guard = test_guard();
        let root = test_root("traversal");
        let dest = root.0.join("dest");
        fs::create_dir_all(&dest).unwrap();

        for bad in [
            &b"../escape.txt"[..],
            &b"/tmp/soberano-vault-escape.txt"[..],
            &b"a/../../escape.txt"[..],
            &b"./escape.txt"[..],
        ] {
            let mut archive = ARCHIVE_MAGIC.to_vec();
            push_raw_entry(&mut archive, KIND_FILE, bad, 0o644, b"x");
            let result = unpack_archive(&archive, &dest);
            assert!(result.is_err(), "caminho deveria ser rejeitado: {:?}", bad);
        }
        assert!(!root.0.join("escape.txt").exists());
        assert!(!dest.join("escape.txt").exists());

        let mut archive = ARCHIVE_MAGIC.to_vec();
        push_raw_entry(
            &mut archive,
            KIND_SYMLINK,
            b"link",
            0o777,
            root.0.as_os_str().as_bytes(),
        );
        push_raw_entry(&mut archive, KIND_FILE, b"link/escape_symlink.txt", 0o644, b"x");
        let result = unpack_archive(&archive, &dest);
        assert!(result.is_err(), "escrita via symlink deveria falhar");
        assert!(!root.0.join("escape_symlink.txt").exists());
    }

    #[test]
    fn password_strength_levels() {
        assert_eq!(password_strength_score("abc"), (0, "Muito fraca"));
        assert_eq!(password_strength_score("abcd"), (1, "Fraca"));
        assert_eq!(password_strength_score("Abcd1234"), (2, "Boa"));
        assert_eq!(password_strength_score("Abcd1234!xyz"), (3, "Forte"));
        assert_eq!(password_strength_score("Abcd1234!xyz#987"), (4, "Soberana"));
    }

    #[test]
    fn stress_120_files_nested_symlinks_binary_permissions_and_ram_wipe() {
        let _guard = test_guard();
        let root = test_root("stress120");
        let src = root.0.join("payload");
        fs::create_dir_all(src.join("profundo/nível_2/vazia")).unwrap();

        // 120 arquivos variados + 512 KiB binário + script executável + symlink relativo
        let mut expected_binary = Vec::with_capacity(512 * 1024);
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..(512 * 1024) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            expected_binary.push((x & 0xFF) as u8);
        }
        fs::write(src.join("blob_512k.bin"), &expected_binary).unwrap();
        let script_path = src.join("exec_script.sh");
        fs::write(&script_path, "#!/bin/sh\necho ok\n").unwrap();
        fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(src.join("vazio.dat"), b"").unwrap();
        std::os::unix::fs::symlink("exec_script.sh", src.join("atalho.sh")).unwrap();

        for i in 0..117 {
            let sub = src.join(format!("profundo/lote_{}", i % 6));
            fs::create_dir_all(&sub).unwrap();
            let p = sub.join(format!("ação_arquivo_{i:03}.txt"));
            fs::write(&p, format!("linha-{i}-conteúdo-seguro\n")).unwrap();
        }

        let vault_path = root.0.join("estresse.svault");
        let pass1 = "Soberano!Estresse#2026";
        let stats = create_vault(&vault_path, &[src.clone()], pass1, 16 * 1024).unwrap();
        assert_eq!(stats.files, 120);
        assert!(stats.encrypted_bytes > 512 * 1024);

        let vmode = fs::metadata(&vault_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(vmode, 0o600, "cofre em disco deve ter permissão 0600");

        let hdr = inspect_vault_header(&vault_path).unwrap();
        assert_eq!(hdr.version, 1);
        assert_eq!(hdr.mem_kib, 16 * 1024);

        // Destranca em /dev/shm e valida 100% da integridade
        let session = unlock_vault(&vault_path, pass1).unwrap();
        let wmode = fs::metadata(&session.work_dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(wmode, 0o700, "pasta em RAM deve ter permissão 0700");

        let unp_root = session.work_dir.join("payload");
        assert_eq!(fs::read(unp_root.join("blob_512k.bin")).unwrap(), expected_binary);
        assert_eq!(fs::read(unp_root.join("vazio.dat")).unwrap(), b"");
        let exec_m = fs::metadata(unp_root.join("exec_script.sh"))
            .unwrap()
            .permissions()
            .mode()
            & 0o111;
        assert_ne!(exec_m, 0, "bit executável deve ser preservado");
        assert_eq!(
            fs::read_link(unp_root.join("atalho.sh")).unwrap(),
            PathBuf::from("exec_script.sh")
        );
        assert!(unp_root.join("profundo/nível_2/vazia").is_dir());

        // Muta dentro da RAM: adiciona novo arquivo, edita existente, remove 10 arquivos
        fs::write(unp_root.join("novo_em_ram.txt"), "salvo-atomico").unwrap();
        fs::write(unp_root.join("profundo/lote_0/ação_arquivo_000.txt"), "editado").unwrap();
        for i in 1..=10 {
            fs::remove_file(unp_root.join(format!("profundo/lote_{}/ação_arquivo_{i:03}.txt", i % 6)))
                .unwrap();
        }

        let relock = lock_and_save_vault(&session, pass1).unwrap();
        assert_eq!(relock.files, 111);
        assert!(!session.work_dir.exists(), "work_dir em RAM deve ser removido após trancar");

        // Troca de senha sob payload pesado + verificação de recusa da antiga
        let pass2 = "NovaChave@Fortaleza#99";
        change_vault_password(&vault_path, pass1, pass2).unwrap();
        assert!(unlock_vault(&vault_path, pass1).is_err());

        let session2 = unlock_vault(&vault_path, pass2).unwrap();
        let unp2 = session2.work_dir.join("payload");
        assert_eq!(
            fs::read_to_string(unp2.join("novo_em_ram.txt")).unwrap(),
            "salvo-atomico"
        );
        assert_eq!(
            fs::read_to_string(unp2.join("profundo/lote_0/ação_arquivo_000.txt")).unwrap(),
            "editado"
        );
        assert!(!unp2.join("profundo/lote_1/ação_arquivo_001.txt").exists());
        discard_vault_session(&session2).unwrap();
        assert!(!session2.work_dir.exists(), "descarte deve limpar pasta em RAM");
    }

    #[test]
    fn create_vault_refuses_overwrite_verifies_integrity_and_caps_argon2_mem() {
        let root = test_root("vault-safety");
        let src = root.0.join("secret.txt");
        fs::write(&src, "dados-importantes").unwrap();
        let vault_path = root.0.join("meu.svault");

        create_vault(&vault_path, &[src.clone()], "SenhaForte#1", 8192).unwrap();
        let original_bytes = fs::read(&vault_path).unwrap();

        // Attempting to create over an existing vault MUST fail without touching it
        let dup = create_vault(&vault_path, &[src.clone()], "OutraSenha#2", 8192);
        assert!(dup.is_err());
        assert_eq!(fs::read(&vault_path).unwrap(), original_bytes);

        // Post-write independent verification succeeds with right password and fails with wrong/truncated
        assert!(verify_vault_integrity(&vault_path, "SenhaForte#1").is_ok());
        assert!(verify_vault_integrity(&vault_path, "Errada#0000").is_err());

        let trunc = root.0.join("trunc.svault");
        fs::write(&trunc, &original_bytes[..original_bytes.len() - 5]).unwrap();
        assert!(verify_vault_integrity(&trunc, "SenhaForte#1").is_err());

        // Extreme Argon2 mem_kib (> 1 GiB) in untrusted header MUST be rejected before allocation
        let mut forged = original_bytes.clone();
        let extreme_mem: u32 = 2 * 1024 * 1024;
        forged[5..9].copy_from_slice(&extreme_mem.to_le_bytes());
        let forged_path = root.0.join("extreme.svault");
        fs::write(&forged_path, &forged).unwrap();
        assert!(inspect_vault_header(&forged_path).is_err());
        assert!(unlock_vault(&forged_path, "SenhaForte#1").is_err());
    }
}


