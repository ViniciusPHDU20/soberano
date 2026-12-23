//! Shared reactive shell state across Hyprland, system metrics, PipeWire, D-Bus,
//! custom modules, notifications, systray, and OSD.

use crate::config::BarConfig;
use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub struct WorkspaceInfo {
    pub id: i32,
    pub name: String,
    pub monitor: String,
    pub windows: i32,
    pub active: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ActiveWindowInfo {
    pub title: String,
    pub class: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioState {
    pub sink_volume: u32,
    pub sink_muted: bool,
    pub source_volume: u32,
    pub source_muted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MediaState {
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub player_bus: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkState {
    pub kind: String, // "wired" | "wifi" | "offline"
    pub ssid: String,
    pub strength: u8, // 0..100
    pub iface: String,
    pub ip: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatteryState {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomOutput {
    pub text: String,
    pub tooltip: String,
    pub class: String,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct NotificationItem {
    pub id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    pub urgency: u8, // 0=low, 1=normal, 2=critical
    pub actions: Vec<(String, String)>,
    pub created_at: Instant,
    pub timestamp_hm: String,
    pub expire_ms: u64,
    pub toast_visible: bool,
    pub read: bool,
}

#[derive(Clone, Debug)]
pub struct TrayPixmap {
    pub width: i32,
    pub height: i32,
    /// Pre-converted Cairo ARGB32 premultiplied native-endian bytes.
    pub data: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct TrayMenuEntry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    pub toggle_state: i32,
    pub children: Vec<TrayMenuEntry>,
}

#[derive(Clone, Debug)]
pub struct TrayItem {
    pub key: String, // bus_name + object_path
    pub bus_name: String,
    pub object_path: String,
    pub id: String,
    pub title: String,
    pub icon_name: String,
    pub icon_theme_path: String,
    pub pixmap: Option<TrayPixmap>,
    pub menu_path: String,
    pub item_is_menu: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct OsdState {
    pub kind: String, // "volume" | "mute" | "mic" | "brightness"
    pub label: String,
    pub percent: u32,
    pub muted: bool,
    pub expires_at: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActivePopup {
    None,
    Calendar { year: i32, month: u32 },
    Notifications,
    Media,
    Network,
    ControlCenter,
    TrayMenu {
        item_key: String,
        x: i32,
        submenu_id: Option<i32>,
    },
}

pub struct ShellState {
    pub config: BarConfig,
    pub workspaces: BTreeMap<i32, WorkspaceInfo>,
    pub active_workspace_by_monitor: BTreeMap<String, i32>,
    pub focused_workspace: i32,
    pub active_window: ActiveWindowInfo,
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub storage_percent: u8,
    pub net_down_bps: u64,
    pub net_up_bps: u64,
    pub network: NetworkState,
    pub battery: BatteryState,
    pub audio: AudioState,
    pub media: MediaState,
    pub weather_temp: String,
    pub weather_desc: String,
    pub wifi_enabled: bool,
    pub bluetooth_available: bool,
    pub bluetooth_enabled: bool,
    pub night_mode: bool,
    pub brightness_percent: u32,
    pub brightness_available: bool,
    pub cava_bars: Vec<f64>,
    pub custom: BTreeMap<String, CustomOutput>,
    pub notifications: VecDeque<NotificationItem>,
    pub next_notif_id: u32,
    pub dnd: bool,
    pub tray_items: Vec<TrayItem>,
    pub tray_menu_entries: Vec<TrayMenuEntry>,
    pub osd: Option<OsdState>,
    pub popup: ActivePopup,
    pub popup_anchor_x: i32,
    pub popup_monitor: String,
    pub hover_module: Option<String>,
    pub hover_workspace: Option<i32>,
    pub hover_tray_key: Option<String>,
    pub hover_popup_action: Option<String>,
    pub hover_tooltip: Option<(String, i32, String)>, // (text, x, monitor)
    pub revision: u64,
    pub config_dirty: bool,
}

impl ShellState {
    pub fn new(config: BarConfig) -> Self {
        let bars = vec![0.0; config.cava_bars.max(4)];
        Self {
            config,
            workspaces: BTreeMap::new(),
            active_workspace_by_monitor: BTreeMap::new(),
            focused_workspace: 1,
            active_window: ActiveWindowInfo::default(),
            cpu_percent: 0,
            ram_percent: 0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            storage_percent: 0,
            net_down_bps: 0,
            net_up_bps: 0,
            network: NetworkState {
                kind: "wired".to_string(),
                ..Default::default()
            },
            battery: BatteryState::default(),
            audio: AudioState {
                sink_volume: 50,
                ..Default::default()
            },
            media: MediaState::default(),
            weather_temp: String::new(),
            weather_desc: String::new(),
            wifi_enabled: true,
            bluetooth_available: false,
            bluetooth_enabled: false,
            night_mode: false,
            brightness_percent: 100,
            brightness_available: false,
            cava_bars: bars,
            custom: BTreeMap::new(),
            notifications: VecDeque::new(),
            next_notif_id: 1,
            dnd: false,
            tray_items: Vec::new(),
            tray_menu_entries: Vec::new(),
            osd: None,
            popup: ActivePopup::None,
            popup_anchor_x: 0,
            popup_monitor: String::new(),
            hover_module: None,
            hover_workspace: None,
            hover_tray_key: None,
            hover_popup_action: None,
            hover_tooltip: None,
            revision: 1,
            config_dirty: false,
        }
    }

    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn unread_notif_count(&self) -> usize {
        self.notifications.iter().filter(|n| !n.read).count()
    }

    pub fn active_toasts(&self) -> Vec<NotificationItem> {
        if self.dnd {
            return Vec::new();
        }
        let now = Instant::now();
        self.notifications
            .iter()
            .filter(|n| {
                n.toast_visible
                    && (n.expire_ms == 0
                        || now.saturating_duration_since(n.created_at).as_millis()
                            < n.expire_ms as u128)
            })
            .take(4)
            .cloned()
            .collect()
    }

    pub fn expire_transient(&mut self) -> bool {
        let now = Instant::now();
        let mut changed = false;
        if let Some(ref osd) = self.osd {
            if now >= osd.expires_at {
                self.osd = None;
                changed = true;
            }
        }
        for n in &mut self.notifications {
            if n.toast_visible
                && n.expire_ms > 0
                && now.saturating_duration_since(n.created_at).as_millis() >= n.expire_ms as u128
            {
                n.toast_visible = false;
                changed = true;
            }
        }
        if changed {
            self.bump();
        }
        changed
    }
}

pub fn format_bytes_rate(bps: u64) -> String {
    if bps >= 1_000_000_000 {
        format!("{:.1}G", bps as f64 / 1_000_000_000.0)
    } else if bps >= 1_000_000 {
        format!("{:.1}M", bps as f64 / 1_000_000.0)
    } else if bps >= 1_000 {
        format!("{}K", bps / 1_000)
    } else {
        format!("{}B", bps)
    }
}

pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_formatting_and_truncation() {
        assert_eq!(format_bytes_rate(512), "512B");
        assert_eq!(format_bytes_rate(48_200), "48K");
        assert_eq!(format_bytes_rate(12_500_000), "12.5M");
        assert_eq!(truncate_chars("Hello", 10), "Hello");
        assert_eq!(truncate_chars("Soberano Wayland Shell", 10), "Soberano …");
    }
}
