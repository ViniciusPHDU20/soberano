use soberano_eac_core::model::*;
use soberano_eac_core::probe::{
    lookup_user_home, parse_hyprland_version, parse_nvidia_version, NVIDIA_580XX_PACKAGES,
};
use soberano_eac_core::session_gen::*;
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("✗ ERRO: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_usage();
        return Ok(());
    }

    match args[0].as_str() {
        "apply" => cmd_apply(&args[1..]),
        "audit" => cmd_audit(&args[1..]),
        "eac-status" => cmd_eac_status(),
        "boot-eac" => cmd_boot_eac(),
        "nvidia-580xx" => cmd_nvidia_580xx(&args[1..]),
        "rollback" => cmd_rollback(&args[1..]),
        other => Err(format!("Subcomando desconhecido: '{other}'. Use --help.")),
    }
}

fn print_usage() {
    println!(
        "soberano-eac-helper — Backend privilegiado do Soberano EAC Sandbox\n\
\n\
Uso (via pkexec ou sudo):\n\
  soberano-eac-helper apply --config <arquivo.toml> [--password-stdin] [--dry-run]\n\
  soberano-eac-helper audit --user <usuario> [--admin <admin>] [--json]\n\
  soberano-eac-helper eac-status\n\
  soberano-eac-helper boot-eac\n\
  soberano-eac-helper nvidia-580xx [--dry-run]\n\
  soberano-eac-helper rollback [--user <usuario>] [--purge-data]\n"
    );
}

fn require_root() -> Result<(), String> {
    let euid = unsafe { libc::geteuid() };
    if euid != 0 {
        return Err("Esta operação requer privilégios de root (execute via pkexec ou sudo).".into());
    }
    Ok(())
}

fn cmd_apply(args: &[String]) -> Result<(), String> {
    let mut config_path: Option<String> = None;
    let mut password_stdin = false;
    let mut dry_run = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                config_path = args.get(i).cloned();
            }
            "--password-stdin" => password_stdin = true,
            "--dry-run" => dry_run = true,
            other => return Err(format!("Argumento inválido em apply: {other}")),
        }
        i += 1;
    }

    let cfg_file = config_path.ok_or("Parâmetro obrigatório --config <arquivo.toml> ausente.")?;
    let raw = fs::read_to_string(&cfg_file)
        .map_err(|e| format!("Falha ao ler configuração '{cfg_file}': {e}"))?;
    let cfg: SandboxConfig =
        toml::from_str(&raw).map_err(|e| format!("Configuração TOML inválida: {e}"))?;
    validate_config(&cfg)?;

    let password = if password_stdin {
        let stdin = io::stdin();
        let mut line = String::new();
        stdin
            .lock()
            .read_line(&mut line)
            .map_err(|e| format!("Falha ao ler senha via stdin: {e}"))?;
        let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    } else {
        None
    };

    if dry_run {
        println!(":: [DRY-RUN] Configuração validada com sucesso:");
        println!("   Admin        : {}", cfg.admin_user);
        println!("   Usuário      : {}", cfg.sandbox_user);
        println!("   HOME isolado : {}", cfg.sandbox_home().display());
        println!("   GPU          : {:?}", cfg.gpu_vendor);
        println!("   Monitor      : {} ({})", cfg.monitor_name, cfg.monitor_mode);
        println!("   Protegidos   : {} alvo(s)", cfg.protected_targets.len() + 1);
        return Ok(());
    }

    require_root()?;

    // Verify caller identity when invoked via pkexec or sudo (prevent spoofing admin_user)
    if let Some(caller_user) = invoking_caller_username() {
        if caller_user != "root" && caller_user != cfg.admin_user {
            return Err(format!(
                "Identidade do solicitante ('{caller_user}') não corresponde ao admin_user informado ('{}').",
                cfg.admin_user
            ));
        }
    }

    // 1. Validate admin user exists and canonicalize admin HOME without following symlinks
    let admin_home = lookup_user_home(&cfg.admin_user)
        .ok_or_else(|| format!("Usuário administrador '{}' não existe no sistema.", cfg.admin_user))?;
    let admin_home_canon = ensure_real_dir_no_symlink(Path::new(&admin_home), "HOME do administrador")?;
    let admin_home = admin_home_canon.to_string_lossy().to_string();

    // 2. Ensure sandbox parent exists, is a real non-symlink dir, and is on a real Linux native filesystem
    let parent_path = Path::new(&cfg.sandbox_parent);
    if !parent_path.exists() {
        if cfg.sandbox_parent == "/var/lib/soberano-eac" {
            fs::create_dir_all(parent_path)
                .map_err(|e| format!("Falha ao criar {}: {e}", cfg.sandbox_parent))?;
        } else {
            return Err(format!(
                "Diretório-pai '{}' não existe ou o disco não está montado.",
                cfg.sandbox_parent
            ));
        }
    }
    let parent_canon = ensure_real_dir_no_symlink(parent_path, "Diretório-pai da sandbox")?;
    validate_sandbox_parent(&parent_canon.to_string_lossy(), &admin_home)?;
    let fstype = detect_target_fstype(&parent_canon.to_string_lossy())?;
    if !matches!(
        fstype.as_str(),
        "ext4" | "btrfs" | "xfs" | "f2fs" | "ext3"
    ) {
        return Err(format!(
            "A sandbox exige sistema de arquivos Linux nativo (ext4/btrfs/xfs), mas '{}' está em '{fstype}'.",
            parent_canon.display()
        ));
    }

    // Validate sandbox_home is not a symlink or an active mountpoint before mutating anything
    let sandbox_home = parent_canon.join(&cfg.sandbox_user);
    let sandbox_home_str = sandbox_home.to_string_lossy().to_string();
    validate_purge_target(&sandbox_home, &parent_canon, &cfg.sandbox_user, Some(&admin_home))?;
    if let Ok(meta) = fs::symlink_metadata(&sandbox_home) {
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!(
                "HOME da sandbox '{}' existe mas não é um diretório real (recusando symlink/arquivo).",
                sandbox_home.display()
            ));
        }
        if is_mountpoint(&sandbox_home) {
            return Err(format!(
                "HOME da sandbox '{}' é um ponto de montagem ativo — escolha um subdiretório dedicado.",
                sandbox_home.display()
            ));
        }
    }

    // Open & validate AppImage source ONCE (O_NOFOLLOW + ELF64 x86_64) before mutating anything
    let appimage_dst = sandbox_home.join("EpicGamesLauncher.AppImage");
    let mut verified_appimage_fd: Option<File> = None;
    if !cfg.appimage_source.is_empty() {
        verified_appimage_fd = Some(open_and_verify_appimage(Path::new(&cfg.appimage_source))?);
    } else if !appimage_dst.is_file() {
        return Err(format!(
            "Nenhum AppImage informado e '{}' ainda não existe. Selecione o EpicGamesLauncher.AppImage na aba Isolamento.",
            appimage_dst.display()
        ));
    } else {
        let _ = open_and_verify_appimage(&appimage_dst)?;
    }

    // Pre-validate all protected targets (canonical, real non-symlink dirs, non-system paths)
    let mut validated_targets: Vec<(PathBuf, bool)> = Vec::new();
    for target in &cfg.protected_targets {
        validate_protected_target_path(&target.path)?;
        let t_path = Path::new(&target.path);
        if fs::symlink_metadata(t_path).is_err() {
            println!("! Ignorando caminho ausente: {}", target.path);
            continue;
        }
        let t_canon = ensure_real_dir_no_symlink(t_path, "Alvo protegido")?;
        validate_protected_target_path(&t_canon.to_string_lossy())?;
        if target.lock_ntfs_fstab {
            let t_fs = detect_target_fstype(&t_canon.to_string_lossy())?;
            if !matches!(t_fs.as_str(), "ntfs3" | "ntfs" | "ntfs-3g" | "fuseblk") {
                return Err(format!(
                    "Alvo '{}' marcado como NTFS, mas o filesystem montado é '{t_fs}'.",
                    t_canon.display()
                ));
            }
        }
        validated_targets.push((t_canon, target.lock_ntfs_fstab));
    }

    // Load previous state if present (strictly verifying root ownership & non-symlink)
    let prev_state = load_trusted_state()?;

    let mut saved_modes: Vec<SavedPathMode> = prev_state
        .as_ref()
        .map(|s| s.saved_modes.clone())
        .unwrap_or_default();
    let mut record_mode = |path: &Path| {
        let p_str = path.to_string_lossy().to_string();
        if saved_modes.iter().any(|m| m.path == p_str) {
            return;
        }
        if let Ok(meta) = fs::symlink_metadata(path) {
            if !meta.file_type().is_symlink() {
                saved_modes.push(SavedPathMode {
                    path: p_str,
                    original_mode: meta.mode() & 0o7777,
                });
            }
        }
    };

    ensure_trusted_state_dir()?;

    // Record pre-mutation modes and persist initial rollback state BEFORE first system mutation
    record_mode(&admin_home_canon);
    record_mode(&parent_canon);
    for (t_canon, lock_ntfs) in &validated_targets {
        if !*lock_ntfs {
            record_mode(t_canon);
        }
    }
    let user_existed = lookup_user_home(&cfg.sandbox_user).is_some();
    let created_user = prev_state
        .as_ref()
        .map(|s| s.created_user)
        .unwrap_or(!user_existed);
    let mut modified_fstab = prev_state
        .as_ref()
        .map(|s| s.modified_fstab)
        .unwrap_or(false);
    let mut modified_fstab_mounts: Vec<String> = prev_state
        .as_ref()
        .map(|s| s.modified_fstab_mounts.clone())
        .unwrap_or_default();
    let mut installed_helper_bins = prev_state
        .as_ref()
        .map(|s| s.installed_helper_bins.clone())
        .unwrap_or_default();
    let mut installed_bin_hashes = prev_state
        .as_ref()
        .map(|s| s.installed_bin_hashes.clone())
        .unwrap_or_default();
    let mut protected_paths = vec![admin_home.clone()];
    for (t_canon, _) in &validated_targets {
        push_unique(&mut protected_paths, &t_canon.to_string_lossy());
    }

    let mut running_state = SavedState {
        schema_version: 2,
        admin_user: cfg.admin_user.clone(),
        sandbox_user: cfg.sandbox_user.clone(),
        sandbox_parent: parent_canon.to_string_lossy().to_string(),
        sandbox_home: sandbox_home_str.clone(),
        created_user,
        modified_fstab,
        modified_fstab_mounts: modified_fstab_mounts.clone(),
        installed_helper_bins: installed_helper_bins.clone(),
        installed_bin_hashes: installed_bin_hashes.clone(),
        saved_modes: saved_modes.clone(),
        protected_paths: protected_paths.clone(),
        metadata: BTreeMap::new(),
    };
    persist_state(&running_state)?;

    // 3. Harden DAC permissions
    println!(":: Blindando permissões DAC da sua conta principal e dos discos selecionados...");
    set_mode(&admin_home_canon, 0o700)?;
    println!("✓ {admin_home} travado em 0700 (invisível para {})", cfg.sandbox_user);

    set_mode(&parent_canon, 0o711)?;
    println!(
        "✓ {} configurado em 0711 (travessia sem listagem)",
        parent_canon.display()
    );

    for (t_canon, lock_ntfs) in &validated_targets {
        let t_str = t_canon.to_string_lossy().to_string();
        if *lock_ntfs {
            if harden_ntfs_mount(&t_str)? {
                modified_fstab = true;
                push_unique(&mut modified_fstab_mounts, &t_str);
                // Checkpoint state immediately after mutating /etc/fstab so rollback always sees it
                running_state.modified_fstab = true;
                running_state.modified_fstab_mounts = modified_fstab_mounts.clone();
                persist_state(&running_state)?;
            }
            let _ = set_mode(t_canon, 0o700);
            println!(
                "✓ {t_str} (NTFS) travado com fmask=0077,dmask=0077 (exclusivo de {})",
                cfg.admin_user
            );
        } else {
            set_mode(t_canon, 0o700)?;
            println!(
                "✓ {t_str} travado em 0700 (invisível para {})",
                cfg.sandbox_user
            );
        }
    }

    // 4. Create or update isolated user (ZERO sudo/wheel/storage groups)
    fs::create_dir_all(&sandbox_home)
        .map_err(|e| format!("Falha ao criar HOME isolado '{sandbox_home_str}': {e}"))?;

    if !user_existed {
        println!(
            ":: Criando usuário isolado '{}' em {}...",
            cfg.sandbox_user, sandbox_home_str
        );
        run_checked(
            Command::new("useradd").args([
                "-M",
                "-d",
                &sandbox_home_str,
                "-s",
                "/bin/bash",
                "-c",
                "Soberano EAC Sandbox",
                &cfg.sandbox_user,
            ]),
            "useradd",
        )?;
        println!("✓ Usuário '{}' criado sem grupos privilegiados", cfg.sandbox_user);
    } else {
        run_checked(
            Command::new("usermod").args([
                "-d",
                &sandbox_home_str,
                "-s",
                "/bin/bash",
                &cfg.sandbox_user,
            ]),
            "usermod",
        )?;
        println!(
            "✓ Usuário '{}' já existe — HOME garantido em {}",
            cfg.sandbox_user, sandbox_home_str
        );
    }

    // Strip privileged groups if any exist
    if let Ok(out) = Command::new("id").args(["-nG", &cfg.sandbox_user]).output() {
        let groups = String::from_utf8_lossy(&out.stdout);
        for grp in groups.split_whitespace() {
            if matches!(
                grp,
                "wheel" | "sudo" | "adm" | "disk" | "storage" | "docker" | "libvirt"
            ) {
                let _ = Command::new("gpasswd")
                    .args(["-d", &cfg.sandbox_user, grp])
                    .status();
                println!("! Removido grupo privilegiado '{grp}' de '{}'", cfg.sandbox_user);
            }
        }
    }

    // Set password securely via chpasswd stdin pipe if supplied
    if let Some(pw) = password {
        set_user_password(&cfg.sandbox_user, &pw)?;
        println!("✓ Senha de login do usuário '{}' atualizada", cfg.sandbox_user);
    }

    let (sb_uid, sb_gid) = lookup_uid_gid(&cfg.sandbox_user)?;

    // 5. Install or preserve Epic Games Launcher AppImage (single-FD copy, zero TOCTOU)
    if let Some(ref mut src_fd) = verified_appimage_fd {
        println!(":: Instalando Epic Games Launcher AppImage em {}...", appimage_dst.display());
        copy_fd_atomic(src_fd, &appimage_dst, 0o700, sb_uid, sb_gid)?;
        println!("✓ AppImage instalado em {}", appimage_dst.display());
    } else {
        chown_path(&appimage_dst, sb_uid, sb_gid)?;
        set_mode(&appimage_dst, 0o700)?;
        println!("✓ AppImage existente preservado em {}", appimage_dst.display());
    }

    // 6. Install optional Soberano companions into /usr/local/bin (tracking only newly created bins + SHA-256)
    let polkit_cmd =
        resolve_and_install_polkit(&cfg, &mut installed_helper_bins, &mut installed_bin_hashes)?;
    let (audio_daemon_cmd, audio_gui_cmd) =
        resolve_and_install_audio(&cfg, &mut installed_helper_bins, &mut installed_bin_hashes)?;
    let hud_keys_cmd =
        resolve_and_install_hud_bin(&cfg, &mut installed_helper_bins, &mut installed_bin_hashes)?;

    // 7. Generate isolated session scripts, audio rules & Hyprland config
    for sub in [
        ".config/hypr",
        ".config/pipewire/pipewire.conf.d",
        ".config/wireplumber/wireplumber.conf.d",
        ".config/systemd/user",
        ".config/soberano/audio",
        ".local/share",
        ".local/state/wireplumber",
        ".local/state/soberano/audio",
        ".cache",
        "Games",
        "Downloads",
    ] {
        let p = sandbox_home.join(sub);
        fs::create_dir_all(&p)
            .map_err(|e| format!("Falha ao criar '{}': {e}", p.display()))?;
        chown_path(&p, sb_uid, sb_gid)?;
        set_mode(&p, 0o700)?;
    }

    let (pref_sink, pref_source) = read_admin_wireplumber_defaults(&cfg.admin_user);

    write_owned_file(
        &sandbox_home.join(".config/pipewire/pipewire.conf.d/10-soberano-low-latency.conf"),
        &generate_pipewire_low_latency_conf(),
        0o600,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join(".config/wireplumber/wireplumber.conf.d/50-soberano-sandbox-audio.conf"),
        &generate_wireplumber_audio_conf(pref_sink.as_deref(), pref_source.as_deref()),
        0o600,
        sb_uid,
        sb_gid,
    )?;
    if let Some(ref daemon_cmd) = audio_daemon_cmd {
        write_owned_file(
            &sandbox_home.join(".config/systemd/user/soberano-audiod.service"),
            &generate_audiod_systemd_unit(daemon_cmd),
            0o644,
            sb_uid,
            sb_gid,
        )?;
        write_owned_file(
            &sandbox_home.join(".config/soberano/audio/config.toml"),
            &generate_audiod_config_toml(),
            0o600,
            sb_uid,
            sb_gid,
        )?;
        write_owned_file(
            &sandbox_home.join(".local/state/soberano/audio/state.json"),
            &generate_audiod_state_json(pref_sink.as_deref()),
            0o600,
            sb_uid,
            sb_gid,
        )?;
    }
    if pref_sink.is_some() || pref_source.is_some() {
        // Clear stale WirePlumber cached routes/stream pins on re-apply so a previously
        // misrouted output or 40% volume never shadows the inherited desktop audio setup.
        let _ = fs::remove_file(sandbox_home.join(".local/state/wireplumber/stream-properties"));
        let _ = fs::remove_file(sandbox_home.join(".local/state/wireplumber/default-routes"));
        let mut dn = String::from("[default-nodes]\n");
        if let Some(ref s) = pref_sink {
            dn.push_str(&format!("default.configured.audio.sink={s}\n"));
        }
        if let Some(ref s) = pref_source {
            dn.push_str(&format!("default.configured.audio.source={s}\n"));
        }
        write_owned_file(
            &sandbox_home.join(".local/state/wireplumber/default-nodes"),
            &dn,
            0o600,
            sb_uid,
            sb_gid,
        )?;
    }

    write_owned_file(
        &sandbox_home.join("init-audio.sh"),
        &generate_init_audio_sh(
            &cfg,
            audio_daemon_cmd.as_deref(),
            pref_sink.as_deref(),
            pref_source.as_deref(),
        ),
        0o700,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join("launch-epic.sh"),
        &generate_launch_epic_sh(&cfg),
        0o700,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join("run-epic-session.sh"),
        &generate_session_runner_sh(&cfg),
        0o700,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join("launch-discord.sh"),
        &generate_launch_discord_sh(&cfg),
        0o700,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join("verify-isolation.sh"),
        &generate_verify_isolation_sh(&cfg),
        0o700,
        sb_uid,
        sb_gid,
    )?;
    write_owned_file(
        &sandbox_home.join(".bashrc"),
        &generate_bashrc(&cfg),
        0o600,
        sb_uid,
        sb_gid,
    )?;

    let hypr_ver = detect_hyprland_version_root();
    let dialect = cfg.hyprland_dialect.resolve(hypr_ver);
    let term_bin = ["kitty", "alacritty", "foot", "ghostty", "wezterm", "konsole"]
        .iter()
        .find(|t| Path::new(&format!("/usr/bin/{t}")).is_file())
        .copied()
        .unwrap_or("kitty");

    let (hypr_filename, hypr_content) = generate_hyprland_session(
        &cfg,
        dialect,
        polkit_cmd.as_deref(),
        audio_daemon_cmd.as_deref(),
        audio_gui_cmd.as_deref(),
        hud_keys_cmd.as_deref(),
        term_bin,
    );
    let hypr_dir = sandbox_home.join(".config/hypr");
    let stale_name = if hypr_filename == "hyprland.lua" {
        "hyprland.conf"
    } else {
        "hyprland.lua"
    };
    let _ = fs::remove_file(hypr_dir.join(stale_name));
    let hypr_cfg_path = hypr_dir.join(hypr_filename);
    write_owned_file(&hypr_cfg_path, &hypr_content, 0o600, sb_uid, sb_gid)?;
    println!("✓ Sessão Hyprland gerada: {}", hypr_cfg_path.display());

    // Ensure sandbox HOME itself is locked 0700 and owned by sandbox_user
    chown_path(&sandbox_home, sb_uid, sb_gid)?;
    set_mode(&sandbox_home, 0o700)?;
    chown_path(&sandbox_home.join(".config"), sb_uid, sb_gid)?;
    set_mode(&sandbox_home.join(".config"), 0o700)?;
    chown_path(&sandbox_home.join(".local"), sb_uid, sb_gid)?;
    set_mode(&sandbox_home.join(".local"), 0o700)?;

    // Validate Hyprland config syntax headlessly if Hyprland binary exists
    if Path::new("/usr/bin/Hyprland").is_file() {
        verify_hyprland_config(&hypr_cfg_path);
    }

    // 8. Persist rollback state
    let mut metadata = BTreeMap::new();
    metadata.insert("gpu_vendor".into(), format!("{:?}", cfg.gpu_vendor));
    metadata.insert("monitor".into(), format!("{} {}", cfg.monitor_name, cfg.monitor_mode));
    metadata.insert("hypr_config".into(), hypr_filename.to_string());

    let state = SavedState {
        schema_version: 2,
        admin_user: cfg.admin_user.clone(),
        sandbox_user: cfg.sandbox_user.clone(),
        sandbox_parent: parent_canon.to_string_lossy().to_string(),
        sandbox_home: sandbox_home_str.clone(),
        created_user,
        modified_fstab,
        modified_fstab_mounts,
        installed_helper_bins,
        installed_bin_hashes,
        saved_modes,
        protected_paths: protected_paths.clone(),
        metadata,
    };
    persist_state(&state)?;
    println!("✓ Estado de rollback salvo em {STATE_FILE}");

    // 9. Run real privilege-dropped isolation audit immediately
    println!(":: Executando auditoria real de isolamento como '{}'...", cfg.sandbox_user);
    let report = run_isolation_audit(&cfg.sandbox_user, &cfg.admin_user, &protected_paths)?;
    print_audit_human(&report);
    if !report.all_passed {
        return Err("Auditoria detectou falha de isolamento — verifique os itens acima.".into());
    }
    println!("\n✓ Sandbox '{}' 100% aplicada e validada!", cfg.sandbox_user);
    Ok(())
}

fn cmd_audit(args: &[String]) -> Result<(), String> {
    require_root()?;
    let mut user: Option<String> = None;
    let mut admin: Option<String> = None;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--user" => {
                i += 1;
                user = args.get(i).cloned();
            }
            "--admin" => {
                i += 1;
                admin = args.get(i).cloned();
            }
            "--json" => json_mode = true,
            other => return Err(format!("Argumento inválido em audit: {other}")),
        }
        i += 1;
    }

    let state = load_trusted_state()?;

    let sandbox_user = user
        .or_else(|| state.as_ref().map(|s| s.sandbox_user.clone()))
        .ok_or("Informe --user <usuario> ou aplique a sandbox primeiro.")?;
    let admin_user = admin
        .or_else(|| state.as_ref().map(|s| s.admin_user.clone()))
        .or_else(|| env::var("PKEXEC_UID").ok().and_then(|u| lookup_username_by_uid(u.parse().ok()?)))
        .unwrap_or_else(|| "root".to_string());

    let mut extra_paths = state
        .as_ref()
        .map(|s| s.protected_paths.clone())
        .unwrap_or_default();

    // Also include common /mnt/* mountpoints so legacy manual sandboxes audit every disk
    if let Ok(entries) = fs::read_dir("/mnt") {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let s = p.to_string_lossy().to_string();
                if !extra_paths.contains(&s) {
                    extra_paths.push(s);
                }
            }
        }
    }

    let report = run_isolation_audit(&sandbox_user, &admin_user, &extra_paths)?;
    if json_mode {
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("Falha ao serializar JSON: {e}"))?;
        println!("{json}");
    } else {
        print_audit_human(&report);
    }

    if report.all_passed {
        Ok(())
    } else {
        Err("Uma ou mais checagens de isolamento falharam.".into())
    }
}

fn cmd_eac_status() -> Result<(), String> {
    require_root()?;
    let bin = Path::new("/usr/bin/eac-status");
    if !bin.is_file() {
        return Err("/usr/bin/eac-status não encontrado neste sistema (requer CachyOS).".into());
    }
    let status = Command::new(bin)
        .status()
        .map_err(|e| format!("Falha ao executar eac-status: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "eac-status terminou com código {:?}.",
            status.code()
        ))
    }
}

fn cmd_boot_eac() -> Result<(), String> {
    require_root()?;
    let bin = Path::new("/usr/bin/eac-setup");
    if !bin.is_file() {
        return Err("/usr/bin/eac-setup não encontrado neste sistema (requer CachyOS).".into());
    }
    println!(":: Agendando próximo boot único no kernel CachyOS EAC Linux v2...");
    let status = Command::new(bin)
        .arg("boot")
        .status()
        .map_err(|e| format!("Falha ao executar eac-setup boot: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "eac-setup boot falhou com código {:?}.",
            status.code()
        ))
    }
}

/// Pacotes da série 620/open que conflitam com a série proprietária 580xx.
/// O cache dos 620 é preservado para rollback manual pelo pacman.
const NVIDIA_620_CONFLICTS: [&str; 8] = [
    "nvidia-utils",
    "lib32-nvidia-utils",
    "nvidia-libgl",
    "lib32-nvidia-libgl",
    "opencl-nvidia",
    "lib32-opencl-nvidia",
    "libxnvctrl",
    "linux-cachyos-nvidia-open",
];

// linux-cachyos-eac-nvidia-open é conflito adicional do módulo EAC 580xx.
const NVIDIA_620_EAC_CONFLICT: &str = "linux-cachyos-eac-nvidia-open";

fn has_nvidia_gpu() -> bool {
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let class = fs::read_to_string(p.join("class"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !class.starts_with("0x0300") && !class.starts_with("0x0302") {
            continue;
        }
        let vendor = fs::read_to_string(p.join("vendor"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if vendor == "0x10de" || vendor.ends_with("10de") {
            return true;
        }
    }
    false
}

fn installed_system_packages() -> Result<HashSet<String>, String> {
    let out = Command::new("/usr/bin/pacman")
        .arg("-Qq")
        .output()
        .map_err(|e| format!("Falha ao executar pacman -Qq: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "pacman -Qq falhou com código {:?}.",
            out.status.code()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

/// Troca o driver NVIDIA 620 open kernel module pela série proprietária 580.196.11
/// (580xx) nos kernels normal e EAC (linux-cachyos + linux-cachyos-eac), resolvendo
/// a regressão Xid 109 / CTX SWITCH TIMEOUT em Fortnite/Proton.
fn cmd_nvidia_580xx(args: &[String]) -> Result<(), String> {
    let mut dry_run = false;
    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            other => return Err(format!("Argumento inválido em nvidia-580xx: {other}")),
        }
    }

    if !has_nvidia_gpu() {
        return Err("Nenhuma GPU NVIDIA detectada neste sistema (PCI vendor 10de).".into());
    }
    if !Path::new("/usr/bin/pacman").is_file() {
        return Err("pacman não encontrado em /usr/bin/pacman (requer Arch/CachyOS).".into());
    }

    let mut installed = installed_system_packages()?;
    let missing: Vec<&str> = NVIDIA_580XX_PACKAGES
        .iter()
        .copied()
        .filter(|pkg| !installed.contains(*pkg))
        .collect();

    let running_version = fs::read_to_string("/proc/driver/nvidia/version")
        .ok()
        .and_then(|raw| parse_nvidia_version(&raw))
        .unwrap_or_else(|| "desconhecida".into());

    if missing.is_empty() {
        println!(
            "✓ Driver NVIDIA 580xx (580.196.11) já instalado para os kernels normal e EAC (em execução: {running_version})."
        );
        if !running_version.starts_with("580.") {
            println!("  Reinicie para ativar o novo módulo (use 'Reiniciar no Kernel EAC' ou 'eac-setup boot').");
        }
        return Ok(());
    }

    let present_conflicts: Vec<&str> = NVIDIA_620_CONFLICTS
        .iter()
        .copied()
        .chain(std::iter::once(NVIDIA_620_EAC_CONFLICT))
        .filter(|pkg| installed.contains(*pkg))
        .collect();

    println!(":: Driver NVIDIA em execução: {running_version}");
    println!(
        ":: Pacotes 580xx ausentes: {}",
        missing.join(" ")
    );
    if !present_conflicts.is_empty() {
        println!(
            ":: Conflitantes da série 620 a remover na troca: {}",
            present_conflicts.join(" ")
        );
    }

    if dry_run {
        println!(
            ":: [DRY-RUN] Removeria: {}",
            if present_conflicts.is_empty() {
                "(nenhum)".to_string()
            } else {
                present_conflicts.join(" ")
            }
        );
        println!(
            ":: [DRY-RUN] Instalaria: {}",
            NVIDIA_580XX_PACKAGES.join(" ")
        );
        return Ok(());
    }

    require_root()?;

    // 1) Baixa tudo antes de mutar o sistema (se a rede falhar, nada muda).
    println!(":: Baixando pacotes 580xx (sem alterar o sistema)...");
    let dl_status = Command::new("/usr/bin/pacman")
        .args(["-Sw", "--noconfirm"])
        .args(&missing)
        .status()
        .map_err(|e| format!("Falha ao executar pacman -Sw: {e}"))?;
    if !dl_status.success() {
        return Err(format!(
            "pacman -Sw terminou com código {:?} — nenhuma alteração foi feita no sistema.",
            dl_status.code()
        ));
    }

    // 2) Remove os conflitantes da série 620. -Rdd desativa a checagem de
    //    dependências porque os novos pacotes 580xx fornecem nvidia-utils,
    //    lib32-nvidia-utils, opencl-nvidia etc. na transação seguinte.
    if !present_conflicts.is_empty() {
        println!(
            ":: Removendo pacotes conflitantes da série 620: {}",
            present_conflicts.join(" ")
        );
        let rm_status = Command::new("/usr/bin/pacman")
            .args(["-Rdd", "--noconfirm"])
            .args(&present_conflicts)
            .status()
            .map_err(|e| format!("Falha ao executar pacman -Rdd: {e}"))?;
        if !rm_status.success() {
            return Err(format!(
                "pacman -Rdd terminou com código {:?} — verifique o log acima.",
                rm_status.code()
            ));
        }
    }

    // 3) Instala a série proprietária 580.196.11.
    println!(":: Instalando driver NVIDIA 580.196.11 (série proprietária 580xx) para os kernels normal e EAC...");
    let status = Command::new("/usr/bin/pacman")
        .args(["-S", "--needed", "--noconfirm"])
        .args(&missing)
        .status()
        .map_err(|e| format!("Falha ao executar pacman -S: {e}"))?;
    if !status.success() {
        if !present_conflicts.is_empty() {
            println!(
                "! Falha ao instalar 580xx; tentando restaurar a série 620 anterior ({})...",
                present_conflicts.join(" ")
            );
            let _ = Command::new("/usr/bin/pacman")
                .args(["-S", "--needed", "--noconfirm"])
                .args(&present_conflicts)
                .status();
        }
        return Err(format!(
            "pacman -S terminou com código {:?} — verifique o log acima.",
            status.code()
        ));
    }

    installed = installed_system_packages()?;
    let still_missing: Vec<&str> = NVIDIA_580XX_PACKAGES
        .iter()
        .copied()
        .filter(|pkg| !installed.contains(*pkg))
        .collect();
    if !still_missing.is_empty() {
        return Err(format!(
            "Após o pacman, ainda faltam: {}",
            still_missing.join(", ")
        ));
    }

    println!("✓ Driver NVIDIA 580xx (580.196.11) instalado para os kernels normal e EAC.");
    if installed.contains("linux-cachyos-eac-nvidia-open") || installed.contains("nvidia-utils") {
        return Err("Pacotes conflitantes da série 620 ainda aparecem instalados (nvidia-utils/open); revise com pacman -Qq.".into());
    }
    println!("  Reinicie no kernel EAC ('Reiniciar no Kernel EAC' ou 'sudo eac-setup boot') para ativar o driver 580xx.");
    Ok(())
}

fn cmd_rollback(args: &[String]) -> Result<(), String> {
    require_root()?;
    let mut user_override: Option<String> = None;
    let mut purge_data = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--user" => {
                i += 1;
                user_override = args.get(i).cloned();
            }
            "--purge-data" => purge_data = true,
            other => return Err(format!("Argumento inválido em rollback: {other}")),
        }
        i += 1;
    }

    let state = load_trusted_state()?;

    let caller_user = invoking_caller_username();
    let admin_user = state
        .as_ref()
        .map(|s| s.admin_user.clone())
        .or_else(|| caller_user.clone())
        .unwrap_or_else(|| "root".to_string());

    // When persisted state exists, refuse overriding --user to a different account
    let sandbox_user = match (&state, user_override) {
        (Some(st), Some(ov)) if ov != st.sandbox_user => {
            return Err(format!(
                "Recusando rollback para '{}': estado persistido pertence exclusivamente a '{}'.",
                ov, st.sandbox_user
            ));
        }
        (Some(st), _) => st.sandbox_user.clone(),
        (None, Some(ov)) => ov,
        (None, None) => {
            return Err("Nenhum estado de sandbox encontrado em /var/lib/soberano-eac-sandbox/state.toml. Informe --user <usuario>.".into());
        }
    };

    // Refuse removing root, admin, caller, reserved accounts, or any system UID (< 1000)
    if sandbox_user == "root"
        || sandbox_user == admin_user
        || caller_user.as_deref() == Some(sandbox_user.as_str())
        || validate_username(&sandbox_user, &admin_user).is_err()
    {
        return Err("Recusando remover usuário administrativo, reservado ou root.".into());
    }
    let pre_del_uid = lookup_uid_gid(&sandbox_user).ok().map(|(u, _)| u);
    if let Some(uid) = pre_del_uid {
        if uid < 1000 {
            return Err(format!(
                "Recusando remover conta de sistema '{sandbox_user}' (UID {uid} < 1000)."
            ));
        }
    }

    // Validate purge target strictly BEFORE deleting anything
    let verified_purge_dir: Option<PathBuf> = if purge_data {
        let Some(ref st) = state else {
            return Err(
                "Recusando --purge-data sem estado persistido em /var/lib/soberano-eac-sandbox/state.toml."
                    .into(),
            );
        };
        let admin_home = lookup_user_home(&st.admin_user);
        let p_raw = Path::new(&st.sandbox_home);
        let parent_raw = Path::new(&st.sandbox_parent);
        validate_purge_target(p_raw, parent_raw, &st.sandbox_user, admin_home.as_deref())?;
        if let Ok(meta) = fs::symlink_metadata(p_raw) {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "Recusando --purge-data: '{}' é symlink ou não é diretório real.",
                    p_raw.display()
                ));
            }
            if is_mountpoint(p_raw) {
                return Err(format!(
                    "Recusando --purge-data: '{}' é um ponto de montagem ativo.",
                    p_raw.display()
                ));
            }
            let p_canon = fs::canonicalize(p_raw)
                .map_err(|e| format!("Falha ao canonicalizar '{}': {e}", p_raw.display()))?;
            let parent_canon = fs::canonicalize(parent_raw)
                .map_err(|e| format!("Falha ao canonicalizar '{}': {e}", parent_raw.display()))?;
            validate_purge_target(&p_canon, &parent_canon, &st.sandbox_user, admin_home.as_deref())?;
            let expected_owner_ok = pre_del_uid.map(|u| meta.uid() == u).unwrap_or(false)
                || p_canon.join("launch-epic.sh").is_file();
            if !expected_owner_ok {
                return Err(format!(
                    "Recusando --purge-data: '{}' não pertence à conta sandbox nem contém assinatura da sandbox.",
                    p_canon.display()
                ));
            }
            Some(p_canon)
        } else {
            None
        }
    } else {
        None
    };

    let sandbox_home = state
        .as_ref()
        .map(|s| s.sandbox_home.clone())
        .or_else(|| lookup_user_home(&sandbox_user))
        .unwrap_or_default();

    println!(":: Revertendo sandbox '{}'...", sandbox_user);
    if lookup_user_home(&sandbox_user).is_some() {
        let _ = Command::new("pkill").args(["-u", &sandbox_user]).status();
        std::thread::sleep(std::time::Duration::from_millis(400));
        run_checked(Command::new("userdel").arg(&sandbox_user), "userdel")?;
        println!("✓ Usuário isolado '{}' removido", sandbox_user);
    }

    if let Some(ref purge_path) = verified_purge_dir {
        fs::remove_dir_all(purge_path)
            .map_err(|e| format!("Falha ao apagar dados em '{}': {e}", purge_path.display()))?;
        println!("✓ Dados da sandbox apagados em {}", purge_path.display());
    } else if !sandbox_home.is_empty() {
        println!("✓ Arquivos dos jogos preservados em {sandbox_home}");
    }

    let mut rollback_warnings: Vec<String> = Vec::new();
    if let Some(ref st) = state {
        if st.modified_fstab {
            let mounts_to_revert: Vec<String> = if !st.modified_fstab_mounts.is_empty() {
                st.modified_fstab_mounts.clone()
            } else {
                st.protected_paths.clone()
            };
            match revert_ntfs_fstab_entries(&mounts_to_revert) {
                Ok(true) => println!("✓ Opções fmask/dmask removidas cirurgicamente do /etc/fstab (demais edições preservadas)"),
                Ok(false) => println!("✓ /etc/fstab já estava sem opções fmask=0077/dmask=0077 da sandbox"),
                Err(e) => rollback_warnings.push(format!("fstab: {e}")),
            }
        }
        for saved in &st.saved_modes {
            let p = Path::new(&saved.path);
            if let Ok(meta) = fs::symlink_metadata(p) {
                if meta.file_type().is_symlink() {
                    rollback_warnings.push(format!("ignorado symlink em {}", saved.path));
                    continue;
                }
                if let Err(e) = set_mode(p, saved.original_mode) {
                    rollback_warnings.push(format!("chmod {}: {e}", saved.path));
                } else {
                    println!("✓ Permissão restaurada em {} ({:04o})", saved.path, saved.original_mode);
                }
            }
        }
        for bin in &st.installed_helper_bins {
            let bp = Path::new(bin);
            if bin.starts_with("/usr/local/bin/soberano-") {
                if let Ok(meta) = fs::symlink_metadata(bp) {
                    if !meta.file_type().is_symlink() && meta.is_file() {
                        if let Some(expected_hash) = st.installed_bin_hashes.get(bin) {
                            match fs::read(bp) {
                                Ok(bytes) if sha256_hex(&bytes) != *expected_hash => {
                                    println!("! Preservando {bin}: conteúdo foi alterado após a instalação da sandbox.");
                                    continue;
                                }
                                Err(e) => {
                                    rollback_warnings.push(format!("hash {bin}: {e}"));
                                    continue;
                                }
                                Ok(_) => {}
                            }
                        }
                        if let Err(e) = fs::remove_file(bp) {
                            rollback_warnings.push(format!("rm {bin}: {e}"));
                        } else {
                            println!("✓ Binário auxiliar removido: {bin}");
                        }
                    }
                }
            }
        }
    }

    if !rollback_warnings.is_empty() {
        return Err(format!(
            "Rollback parcial — revise os avisos: {}",
            rollback_warnings.join(" | ")
        ));
    }

    let _ = fs::remove_file(STATE_FILE);
    println!("✓ Rollback concluído com segurança.");
    Ok(())
}

fn run_isolation_audit(
    sandbox_user: &str,
    admin_user: &str,
    extra_paths: &[String],
) -> Result<AuditReport, String> {
    let sandbox_home = lookup_user_home(sandbox_user)
        .ok_or_else(|| format!("Usuário isolado '{sandbox_user}' não encontrado em /etc/passwd."))?;

    let mut targets: Vec<String> = Vec::new();
    if admin_user != "root" && !admin_user.is_empty() {
        if let Some(admin_home) = lookup_user_home(admin_user) {
            for sub in [
                admin_home.clone(),
                format!("{admin_home}/.ssh"),
                format!("{admin_home}/.gnupg"),
            ] {
                if Path::new(&sub).exists() && !targets.contains(&sub) {
                    targets.push(sub);
                }
            }
        }
    }
    if let Some(parent) = Path::new(&sandbox_home).parent() {
        let p_str = parent.to_string_lossy().to_string();
        if p_str != "/" && p_str != "/var/lib/soberano-eac" && !targets.contains(&p_str) {
            targets.push(p_str);
        }
    }
    for p in extra_paths {
        if p != &sandbox_home && Path::new(p).exists() && !targets.contains(p) {
            targets.push(p.clone());
        }
        // Also check SteamLibrary sibling inside sandbox parent if present
        let steam_lib = format!("{}/SteamLibrary", p.trim_end_matches('/'));
        if Path::new(&steam_lib).is_dir() && !targets.contains(&steam_lib) {
            targets.push(steam_lib);
        }
    }

    let mut items = Vec::new();
    let mut all_passed = true;

    for target in targets {
        let out = Command::new("runuser")
            .args(["-u", sandbox_user, "--", "env", "LC_ALL=C", "ls", "-A", &target])
            .output()
            .map_err(|e| format!("Falha ao executar runuser para auditar '{target}': {e}"))?;

        if out.status.success() {
            all_passed = false;
            items.push(AuditItem {
                target: target.clone(),
                status: CheckStatus::Fail,
                detail: "VAZAMENTO: usuário isolado conseguiu listar este caminho!".into(),
            });
        } else {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let lower = stderr.to_ascii_lowercase();
            if lower.contains("permission denied") || lower.contains("permissão negada") {
                items.push(AuditItem {
                    target,
                    status: CheckStatus::Pass,
                    detail: "Bloqueado (Permission denied confirmado no stderr)".into(),
                });
            } else {
                all_passed = false;
                items.push(AuditItem {
                    target,
                    status: CheckStatus::Warn,
                    detail: format!(
                        "Não verificado (exit {:?}, stderr inesperado: {})",
                        out.status.code(),
                        if stderr.is_empty() { "vazio" } else { &stderr }
                    ),
                });
            }
        }
    }

    // Check sudo / privileged groups
    let sudo_out = Command::new("runuser")
        .args(["-u", sandbox_user, "--", "sudo", "-n", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let sudo_allowed = sudo_out.map(|s| s.success()).unwrap_or(false);

    let groups_txt = Command::new("id")
        .args(["-nG", sandbox_user])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let bad_group = groups_txt.split_whitespace().any(|g| {
        matches!(
            g,
            "wheel" | "sudo" | "adm" | "disk" | "storage" | "docker" | "libvirt"
        )
    });

    if sudo_allowed || bad_group {
        all_passed = false;
        items.push(AuditItem {
            target: "Privilégios / Grupos".into(),
            status: CheckStatus::Fail,
            detail: format!("VAZAMENTO: sudo={sudo_allowed}, grupos=[{groups_txt}]"),
        });
    } else {
        items.push(AuditItem {
            target: "Privilégios / Grupos".into(),
            status: CheckStatus::Pass,
            detail: format!("Sem sudo; grupos=[{groups_txt}]"),
        });
    }

    // Check AppImage presence inside sandbox HOME
    let appimage = Path::new(&sandbox_home).join("EpicGamesLauncher.AppImage");
    if appimage.is_file() {
        items.push(AuditItem {
            target: appimage.to_string_lossy().to_string(),
            status: CheckStatus::Pass,
            detail: "AppImage isolado presente e executável".into(),
        });
    } else {
        items.push(AuditItem {
            target: appimage.to_string_lossy().to_string(),
            status: CheckStatus::Warn,
            detail: "EpicGamesLauncher.AppImage ainda não instalado nesta sandbox".into(),
        });
    }

    let free_space = Command::new("df")
        .args(["-h", &sandbox_home])
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .nth(1)
                .map(|l| l.trim().to_string())
        })
        .unwrap_or_else(|| "indisponível".into());

    let kernel_release = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".into());

    Ok(AuditReport {
        sandbox_user: sandbox_user.to_string(),
        sandbox_home,
        kernel_release,
        free_space,
        items,
        all_passed,
    })
}

fn print_audit_human(report: &AuditReport) {
    println!(
        "=== Auditoria de Isolamento: {} (HOME={}) ===",
        report.sandbox_user, report.sandbox_home
    );
    for item in &report.items {
        let icon = match item.status {
            CheckStatus::Pass => "✓",
            CheckStatus::Warn => "!",
            CheckStatus::Fail => "✗",
            CheckStatus::Info => "i",
        };
        println!("{icon} {:<8} {} — {}", item.status.tag(), item.target, item.detail);
    }
    println!("Espaço na sandbox : {}", report.free_space);
    println!("Kernel ativo      : {}", report.kernel_release);
    if report.all_passed {
        println!("=== ISOLAMENTO 100% VALIDADO ===");
    } else {
        println!("=== ATENÇÃO: VERIFIQUE AS FALHAS ACIMA ===");
    }
}

fn harden_ntfs_mount(mountpoint: &str) -> Result<bool, String> {
    let raw = fs::read_to_string(FSTAB_PATH)
        .map_err(|e| format!("Falha ao ler {FSTAB_PATH}: {e}"))?;
    let mut new_lines = Vec::new();
    let mut any_changed = false;

    for line in raw.lines() {
        let (updated, changed) = harden_ntfs_fstab_line(line, mountpoint);
        if changed {
            any_changed = true;
        }
        new_lines.push(updated);
    }

    if any_changed {
        if !Path::new(FSTAB_BACKUP_PATH).is_file() {
            write_atomic_root(Path::new(FSTAB_BACKUP_PATH), raw.as_bytes(), 0o600)?;
            println!("✓ Backup de /etc/fstab salvo em {FSTAB_BACKUP_PATH}");
        }
        let mut rebuilt = new_lines.join("\n");
        rebuilt.push('\n');
        write_atomic_root(Path::new(FSTAB_PATH), rebuilt.as_bytes(), 0o644)?;
        run_checked(Command::new("systemctl").arg("daemon-reload"), "systemctl daemon-reload")?;
        // Prefer atomic remount so the volume is NEVER left unmounted on error.
        let remount_ok = Command::new("mount")
            .args(["-o", "remount", mountpoint])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !remount_ok {
            println!(
                "! Remount imediato de {mountpoint} não aceito pelo driver — aplicando chmod 0700 imediato (fmask/dmask=0077 entra no próximo boot sem desmontar seu disco)."
            );
        }
    }
    Ok(any_changed)
}

fn revert_ntfs_fstab_entries(mountpoints: &[String]) -> Result<bool, String> {
    if !Path::new(FSTAB_PATH).is_file() {
        return Ok(false);
    }
    let raw = fs::read_to_string(FSTAB_PATH)
        .map_err(|e| format!("Falha ao ler {FSTAB_PATH}: {e}"))?;
    let mut any_changed = false;
    let mut new_lines = Vec::new();
    for line in raw.lines() {
        let mut cur = line.to_string();
        for mp in mountpoints {
            let (updated, changed) = revert_ntfs_fstab_line(&cur, mp);
            if changed {
                any_changed = true;
                cur = updated;
            }
        }
        new_lines.push(cur);
    }
    if any_changed {
        let mut rebuilt = new_lines.join("\n");
        rebuilt.push('\n');
        write_atomic_root(Path::new(FSTAB_PATH), rebuilt.as_bytes(), 0o644)?;
        run_checked(Command::new("systemctl").arg("daemon-reload"), "systemctl daemon-reload")?;
    }
    Ok(any_changed)
}

fn install_tracked_helper_bin(
    src: &Path,
    dst: &Path,
    installed_bins: &mut Vec<String>,
    installed_hashes: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let dst_str = dst.to_string_lossy().to_string();
    let already_tracked = installed_bins.iter().any(|x| x == &dst_str);
    let pre_existed = fs::symlink_metadata(dst).is_ok();
    copy_file_atomic(src, dst, 0o755, 0, 0)?;
    if !pre_existed || already_tracked {
        push_unique(installed_bins, &dst_str);
        if let Ok(bytes) = fs::read(dst) {
            installed_hashes.insert(dst_str, sha256_hex(&bytes));
        }
    }
    Ok(())
}

fn resolve_and_install_polkit(
    cfg: &SandboxConfig,
    installed_bins: &mut Vec<String>,
    installed_hashes: &mut BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    if !cfg.enable_polkit_agent {
        return Ok(None);
    }
    let src_d = Path::new(&cfg.soberano_scripts_dir).join("soberano-polkitd");
    let src_ui = Path::new(&cfg.soberano_scripts_dir).join("soberano-polkit-rs");
    if src_d.is_file() && src_ui.is_file() {
        let dst_d = Path::new("/usr/local/bin/soberano-polkitd");
        let dst_ui = Path::new("/usr/local/bin/soberano-polkit-rs");
        install_tracked_helper_bin(&src_d, dst_d, installed_bins, installed_hashes)?;
        install_tracked_helper_bin(&src_ui, dst_ui, installed_bins, installed_hashes)?;
        println!("✓ Agente Polkit Soberano instalado em /usr/local/bin/");
        return Ok(Some("/usr/local/bin/soberano-polkitd".into()));
    }
    for candidate in [
        "/usr/local/bin/soberano-polkitd",
        "/usr/lib/hyprpolkitagent/hyprpolkitagent",
        "/usr/lib/polkit-kde-authentication-agent-1",
        "/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1",
        "/usr/lib/xfce-polkit/xfce-polkit",
    ] {
        if Path::new(candidate).is_file() {
            println!("✓ Agente Polkit do sistema selecionado: {candidate}");
            return Ok(Some(candidate.to_string()));
        }
    }
    println!("! Nenhum agente Polkit gráfico encontrado — instale hyprpolkitagent se o EAC pedir senha.");
    Ok(None)
}

fn resolve_and_install_audio(
    cfg: &SandboxConfig,
    installed_bins: &mut Vec<String>,
    installed_hashes: &mut BTreeMap<String, String>,
) -> Result<(Option<String>, Option<String>), String> {
    if !cfg.enable_audio_manager {
        return Ok((None, None));
    }
    let src_d = Path::new(&cfg.soberano_scripts_dir).join("soberano-audiod");
    let src_ui = Path::new(&cfg.soberano_scripts_dir).join("soberano-audiod-rs");
    if src_d.is_file() && src_ui.is_file() {
        let dst_d = Path::new("/usr/local/bin/soberano-audiod");
        let dst_ui = Path::new("/usr/local/bin/soberano-audiod-rs");
        install_tracked_helper_bin(&src_d, dst_d, installed_bins, installed_hashes)?;
        install_tracked_helper_bin(&src_ui, dst_ui, installed_bins, installed_hashes)?;
        println!("✓ Gestor de Áudio Soberano instalado em /usr/local/bin/ (Super+O)");
        return Ok((
            Some("/usr/local/bin/soberano-audiod daemon".into()),
            Some("/usr/local/bin/soberano-audiod-rs gui".into()),
        ));
    }
    if Path::new("/usr/local/bin/soberano-audiod").is_file()
        && Path::new("/usr/local/bin/soberano-audiod-rs").is_file()
    {
        return Ok((
            Some("/usr/local/bin/soberano-audiod daemon".into()),
            Some("/usr/local/bin/soberano-audiod-rs gui".into()),
        ));
    }
    for app in ["pavucontrol", "pwvucontrol"] {
        if Path::new(&format!("/usr/bin/{app}")).is_file() {
            println!("✓ Mixer de áudio do sistema selecionado: {app} (Super+O)");
            return Ok((None, Some(app.to_string())));
        }
    }
    Ok((None, None))
}

/// Ensures `/usr/local/bin/soberano-eac-sandbox` is installed world-executable (0755)
/// so the isolated sandbox user (which cannot read `/home/<admin>`) can invoke the
/// dedicated `--hud-keys` shortcut & quick-actions overlay via `Super+K`.
fn resolve_and_install_hud_bin(
    cfg: &SandboxConfig,
    installed_bins: &mut Vec<String>,
    installed_hashes: &mut BTreeMap<String, String>,
) -> Result<Option<String>, String> {
    let dst = Path::new("/usr/local/bin/soberano-eac-sandbox");
    let mut candidates = vec![PathBuf::from(&cfg.soberano_scripts_dir).join("soberano-eac-sandbox")];
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("soberano-eac-sandbox"));
        }
    }
    for src in candidates {
        if src.is_file() && src != dst {
            install_tracked_helper_bin(&src, dst, installed_bins, installed_hashes)?;
            println!("✓ HUD de Atalhos da sandbox instalado em /usr/local/bin/soberano-eac-sandbox (Super+K)");
            return Ok(Some("/usr/local/bin/soberano-eac-sandbox --hud-keys".into()));
        }
    }
    if dst.is_file() {
        return Ok(Some("/usr/local/bin/soberano-eac-sandbox --hud-keys".into()));
    }
    Ok(None)
}

fn read_admin_wireplumber_defaults(admin_user: &str) -> (Option<String>, Option<String>) {
    let path = PathBuf::from(format!(
        "/home/{admin_user}/.local/state/wireplumber/default-nodes"
    ));
    let Ok(raw) = fs::read_to_string(&path) else {
        return (None, None);
    };
    let mut sink = None;
    let mut source = None;
    for line in raw.lines() {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("default.configured.audio.sink=") {
            let v = val.trim();
            if !v.is_empty() && !v.starts_with("soberano.") {
                sink = Some(v.to_string());
            }
        } else if let Some(val) = line.strip_prefix("default.configured.audio.source=") {
            let v = val.trim();
            if !v.is_empty() && !v.starts_with("soberano.") {
                source = Some(v.to_string());
            }
        }
    }
    (sink, source)
}

fn verify_hyprland_config(cfg_path: &Path) {
    let tmp_rt = PathBuf::from("/tmp/soberano-eac-hypr-verify");
    let _ = fs::create_dir_all(&tmp_rt);
    let _ = set_mode(&tmp_rt, 0o700);
    let out = Command::new("/usr/bin/Hyprland")
        .args(["--verify-config", "-c", &cfg_path.to_string_lossy()])
        .env("XDG_RUNTIME_DIR", &tmp_rt)
        .output();
    let _ = fs::remove_dir_all(&tmp_rt);

    if let Ok(out) = out {
        if out.status.success() {
            println!("✓ Hyprland --verify-config aprovado sem erros");
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            println!("! Aviso do Hyprland --verify-config: {}", err.trim());
        }
    }
}

fn detect_hyprland_version_root() -> Option<(u32, u32)> {
    let out = Command::new("/usr/bin/Hyprland").arg("--version").output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    parse_hyprland_version(txt.lines().next().unwrap_or(""))
}

fn detect_target_fstype(path: &str) -> Result<String, String> {
    let out = Command::new("findmnt")
        .args(["-no", "FSTYPE", "--target", path])
        .output()
        .map_err(|e| format!("Falha ao executar findmnt: {e}"))?;
    if !out.status.success() {
        return Err(format!("findmnt falhou para '{path}'."));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase())
}

fn ensure_trusted_state_dir() -> Result<(), String> {
    let dir = Path::new(STATE_DIR);
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "Diretório de estado '{STATE_DIR}' é symlink ou não é diretório real."
                ));
            }
            if meta.uid() != 0 {
                return Err(format!(
                    "Diretório de estado '{STATE_DIR}' não pertence a root (uid={}).",
                    meta.uid()
                ));
            }
            if (meta.mode() & 0o022) != 0 {
                set_mode(dir, 0o755)?;
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Falha ao criar diretório de estado {STATE_DIR}: {e}"))?;
            chown_path(dir, 0, 0)?;
            set_mode(dir, 0o755)?;
        }
        Err(e) => return Err(format!("Falha ao verificar '{STATE_DIR}': {e}")),
    }
    Ok(())
}

/// Loads `STATE_FILE` only after verifying both `STATE_DIR` and `STATE_FILE` are
/// real non-symlink root-owned paths with no group/other write bits.
fn load_trusted_state() -> Result<Option<SavedState>, String> {
    let dir = Path::new(STATE_DIR);
    let file = Path::new(STATE_FILE);
    match fs::symlink_metadata(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Falha ao inspecionar '{STATE_FILE}': {e}")),
        Ok(fmeta) => {
            let dmeta = fs::symlink_metadata(dir)
                .map_err(|e| format!("Falha ao inspecionar '{STATE_DIR}': {e}"))?;
            if dmeta.file_type().is_symlink()
                || !dmeta.is_dir()
                || dmeta.uid() != 0
                || (dmeta.mode() & 0o022) != 0
            {
                return Err(format!(
                    "Diretório de estado '{STATE_DIR}' falhou na verificação de integridade (esperado diretório root sem escrita de grupo/outros)."
                ));
            }
            if fmeta.file_type().is_symlink()
                || !fmeta.is_file()
                || fmeta.uid() != 0
                || (fmeta.mode() & 0o022) != 0
            {
                return Err(format!(
                    "Arquivo de estado '{STATE_FILE}' falhou na verificação de integridade (esperado arquivo regular root sem escrita de grupo/outros)."
                ));
            }
        }
    }
    let raw = fs::read_to_string(file)
        .map_err(|e| format!("Falha ao ler '{STATE_FILE}': {e}"))?;
    let parsed: SavedState = toml::from_str(&raw)
        .map_err(|e| format!("Estado persistido '{STATE_FILE}' corrompido ou inválido: {e}"))?;
    Ok(Some(parsed))
}

fn persist_state(state: &SavedState) -> Result<(), String> {
    ensure_trusted_state_dir()?;
    let state_toml = toml::to_string_pretty(state)
        .map_err(|e| format!("Falha ao serializar estado: {e}"))?;
    write_atomic_root(Path::new(STATE_FILE), state_toml.as_bytes(), 0o644)
}

fn invoking_caller_username() -> Option<String> {
    if let Ok(uid_s) = env::var("PKEXEC_UID") {
        if let Ok(uid) = uid_s.trim().parse::<u32>() {
            return lookup_username_by_uid(uid);
        }
    }
    if let Ok(uid_s) = env::var("SUDO_UID") {
        if let Ok(uid) = uid_s.trim().parse::<u32>() {
            return lookup_username_by_uid(uid);
        }
    }
    None
}

fn ensure_real_dir_no_symlink(path: &Path, label: &str) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("{label} '{}' inacessível: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "{label} '{}' é um link simbólico — recusado por segurança.",
            path.display()
        ));
    }
    if !meta.is_dir() {
        return Err(format!(
            "{label} '{}' não é um diretório real.",
            path.display()
        ));
    }
    fs::canonicalize(path)
        .map_err(|e| format!("Falha ao canonicalizar {label} '{}': {e}", path.display()))
}

fn is_mountpoint(path: &Path) -> bool {
    Command::new("findmnt")
        .args(["--mountpoint", &path.to_string_lossy()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn open_and_verify_appimage(path: &Path) -> Result<File, String> {
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| format!("Não foi possível abrir AppImage '{}' (sem seguir symlinks): {e}", path.display()))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("Falha ao ler metadados de '{}': {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("'{}' não é um arquivo regular.", path.display()));
    }
    let mut hdr = [0u8; 20];
    f.read_exact(&mut hdr).map_err(|e| {
        format!(
            "Arquivo '{}' é pequeno demais para ser um AppImage ELF64 x86_64: {e}",
            path.display()
        )
    })?;
    if !is_valid_x86_64_elf_header(&hdr) {
        return Err(format!(
            "'{}' não é um executável ELF64 x86_64 válido (AppImage incompatível).",
            path.display()
        ));
    }
    f.seek(SeekFrom::Start(0))
        .map_err(|e| format!("Falha ao reposicionar descritor de '{}': {e}", path.display()))?;
    Ok(f)
}

fn set_user_password(username: &str, password: &str) -> Result<(), String> {
    let mut child = Command::new("chpasswd")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Falha ao invocar chpasswd: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        writeln!(stdin, "{username}:{password}")
            .map_err(|e| format!("Falha ao enviar senha para chpasswd: {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("Falha ao aguardar chpasswd: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "chpasswd falhou: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn lookup_uid_gid(username: &str) -> Result<(u32, u32), String> {
    let passwd = fs::read_to_string("/etc/passwd")
        .map_err(|e| format!("Falha ao ler /etc/passwd: {e}"))?;
    for line in passwd.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 4 && parts[0] == username {
            let uid = parts[2].parse::<u32>().map_err(|_| "UID inválido".to_string())?;
            let gid = parts[3].parse::<u32>().map_err(|_| "GID inválido".to_string())?;
            return Ok((uid, gid));
        }
    }
    Err(format!("Usuário '{username}' não encontrado em /etc/passwd."))
}

fn lookup_username_by_uid(uid: u32) -> Option<String> {
    let passwd = fs::read_to_string("/etc/passwd").ok()?;
    for line in passwd.lines() {
        let parts: Vec<&str> = line.split(':').collect();
        if parts.len() >= 3 && parts[2].parse::<u32>().ok() == Some(uid) {
            return Some(parts[0].to_string());
        }
    }
    None
}

fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("Falha ao aplicar chmod {:04o} em '{}': {e}", mode, path.display()))
}

fn chown_path(path: &Path, uid: u32, gid: u32) -> Result<(), String> {
    use std::ffi::CString;
    let cpath = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| "Caminho contém byte NUL".to_string())?;
    let rc = unsafe { libc::lchown(cpath.as_ptr(), uid, gid) };
    if rc != 0 {
        return Err(format!(
            "lchown falhou em '{}': {}",
            path.display(),
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

fn unique_sibling_tmp(dst: &Path) -> Result<PathBuf, String> {
    let parent = dst.parent().ok_or("Destino sem diretório-pai")?;
    let name = dst
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("Nome de arquivo destino inválido")?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(".{name}.tmp-eac-{}-{seq}", std::process::id())))
}

fn write_atomic_root(dst: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let parent = dst.parent().ok_or("Destino sem diretório-pai")?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Falha ao criar '{}': {e}", parent.display()))?;
    if let Ok(meta) = fs::symlink_metadata(dst) {
        if meta.file_type().is_symlink() {
            return Err(format!("Destino '{}' é um symlink — recusado.", dst.display()));
        }
    }
    let tmp = unique_sibling_tmp(dst)?;
    let write_res = (|| -> Result<(), String> {
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(mode)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)
            .map_err(|e| format!("Falha ao criar '{}': {e}", tmp.display()))?;
        f.write_all(data)
            .map_err(|e| format!("Falha ao gravar '{}': {e}", tmp.display()))?;
        f.sync_all().ok();
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    set_mode(&tmp, mode)?;
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Falha ao mover '{}' para '{}': {e}", tmp.display(), dst.display()));
    }
    Ok(())
}

fn write_owned_file(
    dst: &Path,
    content: &str,
    mode: u32,
    uid: u32,
    gid: u32,
) -> Result<(), String> {
    write_atomic_root(dst, content.as_bytes(), mode)?;
    chown_path(dst, uid, gid)?;
    set_mode(dst, mode)?;
    Ok(())
}

/// Streams directly from an already-validated open file descriptor (zero TOCTOU).
fn copy_fd_atomic(
    src_fd: &mut File,
    dst: &Path,
    mode: u32,
    uid: u32,
    gid: u32,
) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar '{}': {e}", parent.display()))?;
    }
    if let Ok(meta) = fs::symlink_metadata(dst) {
        if meta.file_type().is_symlink() {
            return Err(format!("Destino '{}' é um symlink — recusado.", dst.display()));
        }
    }
    let tmp = unique_sibling_tmp(dst)?;
    let copy_res = (|| -> Result<(), String> {
        let mut out = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(mode)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)
            .map_err(|e| format!("Falha ao criar '{}': {e}", tmp.display()))?;
        io::copy(src_fd, &mut out)
            .map_err(|e| format!("Falha ao gravar '{}': {e}", tmp.display()))?;
        out.sync_all().ok();
        Ok(())
    })();
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    chown_path(&tmp, uid, gid)?;
    set_mode(&tmp, mode)?;
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Falha ao finalizar '{}': {e}", dst.display()));
    }
    Ok(())
}

fn copy_file_atomic(
    src: &Path,
    dst: &Path,
    mode: u32,
    uid: u32,
    gid: u32,
) -> Result<(), String> {
    let mut src_fd = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(src)
        .map_err(|e| format!("Falha ao abrir origem '{}' (sem symlinks): {e}", src.display()))?;
    let meta = src_fd
        .metadata()
        .map_err(|e| format!("Falha ao ler metadados de '{}': {e}", src.display()))?;
    if !meta.is_file() {
        return Err(format!("Origem '{}' não é um arquivo regular.", src.display()));
    }
    copy_fd_atomic(&mut src_fd, dst, mode, uid, gid)
}

fn run_checked(cmd: &mut Command, label: &str) -> Result<(), String> {
    let out = cmd
        .output()
        .map_err(|e| format!("Falha ao executar {label}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        return Err(format!(
            "{label} falhou ({:?}): {} {}",
            out.status.code(),
            stderr.trim(),
            stdout.trim()
        ));
    }
    Ok(())
}

fn push_unique(list: &mut Vec<String>, val: &str) {
    if !list.iter().any(|x| x == val) {
        list.push(val.to_string());
    }
}
