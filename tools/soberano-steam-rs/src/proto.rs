//! Verified Steam CM WebSocket Protobuf wire messages and framing.
//! Every EMsg constant and protobuf field tag below is verified directly against
//! Valve's `steammessages_*.proto` and `content_manifest.proto` schemas.

use flate2::read::GzDecoder;
use prost::Message;
use std::io::Read;

pub const PROTO_MASK: u32 = 0x8000_0000;
pub const MAX_MULTI_UNZIPPED: usize = 64 * 1024 * 1024;
const MAX_MULTI_PREALLOC: usize = 1024 * 1024;

#[allow(dead_code)]
pub mod emsg {
    pub const MULTI: u32 = 1;
    pub const SERVICE_METHOD: u32 = 146;
    pub const SERVICE_METHOD_RESPONSE: u32 = 147;
    pub const SERVICE_METHOD_CALL_FROM_CLIENT: u32 = 151;
    pub const CLIENT_HEARTBEAT: u32 = 703;
    pub const CLIENT_LOG_OFF: u32 = 706;
    pub const CLIENT_CHANGE_STATUS: u32 = 716;
    pub const CLIENT_GAMES_PLAYED: u32 = 742;
    pub const CLIENT_LOGON_RESPONSE: u32 = 751;
    pub const CLIENT_LOGGED_OFF: u32 = 757;
    pub const CLIENT_PERSONA_STATE: u32 = 766;
    pub const CLIENT_FRIENDS_LIST: u32 = 767;
    pub const CLIENT_ACCOUNT_INFO: u32 = 768;
    pub const CLIENT_LICENSE_LIST: u32 = 780;
    pub const CLIENT_REQUEST_FRIEND_DATA: u32 = 815;
    pub const CLIENT_GET_DEPOT_DECRYPTION_KEY: u32 = 5438;
    pub const CLIENT_GET_DEPOT_DECRYPTION_KEY_RESPONSE: u32 = 5439;
    pub const CLIENT_LOGON: u32 = 5514;
    pub const CLIENT_REQUEST_FREE_LICENSE: u32 = 5572;
    pub const CLIENT_PICS_PRODUCT_INFO_REQUEST: u32 = 8903;
    pub const CLIENT_PICS_PRODUCT_INFO_RESPONSE: u32 = 8904;
    pub const CLIENT_PICS_ACCESS_TOKEN_REQUEST: u32 = 8905;
    pub const CLIENT_PICS_ACCESS_TOKEN_RESPONSE: u32 = 8906;
    pub const SERVICE_METHOD_CALL_FROM_CLIENT_NON_AUTHED: u32 = 9804;
    pub const CLIENT_HELLO: u32 = 9805;
}

#[allow(dead_code)]
pub mod eresult {
    pub const OK: i32 = 1;
    pub const FAIL: i32 = 2;
    pub const INVALID_PASSWORD: i32 = 5;
    pub const EXPIRED: i32 = 27;
    pub const RATE_LIMIT_EXCEEDED: i32 = 84;
    pub const ACCOUNT_LOGIN_DENIED_NEED_TWO_FACTOR: i32 = 85;
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgProtoBufHeader {
    #[prost(fixed64, optional, tag = "1")]
    pub steamid: Option<u64>,
    #[prost(int32, optional, tag = "2")]
    pub client_sessionid: Option<i32>,
    #[prost(uint32, optional, tag = "3")]
    pub routing_appid: Option<u32>,
    #[prost(fixed64, optional, tag = "10")]
    pub jobid_source: Option<u64>,
    #[prost(fixed64, optional, tag = "11")]
    pub jobid_target: Option<u64>,
    #[prost(string, optional, tag = "12")]
    pub target_job_name: Option<String>,
    #[prost(int32, optional, tag = "13")]
    pub eresult: Option<i32>,
    #[prost(string, optional, tag = "14")]
    pub error_message: Option<String>,
    #[prost(int32, optional, tag = "24")]
    pub seq_num: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgMulti {
    #[prost(uint32, optional, tag = "1")]
    pub size_unzipped: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub message_body: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientHello {
    #[prost(uint32, optional, tag = "1")]
    pub protocol_version: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientHeartBeat {
    #[prost(bool, optional, tag = "1")]
    pub send_reply: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientLogon {
    #[prost(uint32, optional, tag = "1")]
    pub protocol_version: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub cell_id: Option<u32>,
    #[prost(string, optional, tag = "6")]
    pub client_language: Option<String>,
    #[prost(uint32, optional, tag = "7")]
    pub client_os_type: Option<u32>,
    #[prost(bool, optional, tag = "8")]
    pub should_remember_password: Option<bool>,
    #[prost(uint32, optional, tag = "21")]
    pub qos_level: Option<u32>,
    #[prost(fixed64, optional, tag = "22")]
    pub client_supplied_steam_id: Option<u64>,
    #[prost(bytes = "vec", optional, tag = "30")]
    pub machine_id: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "33")]
    pub chat_mode: Option<u32>,
    #[prost(string, optional, tag = "50")]
    pub account_name: Option<String>,
    #[prost(string, optional, tag = "96")]
    pub machine_name: Option<String>,
    #[prost(bool, optional, tag = "102")]
    pub supports_rate_limit_response: Option<bool>,
    #[prost(string, optional, tag = "108")]
    pub access_token: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientLogonResponse {
    #[prost(int32, optional, tag = "1")]
    pub eresult: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub heartbeat_seconds: Option<i32>,
    #[prost(uint32, optional, tag = "7")]
    pub cell_id: Option<u32>,
    #[prost(string, optional, tag = "14")]
    pub vanity_url: Option<String>,
    #[prost(string, optional, tag = "16")]
    pub user_country: Option<String>,
    #[prost(fixed64, optional, tag = "20")]
    pub client_supplied_steamid: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientChangeStatus {
    #[prost(uint32, optional, tag = "1")]
    pub persona_state: Option<u32>,
    #[prost(string, optional, tag = "2")]
    pub player_name: Option<String>,
    #[prost(bool, optional, tag = "5")]
    pub persona_set_by_user: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientGamesPlayed {
    #[prost(message, repeated, tag = "1")]
    pub games_played: Vec<GamePlayed>,
    #[prost(uint32, optional, tag = "2")]
    pub client_os_type: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct GamePlayed {
    #[prost(fixed64, optional, tag = "2")]
    pub game_id: Option<u64>,
    #[prost(string, optional, tag = "7")]
    pub game_extra_info: Option<String>,
    #[prost(uint32, optional, tag = "9")]
    pub process_id: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientFriendsList {
    #[prost(bool, optional, tag = "1")]
    pub bincremental: Option<bool>,
    #[prost(message, repeated, tag = "2")]
    pub friends: Vec<FriendListItem>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FriendListItem {
    #[prost(fixed64, optional, tag = "1")]
    pub ulfriendid: Option<u64>,
    #[prost(uint32, optional, tag = "2")]
    pub efriendrelationship: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientRequestFriendData {
    #[prost(uint32, optional, tag = "1")]
    pub persona_state_requested: Option<u32>,
    #[prost(fixed64, repeated, packed = "false", tag = "2")]
    pub friends: Vec<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientPersonaState {
    #[prost(uint32, optional, tag = "1")]
    pub status_flags: Option<u32>,
    #[prost(message, repeated, tag = "2")]
    pub friends: Vec<PersonaFriend>,
}

#[derive(Clone, PartialEq, Message)]
pub struct PersonaFriend {
    #[prost(fixed64, optional, tag = "1")]
    pub friendid: Option<u64>,
    #[prost(uint32, optional, tag = "2")]
    pub persona_state: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub game_played_app_id: Option<u32>,
    #[prost(string, optional, tag = "15")]
    pub player_name: Option<String>,
    #[prost(bytes = "vec", optional, tag = "31")]
    pub avatar_hash: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "45")]
    pub last_logoff: Option<u32>,
    #[prost(string, optional, tag = "55")]
    pub game_name: Option<String>,
    #[prost(fixed64, optional, tag = "56")]
    pub gameid: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientLicenseList {
    #[prost(int32, optional, tag = "1")]
    pub eresult: Option<i32>,
    #[prost(message, repeated, tag = "2")]
    pub licenses: Vec<LicenseItem>,
}

#[derive(Clone, PartialEq, Message)]
pub struct LicenseItem {
    #[prost(uint32, optional, tag = "1")]
    pub package_id: Option<u32>,
    #[prost(uint64, optional, tag = "17")]
    pub access_token: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientGetDepotDecryptionKey {
    #[prost(uint32, optional, tag = "1")]
    pub depot_id: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub app_id: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientGetDepotDecryptionKeyResponse {
    #[prost(int32, optional, tag = "1")]
    pub eresult: Option<i32>,
    #[prost(uint32, optional, tag = "2")]
    pub depot_id: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub depot_encryption_key: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientPicsAccessTokenRequest {
    #[prost(uint32, repeated, packed = "false", tag = "1")]
    pub packageids: Vec<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "2")]
    pub appids: Vec<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientPicsAccessTokenResponse {
    #[prost(message, repeated, tag = "3")]
    pub app_access_tokens: Vec<AppToken>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AppToken {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(uint64, optional, tag = "2")]
    pub access_token: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientPicsProductInfoRequest {
    #[prost(message, repeated, tag = "2")]
    pub apps: Vec<PicsAppReq>,
    #[prost(bool, optional, tag = "3")]
    pub meta_data_only: Option<bool>,
    #[prost(bool, optional, tag = "7")]
    pub single_response: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct PicsAppReq {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(uint64, optional, tag = "2")]
    pub access_token: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CMsgClientPicsProductInfoResponse {
    #[prost(message, repeated, tag = "1")]
    pub apps: Vec<PicsAppResp>,
    #[prost(bool, optional, tag = "6")]
    pub response_pending: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct PicsAppResp {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub change_number: Option<u32>,
    #[prost(bool, optional, tag = "3")]
    pub missing_token: Option<bool>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub buffer: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ContentManifestPayload {
    #[prost(message, repeated, tag = "1")]
    pub mappings: Vec<FileMapping>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FileMapping {
    #[prost(string, optional, tag = "1")]
    pub filename: Option<String>,
    #[prost(uint64, optional, tag = "2")]
    pub size: Option<u64>,
    #[prost(uint32, optional, tag = "3")]
    pub flags: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub sha_content: Option<Vec<u8>>,
    #[prost(message, repeated, tag = "6")]
    pub chunks: Vec<ChunkData>,
    #[prost(string, optional, tag = "7")]
    pub linktarget: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ChunkData {
    #[prost(bytes = "vec", optional, tag = "1")]
    pub sha: Option<Vec<u8>>,
    #[prost(fixed32, optional, tag = "2")]
    pub crc: Option<u32>,
    #[prost(uint64, optional, tag = "3")]
    pub offset: Option<u64>,
    #[prost(uint32, optional, tag = "4")]
    pub cb_original: Option<u32>,
    #[prost(uint32, optional, tag = "5")]
    pub cb_compressed: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ContentManifestMetadata {
    #[prost(uint32, optional, tag = "1")]
    pub depot_id: Option<u32>,
    #[prost(uint64, optional, tag = "2")]
    pub gid_manifest: Option<u64>,
    #[prost(uint32, optional, tag = "3")]
    pub creation_time: Option<u32>,
    #[prost(bool, optional, tag = "4")]
    pub filenames_encrypted: Option<bool>,
    #[prost(uint64, optional, tag = "5")]
    pub cb_disk_original: Option<u64>,
    #[prost(uint64, optional, tag = "6")]
    pub cb_disk_compressed: Option<u64>,
    #[prost(uint32, optional, tag = "7")]
    pub unique_chunks: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationDeviceDetails {
    #[prost(string, optional, tag = "1")]
    pub device_friendly_name: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub platform_type: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub os_type: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationAllowedConfirmation {
    #[prost(int32, optional, tag = "1")]
    pub confirmation_type: Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub associated_message: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationGetPasswordRsaPublicKeyRequest {
    #[prost(string, optional, tag = "1")]
    pub account_name: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationGetPasswordRsaPublicKeyResponse {
    #[prost(string, optional, tag = "1")]
    pub publickey_mod: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub publickey_exp: Option<String>,
    #[prost(uint64, optional, tag = "3")]
    pub timestamp: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationBeginAuthSessionViaCredentialsRequest {
    #[prost(string, optional, tag = "1")]
    pub device_friendly_name: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub account_name: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub encrypted_password: Option<String>,
    #[prost(uint64, optional, tag = "4")]
    pub encryption_timestamp: Option<u64>,
    #[prost(bool, optional, tag = "5")]
    pub remember_login: Option<bool>,
    #[prost(int32, optional, tag = "6")]
    pub platform_type: Option<i32>,
    #[prost(int32, optional, tag = "7")]
    pub persistence: Option<i32>,
    #[prost(string, optional, tag = "8")]
    pub website_id: Option<String>,
    #[prost(message, optional, tag = "9")]
    pub device_details: Option<CAuthenticationDeviceDetails>,
    #[prost(string, optional, tag = "10")]
    pub guard_data: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationBeginAuthSessionViaCredentialsResponse {
    #[prost(uint64, optional, tag = "1")]
    pub client_id: Option<u64>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub request_id: Option<Vec<u8>>,
    #[prost(float, optional, tag = "3")]
    pub interval: Option<f32>,
    #[prost(message, repeated, tag = "4")]
    pub allowed_confirmations: Vec<CAuthenticationAllowedConfirmation>,
    #[prost(uint64, optional, tag = "5")]
    pub steamid: Option<u64>,
    #[prost(string, optional, tag = "8")]
    pub extended_error_message: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationBeginAuthSessionViaQrRequest {
    #[prost(string, optional, tag = "1")]
    pub device_friendly_name: Option<String>,
    #[prost(int32, optional, tag = "2")]
    pub platform_type: Option<i32>,
    #[prost(message, optional, tag = "3")]
    pub device_details: Option<CAuthenticationDeviceDetails>,
    #[prost(string, optional, tag = "4")]
    pub website_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationBeginAuthSessionViaQrResponse {
    #[prost(uint64, optional, tag = "1")]
    pub client_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub challenge_url: Option<String>,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub request_id: Option<Vec<u8>>,
    #[prost(float, optional, tag = "4")]
    pub interval: Option<f32>,
    #[prost(message, repeated, tag = "5")]
    pub allowed_confirmations: Vec<CAuthenticationAllowedConfirmation>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationUpdateAuthSessionWithSteamGuardCodeRequest {
    #[prost(uint64, optional, tag = "1")]
    pub client_id: Option<u64>,
    #[prost(fixed64, optional, tag = "2")]
    pub steamid: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub code: Option<String>,
    #[prost(int32, optional, tag = "4")]
    pub code_type: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationPollAuthSessionStatusRequest {
    #[prost(uint64, optional, tag = "1")]
    pub client_id: Option<u64>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub request_id: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CAuthenticationPollAuthSessionStatusResponse {
    #[prost(uint64, optional, tag = "1")]
    pub new_client_id: Option<u64>,
    #[prost(string, optional, tag = "2")]
    pub new_challenge_url: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub refresh_token: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub access_token: Option<String>,
    #[prost(bool, optional, tag = "5")]
    pub had_remote_interaction: Option<bool>,
    #[prost(string, optional, tag = "6")]
    pub account_name: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub new_guard_data: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CPlayerGetOwnedGamesRequest {
    #[prost(uint64, optional, tag = "1")]
    pub steamid: Option<u64>,
    #[prost(bool, optional, tag = "2")]
    pub include_appinfo: Option<bool>,
    #[prost(bool, optional, tag = "3")]
    pub include_played_free_games: Option<bool>,
    #[prost(bool, optional, tag = "5")]
    pub include_free_sub: Option<bool>,
    #[prost(bool, optional, tag = "6")]
    pub skip_unvetted_apps: Option<bool>,
    #[prost(string, optional, tag = "7")]
    pub language: Option<String>,
    #[prost(bool, optional, tag = "8")]
    pub include_extended_appinfo: Option<bool>,
    #[prost(bool, optional, tag = "9")]
    pub include_family_licenses: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CPlayerGetOwnedGamesResponse {
    #[prost(uint32, optional, tag = "1")]
    pub game_count: Option<u32>,
    #[prost(message, repeated, tag = "2")]
    pub games: Vec<OwnedGameItem>,
}

#[derive(Clone, PartialEq, Message)]
pub struct OwnedGameItem {
    #[prost(int32, optional, tag = "1")]
    pub appid: Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub name: Option<String>,
    #[prost(int32, optional, tag = "3")]
    pub playtime_2weeks: Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub playtime_forever: Option<i32>,
    #[prost(int32, optional, tag = "10")]
    pub playtime_linux_forever: Option<i32>,
    #[prost(uint32, optional, tag = "11")]
    pub rtime_last_played: Option<u32>,
    #[prost(bool, optional, tag = "14")]
    pub has_workshop: Option<bool>,
    #[prost(bool, optional, tag = "21")]
    pub family_shared: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFamilyGroupsGetFamilyGroupForUserRequest {
    #[prost(uint64, optional, tag = "1")]
    pub steamid: Option<u64>,
    #[prost(bool, optional, tag = "2")]
    pub include_family_group_response: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFamilyGroupsGetFamilyGroupForUserResponse {
    #[prost(uint64, optional, tag = "1")]
    pub family_groupid: Option<u64>,
    #[prost(bool, optional, tag = "2")]
    pub is_not_member_of_any_group: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFamilyGroupsGetSharedLibraryAppsRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub family_groupid: Option<u64>,
    #[prost(bool, optional, tag = "2")]
    pub include_own: Option<bool>,
    #[prost(bool, optional, tag = "3")]
    pub include_excluded: Option<bool>,
    #[prost(string, optional, tag = "5")]
    pub language: Option<String>,
    #[prost(uint32, optional, tag = "6")]
    pub max_apps: Option<u32>,
    #[prost(bool, optional, tag = "7")]
    pub include_non_games: Option<bool>,
    #[prost(fixed64, optional, tag = "8")]
    pub steamid: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFamilyGroupsGetSharedLibraryAppsResponse {
    #[prost(message, repeated, tag = "1")]
    pub apps: Vec<FamilySharedApp>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FamilySharedApp {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(fixed64, repeated, packed = "false", tag = "2")]
    pub owner_steamids: Vec<u64>,
    #[prost(string, optional, tag = "6")]
    pub name: Option<String>,
    #[prost(uint32, optional, tag = "12")]
    pub rt_last_played: Option<u32>,
    #[prost(uint32, optional, tag = "13")]
    pub rt_playtime: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFriendMessagesSendMessageRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub steamid: Option<u64>,
    #[prost(int32, optional, tag = "2")]
    pub chat_entry_type: Option<i32>,
    #[prost(string, optional, tag = "3")]
    pub message: Option<String>,
    #[prost(bool, optional, tag = "4")]
    pub contains_bbcode: Option<bool>,
    #[prost(bool, optional, tag = "5")]
    pub echo_to_sender: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFriendMessagesGetRecentMessagesRequest {
    #[prost(fixed64, optional, tag = "1")]
    pub steamid1: Option<u64>,
    #[prost(fixed64, optional, tag = "2")]
    pub steamid2: Option<u64>,
    #[prost(uint32, optional, tag = "3")]
    pub count: Option<u32>,
    #[prost(bool, optional, tag = "4")]
    pub most_recent_conversation: Option<bool>,
    #[prost(bool, optional, tag = "6")]
    pub bbcode_format: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CFriendMessagesGetRecentMessagesResponse {
    #[prost(message, repeated, tag = "1")]
    pub messages: Vec<FriendChatMessage>,
    #[prost(bool, optional, tag = "4")]
    pub more_available: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FriendChatMessage {
    #[prost(uint32, optional, tag = "1")]
    pub accountid: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub timestamp: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub message: Option<String>,
    #[prost(uint32, optional, tag = "4")]
    pub ordinal: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CContentServerDirectoryGetServersForSteamPipeRequest {
    #[prost(uint32, optional, tag = "1")]
    pub cell_id: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub max_servers: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CContentServerDirectoryGetServersForSteamPipeResponse {
    #[prost(message, repeated, tag = "1")]
    pub servers: Vec<CdnServerInfo>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CdnServerInfo {
    #[prost(string, optional, tag = "1")]
    pub server_type: Option<String>,
    #[prost(string, optional, tag = "8")]
    pub host: Option<String>,
    #[prost(string, optional, tag = "9")]
    pub vhost: Option<String>,
    #[prost(string, optional, tag = "12")]
    pub https_support: Option<String>,
    #[prost(float, optional, tag = "5")]
    pub weighted_load: Option<f32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CContentServerDirectoryGetManifestRequestCodeRequest {
    #[prost(uint32, optional, tag = "1")]
    pub app_id: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub depot_id: Option<u32>,
    #[prost(uint64, optional, tag = "3")]
    pub manifest_id: Option<u64>,
    #[prost(string, optional, tag = "4")]
    pub app_branch: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CContentServerDirectoryGetManifestRequestCodeResponse {
    #[prost(uint64, optional, tag = "1")]
    pub manifest_request_code: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CCloudEnumerateUserFilesRequest {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(bool, optional, tag = "2")]
    pub extended_details: Option<bool>,
    #[prost(uint32, optional, tag = "3")]
    pub count: Option<u32>,
    #[prost(uint32, optional, tag = "4")]
    pub start_index: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CCloudEnumerateUserFilesResponse {
    #[prost(message, repeated, tag = "1")]
    pub files: Vec<CCloudUserFile>,
    #[prost(uint32, optional, tag = "2")]
    pub total_files: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CCloudUserFile {
    #[prost(uint32, optional, tag = "1")]
    pub appid: Option<u32>,
    #[prost(uint64, optional, tag = "2")]
    pub ugcid: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub filename: Option<String>,
    #[prost(uint64, optional, tag = "4")]
    pub timestamp: Option<u64>,
    #[prost(uint32, optional, tag = "5")]
    pub file_size: Option<u32>,
    #[prost(string, optional, tag = "6")]
    pub url: Option<String>,
    #[prost(string, optional, tag = "10")]
    pub file_sha: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Packet {
    pub emsg: u32,
    pub header: CMsgProtoBufHeader,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn decode(data: &[u8]) -> Result<Option<Packet>, String> {
        if data.len() < 8 {
            return Err("Truncated Steam CM packet".to_string());
        }
        let raw = u32::from_le_bytes(data[0..4].try_into().unwrap());
        if raw & PROTO_MASK == 0 {
            return Ok(None);
        }
        let header_len = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        let body_start = 8usize
            .checked_add(header_len)
            .ok_or_else(|| "Steam CM header overflow".to_string())?;
        if data.len() < body_start {
            return Err("Truncated Steam CM header".to_string());
        }
        let header = CMsgProtoBufHeader::decode(&data[8..body_start])
            .map_err(|e| format!("Decode CM header failed: {e}"))?;
        Ok(Some(Packet {
            emsg: raw & !PROTO_MASK,
            header,
            body: data[body_start..].to_vec(),
        }))
    }

    pub fn encode(emsg: u32, header: &CMsgProtoBufHeader, body: &impl Message) -> Vec<u8> {
        let header_len = header.encoded_len();
        let mut out = Vec::with_capacity(8 + header_len + body.encoded_len());
        out.extend_from_slice(&(emsg | PROTO_MASK).to_le_bytes());
        out.extend_from_slice(&(header_len as u32).to_le_bytes());
        let _ = header.encode(&mut out);
        let _ = body.encode(&mut out);
        out
    }

    pub fn body<M: Message + Default>(&self) -> Result<M, String> {
        M::decode(self.body.as_slice()).map_err(|e| format!("Decode CM body failed: {e}"))
    }

    pub fn eresult(&self) -> i32 {
        self.header.eresult.unwrap_or(eresult::OK)
    }

    pub fn unpack_multi(&self) -> Result<Vec<Packet>, String> {
        let multi: CMsgMulti = self.body()?;
        let unzipped = multi.size_unzipped.unwrap_or(0) as usize;
        let mut data = multi.message_body.unwrap_or_default();
        if unzipped > 0 {
            if unzipped > MAX_MULTI_UNZIPPED {
                return Err("CMsgMulti exceeds 64 MiB safety cap".to_string());
            }
            let mut out = Vec::with_capacity(unzipped.min(MAX_MULTI_PREALLOC));
            GzDecoder::new(data.as_slice())
                .take(MAX_MULTI_UNZIPPED as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| format!("CMsgMulti gzip error: {e}"))?;
            if out.len() > MAX_MULTI_UNZIPPED {
                return Err("CMsgMulti gunzipped stream exceeds 64 MiB cap".to_string());
            }
            data = out;
        }
        let mut packets = Vec::new();
        let mut rest = data.as_slice();
        while rest.len() >= 4 {
            let len = u32::from_le_bytes(rest[0..4].try_into().unwrap()) as usize;
            let end = 4usize
                .checked_add(len)
                .ok_or_else(|| "CMsgMulti inner length overflow".to_string())?;
            let chunk = rest
                .get(4..end)
                .ok_or_else(|| "CMsgMulti truncated inner packet".to_string())?;
            if let Some(p) = Packet::decode(chunk)? {
                if p.emsg == emsg::MULTI {
                    return Err("Nested CMsgMulti rejected".to_string());
                }
                packets.push(p);
            }
            rest = &rest[end..];
        }
        Ok(packets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;

    #[test]
    fn packet_roundtrip_and_multi_gzip() {
        let hdr = CMsgProtoBufHeader {
            steamid: Some(76561198000000001),
            client_sessionid: Some(99),
            ..Default::default()
        };
        let hello = CMsgClientHello {
            protocol_version: Some(65580),
        };
        let wire = Packet::encode(emsg::CLIENT_HELLO, &hdr, &hello);
        let decoded = Packet::decode(&wire).expect("decode").expect("proto");
        assert_eq!(decoded.emsg, emsg::CLIENT_HELLO);
        assert_eq!(decoded.header.steamid, Some(76561198000000001));
        let back: CMsgClientHello = decoded.body().expect("body");
        assert_eq!(back.protocol_version, Some(65580));

        // Wrap inside gzipped CMsgMulti
        let mut inner_blob = Vec::new();
        inner_blob.extend_from_slice(&(wire.len() as u32).to_le_bytes());
        inner_blob.extend_from_slice(&wire);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&inner_blob).unwrap();
        let zipped = gz.finish().unwrap();

        let multi = CMsgMulti {
            size_unzipped: Some(inner_blob.len() as u32),
            message_body: Some(zipped),
        };
        let multi_wire = Packet::encode(emsg::MULTI, &CMsgProtoBufHeader::default(), &multi);
        let multi_pkt = Packet::decode(&multi_wire).unwrap().unwrap();
        let unpacked = multi_pkt.unpack_multi().expect("unpack");
        assert_eq!(unpacked.len(), 1);
        assert_eq!(unpacked[0].emsg, emsg::CLIENT_HELLO);
    }
}
