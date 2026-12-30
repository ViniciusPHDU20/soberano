use soberano_eac_core::model::*;
use soberano_eac_core::probe::{lookup_user_home, parse_hyprland_version};
use soberano_eac_core::session_gen::*;
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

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

    // 1. Validate admin user exists
    let admin_home = lookup_user_home(&cfg.admin_user)
        .ok_or_else(|| format!("Usuário administrador '{}' não existe no sistema.", cfg.admin_user))?;

    // 2. Ensure sandbox parent exists and is on a real Linux native filesystem (never NTFS)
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
    let fstype = detect_target_fstype(&cfg.sandbox_parent)?;
    if !matches!(
        fstype.as_str(),
        "ext4" | "btrfs" | "xfs" | "f2fs" | "ext3"
    ) {
        return Err(format!(
            "A sandbox exige sistema de arquivos Linux nativo (ext4/btrfs/xfs), mas '{}' está em '{fstype}'.",
            cfg.sandbox_parent
        ));
    }

    // Validate AppImage source before mutating anything
    let appimage_dst = cfg.appimage_dest();
    if !cfg.appimage_source.is_empty() {
        verify_elf_file(Path::new(&cfg.appimage_source))?;
    } else if !appimage_dst.is_file() {
        return Err(format!(
            "Nenhum AppImage informado e '{}' ainda não existe. Selecione o EpicGamesLauncher.AppImage na aba Isolamento.",
            appimage_dst.display()
        ));
    } else {
        verify_elf_file(&appimage_dst)?;
    }

    // Load previous state if present so we preserve original pre-sandbox modes for rollback
    let prev_state = fs::read_to_string(STATE_FILE)
        .ok()
        .and_then(|s| toml::from_str::<SavedState>(&s).ok());

    let mut saved_modes: Vec<SavedPathMode> = prev_state
        .as_ref()
        .map(|s| s.saved_modes.clone())
        .unwrap_or_default();
    let mut record_mode = |path: &Path| {
        let p_str = path.to_string_lossy().to_string();
        if saved_modes.iter().any(|m| m.path == p_str) {
            return;
        }
        if let Ok(meta) = fs::metadata(path) {
            saved_modes.push(SavedPathMode {
                path: p_str,
                original_mode: meta.mode() & 0o7777,
            });
        }
    };

    fs::create_dir_all(STATE_DIR)
        .map_err(|e| format!("Falha ao criar diretório de estado {STATE_DIR}: {e}"))?;
    set_mode(Path::new(STATE_DIR), 0o755)?;

    // 3. Harden DAC permissions
    println!(":: Blindando permissões DAC da sua conta principal e dos discos selecionados...");
    let admin_home_path = Path::new(&admin_home);
    record_mode(admin_home_path);
    set_mode(admin_home_path, 0o700)?;
    println!("✓ {admin_home} travado em 0700 (invisível para {})", cfg.sandbox_user);

    record_mode(parent_path);
    set_mode(parent_path, 0o711)?;
    println!(
        "✓ {} configurado em 0711 (travessia sem listagem)",
        cfg.sandbox_parent
    );

    let mut modified_fstab = prev_state
        .as_ref()
        .map(|s| s.modified_fstab)
        .unwrap_or(false);
    let mut protected_paths = vec![admin_home.clone()];

    for target in &cfg.protected_targets {
        let t_path = Path::new(&target.path);
        if !t_path.exists() {
            println!("! Ignorando caminho ausente: {}", target.path);
            continue;
        }
        protected_paths.push(target.path.clone());
        if target.lock_ntfs_fstab {
            if harden_ntfs_mount(&target.path)? {
                modified_fstab = true;
            }
            let _ = set_mode(t_path, 0o700);
            println!(
                "✓ {} (NTFS) travado com fmask=0077,dmask=0077 (exclusivo de {})",
                target.path, cfg.admin_user
            );
        } else {
            record_mode(t_path);
            set_mode(t_path, 0o700)?;
            println!(
                "✓ {} travado em 0700 (invisível para {})",
                target.path, cfg.sandbox_user
            );
        }
    }

    // 4. Create or update isolated user (ZERO sudo/wheel/storage groups)
    let sandbox_home = cfg.sandbox_home();
    let sandbox_home_str = sandbox_home.to_string_lossy().to_string();
    fs::create_dir_all(&sandbox_home)
        .map_err(|e| format!("Falha ao criar HOME isolado '{sandbox_home_str}': {e}"))?;

    let user_existed = lookup_user_home(&cfg.sandbox_user).is_some();
    let created_user = prev_state
        .as_ref()
        .map(|s| s.created_user)
        .unwrap_or(!user_existed);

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

    // 5. Install or preserve Epic Games Launcher AppImage
    if !cfg.appimage_source.is_empty() {
        println!(":: Instalando Epic Games Launcher AppImage em {}...", appimage_dst.display());
        copy_file_atomic(Path::new(&cfg.appimage_source), &appimage_dst, 0o700, sb_uid, sb_gid)?;
        println!("✓ AppImage instalado em {}", appimage_dst.display());
    } else {
        chown_path(&appimage_dst, sb_uid, sb_gid)?;
        set_mode(&appimage_dst, 0o700)?;
        println!("✓ AppImage existente preservado em {}", appimage_dst.display());
    }

    // 6. Install optional Soberano companions into /usr/local/bin (or resolve system fallback)
    let mut installed_helper_bins = prev_state
        .as_ref()
        .map(|s| s.installed_helper_bins.clone())
        .unwrap_or_default();

    let polkit_cmd = resolve_and_install_polkit(&cfg, &mut installed_helper_bins)?;
    let (audio_daemon_cmd, audio_gui_cmd) =
        resolve_and_install_audio(&cfg, &mut installed_helper_bins)?;
    let hud_keys_cmd = resolve_and_install_hud_bin(&cfg, &mut installed_helper_bins)?;

    // 7. Generate isolated session scripts & Hyprland config
    for sub in [
        ".config/hypr",
        ".local/share",
        ".cache",
        ".local/state",
        "Games",
        "Downloads",
    ] {
        let p = sandbox_home.join(sub);
        fs::create_dir_all(&p)
            .map_err(|e| format!("Falha ao criar '{}': {e}", p.display()))?;
        chown_path(&p, sb_uid, sb_gid)?;
        set_mode(&p, 0o700)?;
    }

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
        schema_version: 1,
        admin_user: cfg.admin_user.clone(),
        sandbox_user: cfg.sandbox_user.clone(),
        sandbox_parent: cfg.sandbox_parent.clone(),
        sandbox_home: sandbox_home_str.clone(),
        created_user,
        modified_fstab,
        installed_helper_bins,
        saved_modes,
        protected_paths: protected_paths.clone(),
        metadata,
    };
    let state_toml = toml::to_string_pretty(&state)
        .map_err(|e| format!("Falha ao serializar estado: {e}"))?;
    write_atomic_root(Path::new(STATE_FILE), state_toml.as_bytes(), 0o644)?;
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

    let state = fs::read_to_string(STATE_FILE)
        .ok()
        .and_then(|s| toml::from_str::<SavedState>(&s).ok());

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

    let state = fs::read_to_string(STATE_FILE)
        .ok()
        .and_then(|s| toml::from_str::<SavedState>(&s).ok());

    let sandbox_user = user_override
        .or_else(|| state.as_ref().map(|s| s.sandbox_user.clone()))
        .ok_or("Nenhum estado de sandbox encontrado em /var/lib/soberano-eac-sandbox/state.toml. Informe --user <usuario>.")?;

    let sandbox_home = state
        .as_ref()
        .map(|s| s.sandbox_home.clone())
        .or_else(|| lookup_user_home(&sandbox_user))
        .unwrap_or_default();

    // Refuse removing root or admin user under any circumstance
    if sandbox_user == "root"
        || state
            .as_ref()
            .map(|s| s.admin_user == sandbox_user)
            .unwrap_or(false)
    {
        return Err("Recusando remover usuário administrativo ou root.".into());
    }

    println!(":: Revertendo sandbox '{}'...", sandbox_user);
    if lookup_user_home(&sandbox_user).is_some() {
        let _ = Command::new("pkill").args(["-u", &sandbox_user]).status();
        std::thread::sleep(std::time::Duration::from_millis(400));
        run_checked(Command::new("userdel").arg(&sandbox_user), "userdel")?;
        println!("✓ Usuário isolado '{}' removido", sandbox_user);
    }

    if purge_data && !sandbox_home.is_empty() {
        let p = Path::new(&sandbox_home);
        if p.is_dir() && p != Path::new("/") && !sandbox_home.starts_with("/home/") {
            fs::remove_dir_all(p)
                .map_err(|e| format!("Falha ao apagar dados em '{sandbox_home}': {e}"))?;
            println!("✓ Dados da sandbox apagados em {sandbox_home}");
        }
    } else if !sandbox_home.is_empty() {
        println!("✓ Arquivos dos jogos preservados em {sandbox_home}");
    }

    if let Some(ref st) = state {
        if st.modified_fstab && Path::new(FSTAB_BACKUP_PATH).is_file() {
            let bak = fs::read(FSTAB_BACKUP_PATH)
                .map_err(|e| format!("Falha ao ler backup do fstab: {e}"))?;
            write_atomic_root(Path::new(FSTAB_PATH), &bak, 0o644)?;
            let _ = Command::new("systemctl").arg("daemon-reload").status();
            println!("✓ /etc/fstab restaurado de {FSTAB_BACKUP_PATH}");
        }
        for saved in &st.saved_modes {
            let p = Path::new(&saved.path);
            if p.exists() {
                if let Err(e) = set_mode(p, saved.original_mode) {
                    println!("! Não foi possível restaurar modo de {}: {e}", saved.path);
                } else {
                    println!("✓ Permissão restaurada em {} ({:04o})", saved.path, saved.original_mode);
                }
            }
        }
        for bin in &st.installed_helper_bins {
            if bin.starts_with("/usr/local/bin/soberano-") && Path::new(bin).is_file() {
                let _ = fs::remove_file(bin);
                println!("✓ Binário auxiliar removido: {bin}");
            }
        }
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
        let status = Command::new("runuser")
            .args(["-u", sandbox_user, "--", "ls", "-A", &target])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Falha ao executar runuser para auditar '{target}': {e}"))?;

        if status.success() {
            all_passed = false;
            items.push(AuditItem {
                target: target.clone(),
                status: CheckStatus::Fail,
                detail: "VAZAMENTO: usuário isolado conseguiu listar este caminho!".into(),
            });
        } else {
            items.push(AuditItem {
                target,
                status: CheckStatus::Pass,
                detail: "Bloqueado (Permission denied)".into(),
            });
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
        let _ = Command::new("systemctl").arg("daemon-reload").status();
        // Try remounting cleanly; if busy, chmod 700 applies immediate protection until reboot
        if Command::new("umount").arg(mountpoint).status().map(|s| s.success()).unwrap_or(false) {
            let _ = Command::new("mount").arg(mountpoint).status();
        } else {
            println!(
                "! {mountpoint} estava em uso no umount — aplicando chmod 0700 imediato (fmask/dmask=0077 entra no próximo boot)."
            );
        }
    }
    Ok(any_changed)
}

fn resolve_and_install_polkit(
    cfg: &SandboxConfig,
    installed_bins: &mut Vec<String>,
) -> Result<Option<String>, String> {
    if !cfg.enable_polkit_agent {
        return Ok(None);
    }
    let src_d = Path::new(&cfg.soberano_scripts_dir).join("soberano-polkitd");
    let src_ui = Path::new(&cfg.soberano_scripts_dir).join("soberano-polkit-rs");
    if src_d.is_file() && src_ui.is_file() {
        let dst_d = Path::new("/usr/local/bin/soberano-polkitd");
        let dst_ui = Path::new("/usr/local/bin/soberano-polkit-rs");
        copy_file_atomic(&src_d, dst_d, 0o755, 0, 0)?;
        copy_file_atomic(&src_ui, dst_ui, 0o755, 0, 0)?;
        push_unique(installed_bins, "/usr/local/bin/soberano-polkitd");
        push_unique(installed_bins, "/usr/local/bin/soberano-polkit-rs");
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
) -> Result<(Option<String>, Option<String>), String> {
    if !cfg.enable_audio_manager {
        return Ok((None, None));
    }
    let src_d = Path::new(&cfg.soberano_scripts_dir).join("soberano-audiod");
    let src_ui = Path::new(&cfg.soberano_scripts_dir).join("soberano-audiod-rs");
    if src_d.is_file() && src_ui.is_file() {
        let dst_d = Path::new("/usr/local/bin/soberano-audiod");
        let dst_ui = Path::new("/usr/local/bin/soberano-audiod-rs");
        copy_file_atomic(&src_d, dst_d, 0o755, 0, 0)?;
        copy_file_atomic(&src_ui, dst_ui, 0o755, 0, 0)?;
        push_unique(installed_bins, "/usr/local/bin/soberano-audiod");
        push_unique(installed_bins, "/usr/local/bin/soberano-audiod-rs");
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
            copy_file_atomic(&src, dst, 0o755, 0, 0)?;
            push_unique(installed_bins, "/usr/local/bin/soberano-eac-sandbox");
            println!("✓ HUD de Atalhos da sandbox instalado em /usr/local/bin/soberano-eac-sandbox (Super+K)");
            return Ok(Some("/usr/local/bin/soberano-eac-sandbox --hud-keys".into()));
        }
    }
    if dst.is_file() {
        return Ok(Some("/usr/local/bin/soberano-eac-sandbox --hud-keys".into()));
    }
    Ok(None)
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

fn verify_elf_file(path: &Path) -> Result<(), String> {
    let mut f = File::open(path)
        .map_err(|e| format!("Não foi possível abrir AppImage '{}': {e}", path.display()))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Arquivo '{}' é pequeno demais para ser um AppImage ELF: {e}", path.display()))?;
    if !is_valid_elf_magic(&magic) {
        return Err(format!(
            "'{}' não tem cabeçalho ELF válido (não é um AppImage executável).",
            path.display()
        ));
    }
    Ok(())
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

fn write_atomic_root(dst: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let parent = dst.parent().ok_or("Destino sem diretório-pai")?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Falha ao criar '{}': {e}", parent.display()))?;
    let tmp = dst.with_extension("tmp-soberano-eac");
    {
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| format!("Falha ao criar '{}': {e}", tmp.display()))?;
        f.write_all(data)
            .map_err(|e| format!("Falha ao gravar '{}': {e}", tmp.display()))?;
        f.sync_all().ok();
    }
    set_mode(&tmp, mode)?;
    fs::rename(&tmp, dst)
        .map_err(|e| format!("Falha ao mover '{}' para '{}': {e}", tmp.display(), dst.display()))?;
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

fn copy_file_atomic(
    src: &Path,
    dst: &Path,
    mode: u32,
    uid: u32,
    gid: u32,
) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar '{}': {e}", parent.display()))?;
    }
    let tmp = dst.with_extension("tmp-soberano-eac");
    fs::copy(src, &tmp).map_err(|e| {
        format!(
            "Falha ao copiar '{}' para '{}': {e}",
            src.display(),
            tmp.display()
        )
    })?;
    chown_path(&tmp, uid, gid)?;
    set_mode(&tmp, mode)?;
    fs::rename(&tmp, dst)
        .map_err(|e| format!("Falha ao finalizar '{}': {e}", dst.display()))?;
    Ok(())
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
