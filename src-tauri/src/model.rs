use serde::{Deserialize, Serialize};

fn d_true() -> bool { true }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)] pub tags: String,
    #[serde(default)] pub notes: String,
    #[serde(default = "gray")] pub notes_color: String,
    #[serde(default = "text")] pub notes_style: String,
    #[serde(default = "none")] pub main_website: String,
    #[serde(default = "windows")] pub platform: String,
    #[serde(default = "mullvad")] pub engine: String,
    #[serde(default)] pub custom_exe: String,
    #[serde(default = "direct")] pub launch_mode: String,
    #[serde(default)] pub homepage: String,
    #[serde(default)] pub proxy_id: String,
    #[serde(default = "d_true")] pub persist_cookies: bool,
    #[serde(default = "auto_s")] pub webrtc: String,
    #[serde(default)] pub dnt: bool,
    #[serde(default)] pub timezone: String,
    #[serde(default)] pub language: String,
    #[serde(default)] pub cpu: String,
    #[serde(default)] pub memory: String,
    #[serde(default = "w")] pub screen_w: i32,
    #[serde(default = "h")] pub screen_h: i32,
    #[serde(default)] pub webgl_vendor: String,
    #[serde(default)] pub webgl_renderer: String,
    #[serde(default)] pub mac: String,
    #[serde(default)] pub device_name: String,
    #[serde(default)] pub status_id: String,
    #[serde(default)] pub folder_id: String,
    #[serde(default)] pub user_agent: String,
    #[serde(default)] pub password_salt: Option<String>,
    #[serde(default)] pub password_hash: Option<String>,
    #[serde(default)] pub last_start: Option<String>,
    /// Per-profile resource limits; 0 = use the global setting (0 there = off).
    #[serde(default)] pub ram_cap_mb: i64,
    #[serde(default)] pub cpu_cap_pct: i64,
    #[serde(default)] pub net_kbps: i64,
    /// Dolphin-style fingerprint modes: "noise" | "real" | "off" (WebGPU: "real" | "off").
    #[serde(default = "noise")] pub canvas_mode: String,
    #[serde(default = "noise")] pub webgl_mode: String,
    #[serde(default = "real")] pub webgpu_mode: String,
    #[serde(default = "noise")] pub client_rects_mode: String,
    #[serde(default = "noise")] pub audio_mode: String,
    /// "mics/speakers/cameras", e.g. "2/2/1".
    #[serde(default = "media_221")] pub media_devices: String,
    /// "auto" follows the exit IP; "manual" uses latitude/longitude.
    #[serde(default = "auto_s")] pub geolocation: String,
    #[serde(default)] pub latitude: String,
    #[serde(default)] pub longitude: String,
    #[serde(default = "x86_64")] pub cpu_arch: String,
}
fn noise() -> String { "noise".into() }
fn real() -> String { "real".into() }
fn media_221() -> String { "2/2/1".into() }
fn x86_64() -> String { "x86_64".into() }
fn gray() -> String { "gray".into() }
fn text() -> String { "text".into() }
fn none() -> String { "none".into() }
fn windows() -> String { "windows".into() }
fn mullvad() -> String { "mullvad".into() }
fn direct() -> String { "direct".into() }
fn auto_s() -> String { "auto".into() }
fn w() -> i32 { 1920 }
fn h() -> i32 { 1080 }

impl Profile {
    pub fn protected(&self) -> bool { self.password_hash.is_some() }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Proxy {
    pub id: String,
    pub name: String,
    #[serde(default = "http")] pub r#type: String,
    #[serde(default)] pub host: String,
    #[serde(default)] pub port: u16,
    #[serde(default)] pub login: String,
    #[serde(default)] pub password: String,
    #[serde(default)] pub change_url: String,
    #[serde(default)] pub last_check: Option<ProxyCheck>,
}
fn http() -> String { "http".into() }
fn dark() -> String { "dark".into() }
fn off_s() -> String { "off".into() }
fn new_york() -> String { "New York".into() }
fn ny_pin() -> String { "us-nyc-wg-003".into() }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProxyCheck {
    pub ok: bool,
    #[serde(default)] pub ip: String,
    #[serde(default)] pub city: String,
    #[serde(default)] pub org: String,
    #[serde(default)] pub error: String,
    pub when: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status { pub id: String, pub name: String, #[serde(default = "gray")] pub color: String }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Folder { pub id: String, pub name: String }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuickPreset {
    pub id: String,
    pub name: String,
    #[serde(default)] pub fields: serde_json::Map<String, serde_json::Value>,
}

fn default_quick_presets() -> Vec<QuickPreset> {
    vec![QuickPreset { id: "default".into(), name: "Default".into(), fields: serde_json::Map::new() }]
}
fn default_quick_preset_id() -> String { "default".into() }

// Keys stay snake_case (the renderer contract); camelCase aliases read older settings.json files.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// Exit check toggle. Passive: it only reports; repair needs the in-repin toggles below.
    pub watchdog_check: bool,
    /// Old `watchdog_auto_repin` map onto the relay toggle.
    #[serde(alias = "watchdogAutoRepin", alias = "watchdog_auto_repin")]
    pub watchdog_auto_repin_relay: bool,
    pub watchdog_auto_repin_proxy: bool,
    #[serde(alias = "oneProfileAtATime")] pub one_profile_at_a_time: bool,
    #[serde(default = "dark")]
    pub theme: String,
    #[serde(default = "off_s", alias = "vpnProvider")]
    pub vpn_provider: String,
    #[serde(default = "new_york", alias = "watchdogExpectedCity")]
    pub watchdog_expected_city: String,
    #[serde(default = "ny_pin", alias = "watchdogPin")]
    pub watchdog_pin: String,
    #[serde(alias = "ramCapMb")] pub ram_cap_mb: i64,
    #[serde(alias = "cpuCapPct")] pub cpu_cap_pct: i64,
    #[serde(alias = "netKbps")] pub net_kbps: i64,
    /// profiles.json is written as an AES-256-GCM envelope (see vault.rs).
    #[serde(alias = "encryptProfiles")] pub encrypt_profiles: bool,
    #[serde(alias = "mcpEnabled")] pub mcp_enabled: bool,
    #[serde(default = "mcp_port", alias = "mcpPort")] pub mcp_port: u16,
    /// 64 hex chars; empty until MCP is first enabled.
    #[serde(default, alias = "mcpToken")] pub mcp_token: String,
    /// Named field sets for the header Quick button (always at least one).
    #[serde(default = "default_quick_presets", alias = "quickPresets")] pub quick_presets: Vec<QuickPreset>,
    #[serde(default = "default_quick_preset_id", alias = "quickPresetId")] pub quick_preset_id: String,
}
fn mcp_port() -> u16 { 28772 }
impl Default for Settings {
    fn default() -> Self {
        Self {
            watchdog_check: true, watchdog_auto_repin_relay: false, watchdog_auto_repin_proxy: false,
            one_profile_at_a_time: false, theme: dark(), vpn_provider: off_s(),
            watchdog_expected_city: new_york(), watchdog_pin: ny_pin(), ram_cap_mb: 0, cpu_cap_pct: 0, net_kbps: 0, encrypt_profiles: false,
            mcp_enabled: false, mcp_port: mcp_port(), mcp_token: String::new(),
            quick_presets: default_quick_presets(), quick_preset_id: default_quick_preset_id(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Notif {
    pub id: String,
    pub level: String,
    pub title: String,
    #[serde(default)] pub detail: String,
    pub ts: f64,
    #[serde(default)] pub read: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Wdog {
    pub provider: String,
    pub ip: Option<String>,
    pub city: Option<String>,
    pub healthy: bool,
    pub mismatch: bool,
    pub stale: bool,
    pub expected: String,
    pub auto_repin: bool,
    pub auto_repin_proxy: bool,
    pub check: bool,
    pub last_repin: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    #[serde(flatten)]
    pub p: Profile,
    pub running: bool,
    pub password_protected: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Template {
    pub id: String,
    pub name: String,
    #[serde(default)] pub fields: serde_json::Map<String, serde_json::Value>,
}

/// Library item (bookmarks / homepages / extensions). `kind` is implicit in the store
/// file and only filled in for the renderer.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")] pub kind: String,
    pub name: String,
    pub url: String,
    #[serde(default = "all_s")] pub main_website: String,
    #[serde(default)] pub order: i64,
}
fn all_s() -> String { "all".into() }

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TrashRec {
    pub deleted_at: f64,
    #[serde(default)] pub data_kept: bool,
    pub profile: Profile,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashView {
    pub id: String,
    pub name: String,
    pub deleted_at: f64,
    pub data_kept: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HistEvent {
    #[serde(default)] pub id: String,
    pub ts: f64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub profile_name: Option<String>,
    #[serde(default)] pub detail: String,
}

#[derive(Serialize)]
pub struct CookieBackup { pub file: String, pub bytes: u64, pub mtime: f64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveItem {
    pub dir: String,
    pub file: String,
    pub bytes: u64,
    pub mtime: f64,
    pub profile_name: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub id: String,
    pub label: String,
    pub family: String,
    pub available: bool,
    /// Ships with the app and is provisioned under the app data dir.
    pub managed: bool,
    /// Managed engine whose pinned build is already on disk.
    pub provisioned: bool,
    pub version: Option<String>,
    pub size_bytes: u64,
    /// Chromium-family only: Widevine present next to the binary.
    #[serde(default)] pub drm: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] pub path: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Relay { pub host: String, pub city: String, pub country: String }

/// Stored RDP server (rdp.json). `pw_blob` is the hex DPAPI (CurrentUser) blob of the UTF-16LE
/// password; it never leaves the backend (see `RdpView`).
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RdpServer {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default = "rdp_port")] pub port: u16,
    #[serde(default)] pub username: String,
    #[serde(default)] pub tags: String,
    #[serde(default)] pub notes: String,
    #[serde(default)] pub pw_blob: Option<String>,
    #[serde(default)] pub last_open: Option<String>,
}
pub fn rdp_port() -> u16 { 3389 }

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RdpView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub tags: String,
    pub notes: String,
    pub has_password: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub last_open: Option<String>,
}

impl From<RdpServer> for RdpView {
    fn from(s: RdpServer) -> Self {
        RdpView {
            has_password: s.pw_blob.is_some(),
            id: s.id, name: s.name, host: s.host, port: s.port, username: s.username, tags: s.tags, notes: s.notes,
            last_open: s.last_open,
        }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub dry_run: bool,
    pub proxies_created: usize,
    pub proxies_reused: usize,
    pub folders_created: usize,
}
