//! Native Steam CM WebSocket client: QR & RSA credentials auth, JWT logon,
//! heartbeats, Friends/Presence/Chat, Owned Games, PICS AppInfo, Steam Cloud & CDN RPCs.

use crate::proto::*;
use crate::vdf;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use prost::Message;
use rsa::{BigUint, Pkcs1v15Encrypt, RsaPublicKey};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::tungstenite::Message as WsMsg;

const CM_DIRECTORY_URL: &str =
    "https://api.steampowered.com/ISteamDirectory/GetCMListForConnect/v1/?cellid=0&format=json";
const FALLBACK_CMS: &[&str] = &[
    "ext1-gru1.steamserver.net:443",
    "ext1-fra2.steamserver.net:443",
    "ext2-ams1.steamserver.net:443",
];
const PROTOCOL_VERSION: u32 = 65580;
const OS_TYPE_LINUX_64: u32 = 0xFFFF_FFF6; // Steam EOSType Linux64 (-10)
const PLATFORM_STEAM_CLIENT: i32 = 1;
const PERSISTENCE_PERSISTENT: i32 = 1;

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedSteamSession {
    #[serde(default)]
    pub account_name: String,
    #[serde(default)]
    pub steam_id: u64,
    #[serde(default)]
    pub persona_name: String,
    pub refresh_token: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub guard_data: Option<String>,
}

impl std::fmt::Debug for SavedSteamSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SavedSteamSession")
            .field("account_name", &self.account_name)
            .field("steam_id", &self.steam_id)
            .field("persona_name", &self.persona_name)
            .field("refresh_token", &"[REDACTED]")
            .field("access_token", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct PendingAuth {
    pub client_id: u64,
    pub request_id: Vec<u8>,
    pub steam_id: u64,
    pub interval_secs: u64,
    pub challenge_url: Option<String>,
    pub guard_hint: String,
    pub needs_device_code: bool,
    pub needs_email_code: bool,
}

#[derive(Debug, Clone)]
pub enum PollResult {
    Waiting {
        rotated_url: Option<String>,
        phone_tapped: bool,
    },
    Authenticated(SavedSteamSession),
}

#[derive(Debug, Clone)]
pub struct FriendEntry {
    pub steam_id: u64,
    pub name: String,
    pub persona_state: u32,
    pub game_app_id: u32,
    pub game_name: String,
    pub last_logoff: u32,
}

impl FriendEntry {
    pub fn status_label(&self) -> &'static str {
        if self.game_app_id > 0 || !self.game_name.is_empty() {
            return "Em Jogo";
        }
        match self.persona_state {
            1 => "Online",
            2 => "Ocupado",
            3 => "Ausente",
            4 => "Cochilando",
            5 | 6 => "Disponível",
            _ => "Offline",
        }
    }

    pub fn sort_rank(&self) -> u8 {
        if self.game_app_id > 0 || !self.game_name.is_empty() {
            0
        } else if self.persona_state == 1 {
            1
        } else if self.persona_state > 1 {
            2
        } else {
            3
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChatLine {
    pub account_id: u32,
    pub timestamp: u32,
    pub text: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CloudFileEntry {
    pub filename: String,
    pub file_size: u32,
    pub timestamp: u64,
    pub url: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PicsAppMeta {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
    pub build_id: u32,
    pub linux_depots: Vec<(u32, u64)>,
    pub windows_depots: Vec<(u32, u64)>,
    pub linux_exec: Option<String>,
    pub windows_exec: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum CmEvent {
    Connected { server: String },
    LoggedOn { steam_id: u64, persona: String, cell_id: u32 },
    LicensesUpdated(Vec<u32>),
    FriendsUpdated(Vec<FriendEntry>),
    IncomingMessage { from_steam_id: u64, text: String },
    Disconnected(String),
}

pub fn session_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("soberano").join("steam")
}

pub fn session_path() -> PathBuf {
    session_dir().join("session.json")
}

pub fn load_saved_session() -> Option<SavedSteamSession> {
    let txt = fs::read_to_string(session_path()).ok()?;
    let mut sess: SavedSteamSession = serde_json::from_str(&txt).ok()?;
    if sess.refresh_token.trim().is_empty() {
        return None;
    }
    if sess.steam_id == 0 {
        sess.steam_id = steam_id_from_jwt(&sess.refresh_token).unwrap_or(0);
    }
    if sess.steam_id == 0 {
        return None;
    }
    if sess.account_name.trim().is_empty() {
        sess.account_name = format!("user_{}", sess.steam_id);
    }
    if sess.persona_name.trim().is_empty() {
        sess.persona_name = sess.account_name.clone();
    }
    Some(sess)
}

pub fn save_session(sess: &SavedSteamSession) -> Result<(), String> {
    let dir = session_dir();
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700);
    builder
        .create(&dir)
        .map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let target = session_path();
    let tmp = dir.join("session.json.tmp");
    let raw = serde_json::to_string_pretty(sess).map_err(|e| e.to_string())?;
    let mut f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("create session: {e}"))?;
    f.write_all(raw.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("write session: {e}"))?;
    drop(f);
    fs::rename(&tmp, &target).map_err(|e| format!("rename session: {e}"))
}

pub fn clear_saved_session() {
    let _ = fs::remove_file(session_path());
}

/// Decodes SteamID (`sub`) from a Steam JWT refresh/access token without extra JWT crates.
pub fn steam_id_from_jwt(jwt: &str) -> Option<u64> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload_b64)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload_b64))
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    v.get("sub")
        .and_then(|s| s.as_str())
        .and_then(|s| s.parse::<u64>().ok())
}

pub async fn fetch_cm_servers(http: &reqwest::Client) -> Vec<String> {
    #[derive(Deserialize)]
    struct Env {
        response: Body,
    }
    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        serverlist: Vec<Srv>,
    }
    #[derive(Deserialize)]
    struct Srv {
        endpoint: String,
        #[serde(rename = "type")]
        kind: String,
    }

    if let Ok(resp) = http.get(CM_DIRECTORY_URL).timeout(Duration::from_secs(7)).send().await {
        if let Ok(env) = resp.json::<Env>().await {
            let list: Vec<String> = env
                .response
                .serverlist
                .into_iter()
                .filter(|s| s.kind == "websockets")
                .map(|s| s.endpoint)
                .collect();
            if !list.is_empty() {
                return list;
            }
        }
    }
    FALLBACK_CMS.iter().map(|s| s.to_string()).collect()
}

pub struct CmClient {
    tx: mpsc::UnboundedSender<Vec<u8>>,
    pending_jobs: Arc<Mutex<HashMap<u64, oneshot::Sender<Packet>>>>,
    pending_emsgs: Arc<Mutex<HashMap<u32, oneshot::Sender<Packet>>>>,
    next_job: Arc<AtomicU64>,
    steam_id: Arc<AtomicU64>,
    session_id: Arc<AtomicI32>,
    cell_id: Arc<AtomicU64>,
    friends: Arc<Mutex<HashMap<u64, FriendEntry>>>,
}

impl CmClient {
    pub async fn connect(
        http: &reqwest::Client,
        events_tx: mpsc::UnboundedSender<CmEvent>,
    ) -> Result<Arc<Self>, String> {
        let servers = fetch_cm_servers(http).await;
        let mut last_err = String::from("Sem servidores CM");
        let mut connected = None;
        for srv in servers.iter().take(6) {
            let url = format!("wss://{srv}/cmsocket/");
            match tokio::time::timeout(
                Duration::from_secs(7),
                tokio_tungstenite::connect_async(&url),
            )
            .await
            {
                Ok(Ok((ws, _))) => {
                    connected = Some((srv.clone(), ws));
                    break;
                }
                Ok(Err(e)) => last_err = format!("{srv}: {e}"),
                Err(_) => last_err = format!("{srv}: timeout"),
            }
        }
        let (srv_name, ws) = connected.ok_or_else(|| format!("Falha conectando CM Steam: {last_err}"))?;
        let (mut ws_write, mut ws_read) = ws.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();

        let client = Arc::new(Self {
            tx,
            pending_jobs: Arc::new(Mutex::new(HashMap::new())),
            pending_emsgs: Arc::new(Mutex::new(HashMap::new())),
            next_job: Arc::new(AtomicU64::new(1)),
            steam_id: Arc::new(AtomicU64::new(0)),
            session_id: Arc::new(AtomicI32::new(0)),
            cell_id: Arc::new(AtomicU64::new(0)),
            friends: Arc::new(Mutex::new(HashMap::new())),
        });

        // Writer task
        tokio::spawn(async move {
            while let Some(frame) = rx.recv().await {
                if ws_write.send(WsMsg::Binary(frame.into())).await.is_err() {
                    break;
                }
            }
        });

        // Reader & dispatcher task
        let cl = Arc::clone(&client);
        let ev_tx = events_tx.clone();
        tokio::spawn(async move {
            while let Some(msg_res) = ws_read.next().await {
                match msg_res {
                    Ok(WsMsg::Binary(bytes)) => {
                        if let Ok(Some(pkt)) = Packet::decode(&bytes) {
                            let packets = if pkt.emsg == emsg::MULTI {
                                pkt.unpack_multi().unwrap_or_default()
                            } else {
                                vec![pkt]
                            };
                            for p in packets {
                                cl.handle_packet(p, &ev_tx).await;
                            }
                        }
                    }
                    Ok(WsMsg::Close(_)) => {
                        let _ = ev_tx.send(CmEvent::Disconnected("Conexão CM encerrada".into()));
                        break;
                    }
                    Err(e) => {
                        let _ = ev_tx.send(CmEvent::Disconnected(format!("Erro CM: {e}")));
                        break;
                    }
                    _ => {}
                }
            }
        });

        let _ = events_tx.send(CmEvent::Connected { server: srv_name });

        // Send ClientHello immediately
        let hello = CMsgClientHello {
            protocol_version: Some(PROTOCOL_VERSION),
        };
        client.send_raw(emsg::CLIENT_HELLO, &hello, None, None);

        Ok(client)
    }

    pub fn steam_id(&self) -> u64 {
        self.steam_id.load(Ordering::Relaxed)
    }

    pub fn cell_id(&self) -> u32 {
        self.cell_id.load(Ordering::Relaxed) as u32
    }

    fn send_raw(
        &self,
        msg_id: u32,
        body: &impl Message,
        job_id: Option<u64>,
        target_job_name: Option<String>,
    ) {
        let sid = self.steam_id.load(Ordering::Relaxed);
        let sess = self.session_id.load(Ordering::Relaxed);
        let hdr = CMsgProtoBufHeader {
            steamid: if sid > 0 { Some(sid) } else { None },
            client_sessionid: if sess != 0 { Some(sess) } else { None },
            jobid_source: job_id,
            target_job_name,
            ..Default::default()
        };
        let wire = Packet::encode(msg_id, &hdr, body);
        let _ = self.tx.send(wire);
    }

    async fn call_job(
        &self,
        msg_id: u32,
        body: &impl Message,
        target_name: Option<&str>,
    ) -> Result<Packet, String> {
        self.call_job_expecting(msg_id, None, body, target_name)
            .await
    }

    /// Sends a Steam CM protobuf request and awaits the response matched either
    /// by `jobid_target` (Service Methods) OR by `expected_resp_emsg` (legacy
    /// Client* RPCs like `ClientLogOnResponse`, which Valve returns with
    /// `jobid_target = u64::MAX / NO_JOB`).
    async fn call_job_expecting(
        &self,
        msg_id: u32,
        expected_resp_emsg: Option<u32>,
        body: &impl Message,
        target_name: Option<&str>,
    ) -> Result<Packet, String> {
        let job = self.next_job.fetch_add(1, Ordering::Relaxed);
        let (otx, orx) = oneshot::channel();
        if let Some(resp_emsg) = expected_resp_emsg {
            self.pending_emsgs.lock().await.insert(resp_emsg, otx);
        } else {
            self.pending_jobs.lock().await.insert(job, otx);
        }
        self.send_raw(msg_id, body, Some(job), target_name.map(str::to_string));
        match tokio::time::timeout(Duration::from_secs(15), orx).await {
            Ok(Ok(pkt)) => Ok(pkt),
            Ok(Err(_)) => Err("Conexão CM encerrada durante RPC".to_string()),
            Err(_) => {
                if let Some(resp_emsg) = expected_resp_emsg {
                    self.pending_emsgs.lock().await.remove(&resp_emsg);
                } else {
                    self.pending_jobs.lock().await.remove(&job);
                }
                Err(format!(
                    "Timeout aguardando resposta Steam ({})",
                    target_name.unwrap_or("job")
                ))
            }
        }
    }

    pub async fn call_service_non_authed<Req: Message, Resp: Message + Default>(
        &self,
        method: &str,
        req: &Req,
    ) -> Result<Resp, String> {
        let pkt = self
            .call_job(emsg::SERVICE_METHOD_CALL_FROM_CLIENT_NON_AUTHED, req, Some(method))
            .await?;
        let er = pkt.eresult();
        if er != eresult::OK {
            return Err(format!(
                "Steam RPC {method} falhou (EResult={er}: {})",
                pkt.header.error_message.unwrap_or_default()
            ));
        }
        pkt.body()
    }

    pub async fn call_service<Req: Message, Resp: Message + Default>(
        &self,
        method: &str,
        req: &Req,
    ) -> Result<Resp, String> {
        let pkt = self
            .call_job(emsg::SERVICE_METHOD_CALL_FROM_CLIENT, req, Some(method))
            .await?;
        let er = pkt.eresult();
        if er != eresult::OK {
            return Err(format!(
                "Steam RPC {method} falhou (EResult={er}: {})",
                pkt.header.error_message.unwrap_or_default()
            ));
        }
        pkt.body()
    }

    async fn handle_packet(&self, pkt: Packet, events_tx: &mpsc::UnboundedSender<CmEvent>) {
        if let Some(sid) = pkt.header.client_sessionid {
            if sid != 0 {
                self.session_id.store(sid, Ordering::Relaxed);
            }
        }
        if let Some(st) = pkt.header.steamid {
            if st > 0 && self.steam_id.load(Ordering::Relaxed) == 0 {
                self.steam_id.store(st, Ordering::Relaxed);
            }
        }
        if let Some(target_job) = pkt
            .header
            .jobid_target
            .filter(|&j| j != 0 && j != u64::MAX)
        {
            if let Some(tx) = self.pending_jobs.lock().await.remove(&target_job) {
                let _ = tx.send(pkt);
                return;
            }
        }
        if let Some(tx) = self.pending_emsgs.lock().await.remove(&pkt.emsg) {
            let _ = tx.send(pkt);
            return;
        }

        match pkt.emsg {
            emsg::CLIENT_LICENSE_LIST => {
                if let Ok(ll) = pkt.body::<CMsgClientLicenseList>() {
                    let pkg_ids: Vec<u32> = ll
                        .licenses
                        .into_iter()
                        .filter_map(|l| l.package_id)
                        .filter(|&id| id > 0)
                        .collect();
                    if !pkg_ids.is_empty() {
                        let _ = events_tx.send(CmEvent::LicensesUpdated(pkg_ids));
                    }
                }
            }
            emsg::CLIENT_FRIENDS_LIST => {
                if let Ok(fl) = pkt.body::<CMsgClientFriendsList>() {
                    let mut ids = Vec::new();
                    {
                        let mut map = self.friends.lock().await;
                        for f in fl.friends {
                            if f.efriendrelationship.unwrap_or(0) == 3 {
                                if let Some(fid) = f.ulfriendid {
                                    ids.push(fid);
                                    map.entry(fid).or_insert_with(|| FriendEntry {
                                        steam_id: fid,
                                        name: format!("{fid}"),
                                        persona_state: 0,
                                        game_app_id: 0,
                                        game_name: String::new(),
                                        last_logoff: 0,
                                    });
                                }
                            }
                        }
                    }
                    if !ids.is_empty() {
                        let req = CMsgClientRequestFriendData {
                            persona_state_requested: Some(1 | 2 | 16 | 64 | 256),
                            friends: ids,
                        };
                        self.send_raw(emsg::CLIENT_REQUEST_FRIEND_DATA, &req, None, None);
                    }
                }
            }
            emsg::CLIENT_PERSONA_STATE => {
                if let Ok(ps) = pkt.body::<CMsgClientPersonaState>() {
                    let mut list = Vec::new();
                    {
                        let mut map = self.friends.lock().await;
                        for f in ps.friends {
                            let Some(fid) = f.friendid else { continue };
                            if fid == self.steam_id() {
                                continue;
                            }
                            let ent = map.entry(fid).or_insert_with(|| FriendEntry {
                                steam_id: fid,
                                name: format!("{fid}"),
                                persona_state: 0,
                                game_app_id: 0,
                                game_name: String::new(),
                                last_logoff: 0,
                            });
                            if let Some(name) = f.player_name {
                                if !name.is_empty() {
                                    ent.name = name;
                                }
                            }
                            if let Some(st) = f.persona_state {
                                ent.persona_state = st;
                            }
                            if let Some(aid) = f.game_played_app_id {
                                ent.game_app_id = aid;
                            }
                            if let Some(gn) = f.game_name {
                                ent.game_name = gn;
                            }
                            if let Some(lo) = f.last_logoff {
                                ent.last_logoff = lo;
                            }
                        }
                        list.extend(map.values().cloned());
                    }
                    list.sort_by(|a, b| {
                        a.sort_rank()
                            .cmp(&b.sort_rank())
                            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    });
                    let _ = events_tx.send(CmEvent::FriendsUpdated(list));
                }
            }
            emsg::SERVICE_METHOD => {
                if pkt
                    .header
                    .target_job_name
                    .as_deref()
                    .unwrap_or("")
                    .contains("FriendMessagesClient.IncomingMessage")
                {
                    // Incoming chat notification (fields: steamid_friend=1, message=4)
                    if let Ok(msg) = pkt.body::<CFriendMessagesSendMessageRequest>() {
                        if let (Some(from), Some(txt)) = (msg.steamid, msg.message) {
                            let _ = events_tx.send(CmEvent::IncomingMessage {
                                from_steam_id: from,
                                text: txt,
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub async fn begin_qr_auth(&self) -> Result<PendingAuth, String> {
        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "Soberano-Linux".to_string());
        let resp: CAuthenticationBeginAuthSessionViaQrResponse = self
            .call_service_non_authed(
                "Authentication.BeginAuthSessionViaQR#1",
                &CAuthenticationBeginAuthSessionViaQrRequest {
                    device_friendly_name: Some(format!("Soberano Steam ({host})")),
                    platform_type: Some(PLATFORM_STEAM_CLIENT),
                    website_id: Some("Client".to_string()),
                    device_details: Some(CAuthenticationDeviceDetails {
                        device_friendly_name: Some(format!("Soberano Steam ({host})")),
                        platform_type: Some(PLATFORM_STEAM_CLIENT),
                        os_type: Some(OS_TYPE_LINUX_64 as i32),
                    }),
                },
            )
            .await?;
        Ok(PendingAuth {
            client_id: resp.client_id.unwrap_or(0),
            request_id: resp.request_id.unwrap_or_default(),
            steam_id: 0,
            interval_secs: resp.interval.unwrap_or(5.0).clamp(2.0, 10.0) as u64,
            challenge_url: resp.challenge_url,
            guard_hint: "Escaneie com o app Steam Mobile".to_string(),
            needs_device_code: false,
            needs_email_code: false,
        })
    }

    pub async fn begin_credentials_auth(
        &self,
        account_name: &str,
        password: &str,
        guard_data: Option<String>,
    ) -> Result<PendingAuth, String> {
        let rsa_resp: CAuthenticationGetPasswordRsaPublicKeyResponse = self
            .call_service_non_authed(
                "Authentication.GetPasswordRSAPublicKey#1",
                &CAuthenticationGetPasswordRsaPublicKeyRequest {
                    account_name: Some(account_name.to_string()),
                },
            )
            .await?;
        let n_hex = rsa_resp
            .publickey_mod
            .as_deref()
            .ok_or_else(|| "Steam não retornou módulo RSA".to_string())?;
        let e_hex = rsa_resp
            .publickey_exp
            .as_deref()
            .ok_or_else(|| "Steam não retornou expoente RSA".to_string())?;
        let n = BigUint::parse_bytes(n_hex.as_bytes(), 16)
            .ok_or_else(|| "Módulo RSA inválido".to_string())?;
        let e = BigUint::parse_bytes(e_hex.as_bytes(), 16)
            .ok_or_else(|| "Expoente RSA inválido".to_string())?;
        let pub_key = RsaPublicKey::new(n, e).map_err(|err| format!("RSA key: {err}"))?;
        let enc_b64 = {
            let mut rng = rand::thread_rng();
            let enc = pub_key
                .encrypt(&mut rng, Pkcs1v15Encrypt, password.as_bytes())
                .map_err(|err| format!("RSA encrypt: {err}"))?;
            base64::engine::general_purpose::STANDARD.encode(enc)
        };

        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "Soberano-Linux".to_string());
        let resp: CAuthenticationBeginAuthSessionViaCredentialsResponse = self
            .call_service_non_authed(
                "Authentication.BeginAuthSessionViaCredentials#1",
                &CAuthenticationBeginAuthSessionViaCredentialsRequest {
                    device_friendly_name: Some(format!("Soberano Steam ({host})")),
                    account_name: Some(account_name.to_string()),
                    encrypted_password: Some(enc_b64),
                    encryption_timestamp: rsa_resp.timestamp,
                    remember_login: Some(true),
                    platform_type: Some(PLATFORM_STEAM_CLIENT),
                    persistence: Some(PERSISTENCE_PERSISTENT),
                    website_id: Some("Client".to_string()),
                    device_details: Some(CAuthenticationDeviceDetails {
                        device_friendly_name: Some(format!("Soberano Steam ({host})")),
                        platform_type: Some(PLATFORM_STEAM_CLIENT),
                        os_type: Some(OS_TYPE_LINUX_64 as i32),
                    }),
                    guard_data,
                },
            )
            .await?;

        let mut needs_device = false;
        let mut needs_email = false;
        let mut hint = String::from("Aguardando confirmação Steam Guard...");
        for c in &resp.allowed_confirmations {
            match c.confirmation_type.unwrap_or(0) {
                2 => {
                    needs_email = true;
                    hint = format!(
                        "Digite o código enviado para {}",
                        c.associated_message.as_deref().unwrap_or("seu e-mail")
                    );
                }
                3 => {
                    needs_device = true;
                    hint = "Digite o código do Steam Guard Mobile ou aprove no celular".to_string();
                }
                4 => {
                    hint = "Aprove o login no aplicativo Steam Mobile".to_string();
                }
                _ => {}
            }
        }
        Ok(PendingAuth {
            client_id: resp.client_id.unwrap_or(0),
            request_id: resp.request_id.unwrap_or_default(),
            steam_id: resp.steamid.unwrap_or(0),
            interval_secs: resp.interval.unwrap_or(4.0).clamp(2.0, 10.0) as u64,
            challenge_url: None,
            guard_hint: hint,
            needs_device_code: needs_device,
            needs_email_code: needs_email,
        })
    }

    pub async fn submit_guard_code(
        &self,
        pending: &PendingAuth,
        code: &str,
        is_email: bool,
    ) -> Result<(), String> {
        let _: CMsgClientHeartBeat = self
            .call_service_non_authed(
                "Authentication.UpdateAuthSessionWithSteamGuardCode#1",
                &CAuthenticationUpdateAuthSessionWithSteamGuardCodeRequest {
                    client_id: Some(pending.client_id),
                    steamid: Some(pending.steam_id),
                    code: Some(code.trim().to_string()),
                    code_type: Some(if is_email { 2 } else { 3 }),
                },
            )
            .await
            .unwrap_or_default();
        Ok(())
    }

    pub async fn poll_auth(&self, pending: &mut PendingAuth) -> Result<PollResult, String> {
        let resp: CAuthenticationPollAuthSessionStatusResponse = self
            .call_service_non_authed(
                "Authentication.PollAuthSessionStatus#1",
                &CAuthenticationPollAuthSessionStatusRequest {
                    client_id: Some(pending.client_id),
                    request_id: Some(pending.request_id.clone()),
                },
            )
            .await?;

        if let Some(new_cid) = resp.new_client_id {
            if new_cid != 0 {
                pending.client_id = new_cid;
            }
        }
        if let Some(ref new_url) = resp.new_challenge_url {
            if !new_url.is_empty() {
                pending.challenge_url = Some(new_url.clone());
            }
        }
        if let Some(refresh) = resp.refresh_token.filter(|s| !s.is_empty()) {
            let access = resp.access_token.unwrap_or_default();
            let sid = pending
                .steam_id
                .max(steam_id_from_jwt(&refresh).unwrap_or(0));
            let acct = resp.account_name.unwrap_or_else(|| format!("user_{sid}"));
            return Ok(PollResult::Authenticated(SavedSteamSession {
                account_name: acct.clone(),
                steam_id: sid,
                persona_name: acct,
                refresh_token: refresh,
                access_token: access,
                guard_data: resp.new_guard_data.filter(|s| !s.is_empty()),
            }));
        }
        Ok(PollResult::Waiting {
            rotated_url: resp.new_challenge_url.filter(|s| !s.is_empty()),
            phone_tapped: resp.had_remote_interaction.unwrap_or(false),
        })
    }

    /// Logs onto the Steam CM session using the saved JWT `refresh_token` and spawns heartbeat loop.
    pub async fn logon(
        self: &Arc<Self>,
        sess: &SavedSteamSession,
        events_tx: &mpsc::UnboundedSender<CmEvent>,
    ) -> Result<(), String> {
        self.steam_id.store(sess.steam_id, Ordering::Relaxed);
        let req = CMsgClientLogon {
            protocol_version: Some(PROTOCOL_VERSION),
            cell_id: Some(0),
            client_language: Some("brazilian".to_string()),
            client_os_type: Some(OS_TYPE_LINUX_64),
            should_remember_password: Some(true),
            qos_level: Some(2),
            client_supplied_steam_id: Some(sess.steam_id),
            chat_mode: Some(2),
            account_name: Some(sess.account_name.clone()),
            machine_name: Some("Soberano-Linux".to_string()),
            supports_rate_limit_response: Some(true),
            access_token: Some(sess.refresh_token.clone()),
            machine_id: None,
        };
        let pkt = self
            .call_job_expecting(
                emsg::CLIENT_LOGON,
                Some(emsg::CLIENT_LOGON_RESPONSE),
                &req,
                Some("ClientLogon"),
            )
            .await?;
        let resp: CMsgClientLogonResponse = pkt.body()?;
        let er = resp.eresult.unwrap_or(eresult::FAIL);
        if er != eresult::OK {
            return Err(format!("Steam ClientLogon recusado (EResult={er})"));
        }
        let cid = resp.cell_id.unwrap_or(0);
        self.cell_id.store(cid as u64, Ordering::Relaxed);
        let hb_secs = resp.heartbeat_seconds.unwrap_or(15).clamp(5, 60) as u64;

        // Start heartbeat loop
        let tx_hb = self.tx.clone();
        let sid_hb = Arc::clone(&self.steam_id);
        let sess_hb = Arc::clone(&self.session_id);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(hb_secs));
            loop {
                ticker.tick().await;
                let hdr = CMsgProtoBufHeader {
                    steamid: Some(sid_hb.load(Ordering::Relaxed)),
                    client_sessionid: Some(sess_hb.load(Ordering::Relaxed)),
                    ..Default::default()
                };
                let wire = Packet::encode(
                    emsg::CLIENT_HEARTBEAT,
                    &hdr,
                    &CMsgClientHeartBeat { send_reply: Some(false) },
                );
                if tx_hb.send(wire).is_err() {
                    break;
                }
            }
        });

        // Mark online so Steam sends friends list & presence
        self.set_persona_state(1);

        let _ = events_tx.send(CmEvent::LoggedOn {
            steam_id: sess.steam_id,
            persona: sess.persona_name.clone(),
            cell_id: cid,
        });
        Ok(())
    }

    pub fn set_persona_state(&self, state: u32) {
        self.send_raw(
            emsg::CLIENT_CHANGE_STATUS,
            &CMsgClientChangeStatus {
                persona_state: Some(state),
                player_name: None,
                persona_set_by_user: Some(true),
            },
            None,
            None,
        );
    }

    pub fn announce_playing(&self, app_id: Option<u32>, pid: Option<u32>) {
        let games = match app_id {
            Some(id) => vec![GamePlayed {
                game_id: Some(id as u64),
                game_extra_info: None,
                process_id: pid,
            }],
            None => Vec::new(),
        };
        self.send_raw(
            emsg::CLIENT_GAMES_PLAYED,
            &CMsgClientGamesPlayed {
                games_played: games,
                client_os_type: Some(OS_TYPE_LINUX_64),
            },
            None,
            None,
        );
    }

    pub async fn fetch_owned_games(&self) -> Result<Vec<OwnedGameItem>, String> {
        let make_req = |with_info: bool| CPlayerGetOwnedGamesRequest {
            steamid: Some(self.steam_id()),
            include_appinfo: Some(with_info),
            include_played_free_games: Some(true),
            include_free_sub: Some(true),
            skip_unvetted_apps: Some(false),
            language: Some("brazilian".to_string()),
            include_extended_appinfo: Some(with_info),
            include_family_licenses: Some(true),
        };
        let req_named = make_req(true);
        let req_all = make_req(false);
        let (named_res, all_res) = tokio::join!(
            self.call_service::<_, CPlayerGetOwnedGamesResponse>(
                "Player.GetOwnedGames#1",
                &req_named,
            ),
            self.call_service::<_, CPlayerGetOwnedGamesResponse>(
                "Player.GetOwnedGames#1",
                &req_all,
            ),
        );
        let mut by_id: HashMap<i32, OwnedGameItem> = HashMap::new();
        let mut got_any = false;
        let mut last_err = None;

        match named_res {
            Ok(resp) => {
                got_any = true;
                for g in resp.games {
                    if let Some(id) = g.appid {
                        by_id.insert(id, g);
                    }
                }
            }
            Err(e) => last_err = Some(e),
        }
        match all_res {
            Ok(resp) => {
                got_any = true;
                for g in resp.games {
                    if let Some(id) = g.appid {
                        by_id.entry(id).or_insert(g);
                    }
                }
            }
            Err(e) => {
                if last_err.is_none() {
                    last_err = Some(e);
                }
            }
        }
        if !got_any {
            return Err(last_err.unwrap_or_else(|| "Falha consultando Player.GetOwnedGames#1".into()));
        }
        Ok(by_id.into_values().collect())
    }

    /// Fetches games shared by the user's Steam Family Group (returns empty if not in a family).
    pub async fn fetch_family_shared_games(&self) -> Result<Vec<(u32, String, u32, u32)>, String> {
        let fg: CFamilyGroupsGetFamilyGroupForUserResponse = self
            .call_service(
                "FamilyGroups.GetFamilyGroupForUser#1",
                &CFamilyGroupsGetFamilyGroupForUserRequest {
                    steamid: Some(self.steam_id()),
                    include_family_group_response: Some(false),
                },
            )
            .await?;
        let gid = fg.family_groupid.unwrap_or(0);
        if gid == 0 || fg.is_not_member_of_any_group.unwrap_or(false) {
            return Ok(Vec::new());
        }
        let shared: CFamilyGroupsGetSharedLibraryAppsResponse = self
            .call_service(
                "FamilyGroups.GetSharedLibraryApps#1",
                &CFamilyGroupsGetSharedLibraryAppsRequest {
                    family_groupid: Some(gid),
                    include_own: Some(false),
                    include_excluded: Some(false),
                    language: Some("brazilian".to_string()),
                    max_apps: Some(10_000),
                    include_non_games: Some(false),
                    steamid: Some(self.steam_id()),
                },
            )
            .await?;
        Ok(shared
            .apps
            .into_iter()
            .filter_map(|a| {
                let id = a.appid?;
                let name = a.name.unwrap_or_else(|| format!("App {id}"));
                let pt = a.rt_playtime.unwrap_or(0);
                let lp = a.rt_last_played.unwrap_or(0);
                Some((id, name, pt, lp))
            })
            .collect())
    }

    pub async fn fetch_chat_history(&self, friend_steam_id: u64) -> Result<Vec<ChatLine>, String> {
        let resp: CFriendMessagesGetRecentMessagesResponse = self
            .call_service(
                "FriendMessages.GetRecentMessages#1",
                &CFriendMessagesGetRecentMessagesRequest {
                    steamid1: Some(self.steam_id()),
                    steamid2: Some(friend_steam_id),
                    count: Some(40),
                    most_recent_conversation: Some(true),
                    bbcode_format: Some(false),
                },
            )
            .await?;
        Ok(resp
            .messages
            .into_iter()
            .map(|m| ChatLine {
                account_id: m.accountid.unwrap_or(0),
                timestamp: m.timestamp.unwrap_or(0),
                text: m.message.unwrap_or_default(),
            })
            .collect())
    }

    pub async fn send_chat_message(&self, friend_steam_id: u64, message: &str) -> Result<(), String> {
        let _: CMsgClientHeartBeat = self
            .call_service(
                "FriendMessages.SendMessage#1",
                &CFriendMessagesSendMessageRequest {
                    steamid: Some(friend_steam_id),
                    chat_entry_type: Some(1),
                    message: Some(message.to_string()),
                    contains_bbcode: Some(false),
                    echo_to_sender: Some(true),
                },
            )
            .await
            .unwrap_or_default();
        Ok(())
    }

    pub async fn enumerate_cloud_files(&self, app_id: u32) -> Result<Vec<CloudFileEntry>, String> {
        let resp: CCloudEnumerateUserFilesResponse = self
            .call_service(
                "Cloud.EnumerateUserFiles#1",
                &CCloudEnumerateUserFilesRequest {
                    appid: Some(app_id),
                    extended_details: Some(true),
                    count: Some(100),
                    start_index: Some(0),
                },
            )
            .await?;
        Ok(resp
            .files
            .into_iter()
            .map(|f| CloudFileEntry {
                filename: f.filename.unwrap_or_default(),
                file_size: f.file_size.unwrap_or(0),
                timestamp: f.timestamp.unwrap_or(0),
                url: f.url.unwrap_or_default(),
            })
            .collect())
    }

    pub async fn fetch_cdn_hosts(&self) -> Result<Vec<String>, String> {
        let resp: CContentServerDirectoryGetServersForSteamPipeResponse = self
            .call_service(
                "ContentServerDirectory.GetServersForSteamPipe#1",
                &CContentServerDirectoryGetServersForSteamPipeRequest {
                    cell_id: Some(self.cell_id()),
                    max_servers: Some(16),
                },
            )
            .await?;
        let mut servers: Vec<_> = resp
            .servers
            .into_iter()
            .filter(|s| {
                matches!(
                    s.server_type.as_deref(),
                    Some("SteamCache") | Some("CDN") | Some("OpenCache")
                )
            })
            .collect();
        servers.sort_by(|a, b| {
            a.weighted_load
                .unwrap_or(99.0)
                .total_cmp(&b.weighted_load.unwrap_or(99.0))
        });
        let hosts: Vec<String> = servers
            .into_iter()
            .filter_map(|s| s.vhost.or(s.host))
            .filter(|h| !h.is_empty())
            .collect();
        if hosts.is_empty() {
            Ok(vec!["fastly.cdn.steampipe.steamcontent.com".to_string()])
        } else {
            Ok(hosts)
        }
    }

    pub async fn fetch_depot_key(&self, app_id: u32, depot_id: u32) -> Result<Vec<u8>, String> {
        let pkt = self
            .call_job_expecting(
                emsg::CLIENT_GET_DEPOT_DECRYPTION_KEY,
                Some(emsg::CLIENT_GET_DEPOT_DECRYPTION_KEY_RESPONSE),
                &CMsgClientGetDepotDecryptionKey {
                    depot_id: Some(depot_id),
                    app_id: Some(app_id),
                },
                Some("ClientGetDepotDecryptionKey"),
            )
            .await?;
        let resp: CMsgClientGetDepotDecryptionKeyResponse = pkt.body()?;
        if resp.eresult.unwrap_or(eresult::FAIL) != eresult::OK {
            return Err(format!(
                "Chave do depot {depot_id} negada (EResult={})",
                resp.eresult.unwrap_or(0)
            ));
        }
        resp.depot_encryption_key
            .filter(|k| k.len() == 32)
            .ok_or_else(|| format!("Chave do depot {depot_id} vazia ou inválida"))
    }

    pub async fn fetch_manifest_code(
        &self,
        app_id: u32,
        depot_id: u32,
        manifest_id: u64,
    ) -> Result<u64, String> {
        let resp: CContentServerDirectoryGetManifestRequestCodeResponse = self
            .call_service(
                "ContentServerDirectory.GetManifestRequestCode#1",
                &CContentServerDirectoryGetManifestRequestCodeRequest {
                    app_id: Some(app_id),
                    depot_id: Some(depot_id),
                    manifest_id: Some(manifest_id),
                    app_branch: Some("public".to_string()),
                },
            )
            .await?;
        Ok(resp.manifest_request_code.unwrap_or(0))
    }

    /// Queries Valve PICS for app depots, public branch buildid, installdir, and executables.
    pub async fn fetch_pics_app_meta(&self, app_id: u32) -> Result<PicsAppMeta, String> {
        let tok_pkt = self
            .call_job_expecting(
                emsg::CLIENT_PICS_ACCESS_TOKEN_REQUEST,
                Some(emsg::CLIENT_PICS_ACCESS_TOKEN_RESPONSE),
                &CMsgClientPicsAccessTokenRequest {
                    packageids: Vec::new(),
                    appids: vec![app_id],
                },
                Some("ClientPICSAccessToken"),
            )
            .await?;
        let tok_resp: CMsgClientPicsAccessTokenResponse = tok_pkt.body()?;
        let access_token = tok_resp
            .app_access_tokens
            .into_iter()
            .find(|t| t.appid == Some(app_id))
            .and_then(|t| t.access_token)
            .unwrap_or(0);

        let pkt = self
            .call_job_expecting(
                emsg::CLIENT_PICS_PRODUCT_INFO_REQUEST,
                Some(emsg::CLIENT_PICS_PRODUCT_INFO_RESPONSE),
                &CMsgClientPicsProductInfoRequest {
                    apps: vec![PicsAppReq {
                        appid: Some(app_id),
                        access_token: if access_token > 0 { Some(access_token) } else { None },
                    }],
                    meta_data_only: Some(false),
                    single_response: Some(true),
                },
                Some("ClientPICSProductInfo"),
            )
            .await?;
        let resp: CMsgClientPicsProductInfoResponse = pkt.body()?;
        let app = resp
            .apps
            .into_iter()
            .find(|a| a.appid == Some(app_id))
            .ok_or_else(|| format!("PICS não retornou metadados do AppID {app_id}"))?;
        let raw_bytes = app.buffer.as_deref().unwrap_or(&[]);
        let nul_trimmed = raw_bytes
            .iter()
            .position(|&b| b == 0)
            .map(|end| &raw_bytes[..end])
            .unwrap_or(raw_bytes);
        let raw_vdf = String::from_utf8_lossy(nul_trimmed);
        let doc = vdf::parse(&raw_vdf)?;
        let root = doc.get_obj("appinfo").unwrap_or(&doc);
        let common = root.get_obj("common");
        let config = root.get_obj("config");
        let depots = root.get_obj("depots");

        let name = common
            .and_then(|c| c.get_str("name"))
            .unwrap_or("Steam Game")
            .to_string();
        let install_dir = config
            .and_then(|c| c.get_str("installdir"))
            .unwrap_or(&name)
            .to_string();
        let build_id = depots
            .and_then(|d| d.get_obj("branches"))
            .and_then(|b| b.get_obj("public"))
            .and_then(|p| p.get_u32("buildid"))
            .unwrap_or(0);

        let mut linux_depots = Vec::new();
        let mut windows_depots = Vec::new();
        let mut has_explicit_linux_depot = false;
        if let Some(d_obj) = depots {
            for (k, v) in &d_obj.entries {
                let Ok(dep_id) = k.parse::<u32>() else { continue };
                let Some(dep_o) = v.as_obj() else { continue };
                // Skip optional DLC / shared redistributable depots so unowned DLC keys never abort base game install
                if dep_o.get_str("dlcappid").is_some() || dep_o.get_str("depotfromapp").is_some() {
                    continue;
                }
                let Some(gid) = dep_o
                    .get_obj("manifests")
                    .and_then(|m| m.get_obj("public"))
                    .and_then(|p| p.get_u64("gid"))
                    .or_else(|| dep_o.get_obj("manifests").and_then(|m| m.get_u64("public")))
                else {
                    continue;
                };
                let oslist = dep_o
                    .get_obj("config")
                    .and_then(|c| c.get_str("oslist"))
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if oslist.contains("linux") {
                    has_explicit_linux_depot = true;
                }
                if oslist.is_empty() || oslist.contains("linux") {
                    linux_depots.push((dep_id, gid));
                }
                if oslist.is_empty() || oslist.contains("windows") {
                    windows_depots.push((dep_id, gid));
                }
            }
        }
        // If no depot explicitly declares Linux support, clear linux_depots so Windows/Proton
        // games with shared (oslist="") + Windows (oslist="windows") depots always install the .exe too!
        if !has_explicit_linux_depot && !windows_depots.is_empty() {
            linux_depots.clear();
        }

        let mut linux_exec = None;
        let mut windows_exec = None;
        if let Some(launch) = config.and_then(|c| c.get_obj("launch")) {
            for (_, v) in &launch.entries {
                let Some(lo) = v.as_obj() else { continue };
                let Some(exe) = lo.get_str("executable") else { continue };
                let os = lo
                    .get_obj("config")
                    .and_then(|c| c.get_str("oslist"))
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if (os.is_empty() || os.contains("linux")) && linux_exec.is_none() {
                    linux_exec = Some(exe.replace('\\', "/"));
                }
                if (os.is_empty() || os.contains("windows")) && windows_exec.is_none() {
                    windows_exec = Some(exe.replace('\\', "/"));
                }
            }
        }

        Ok(PicsAppMeta {
            app_id,
            name,
            install_dir,
            build_id,
            linux_depots,
            windows_depots,
            linux_exec,
            windows_exec,
        })
    }
}

pub fn format_unix_short(ts: u32) -> String {
    if ts == 0 {
        return "--:--".to_string();
    }
    let dt = glib::DateTime::from_unix_local(ts as i64);
    dt.ok()
        .and_then(|d| d.format("%d/%m %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| ts.to_string())
}

pub fn ensure_cache_dir(sub: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let dir = base.join("soberano").join("steam").join(sub);
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn read_self_rss_mb() -> f64 {
    // Prefer exact PSS from /proc/self/smaps_rollup (matches Soberano ecosystem telemetry)
    if let Ok(txt) = fs::read_to_string("/proc/self/smaps_rollup") {
        let pss_kb: u64 = txt
            .lines()
            .filter_map(|l| l.strip_prefix("Pss:"))
            .filter_map(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .sum();
        if pss_kb > 0 {
            return pss_kb as f64 / 1024.0;
        }
    }
    let Ok(txt) = fs::read_to_string("/proc/self/statm") else {
        return 0.0;
    };
    let rss_pages = txt
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let page_sz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as f64;
    (rss_pages as f64 * page_sz) / (1024.0 * 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_steam_id_from_jwt_payload() {
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(br#"{"alg":"EdDSA"}"#);
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(br#"{"iss":"steam","sub":"76561198000000042"}"#);
        let jwt = format!("{header}.{payload}.sig");
        assert_eq!(steam_id_from_jwt(&jwt), Some(76561198000000042));
    }
}
