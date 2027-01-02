use crate::engines;
use crate::import;
use crate::library;
use crate::link;
use crate::model::*;
use crate::prefs;
use crate::rdp;
use crate::resources;
use crate::vault;
use crate::vpn;
use crate::store::{copy_dir, dir_size, file_stamp, mtime_secs, read_json, replace_json_batch, rm_staged, stage_out, write_json, Dirs};
use crate::validate::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct RunTrack {
    pub pids: HashSet<u32>,
}

pub struct AppState {
    pub dirs: Dirs,
    /// Tauri resource dir (bundled offline engine packs live under `engines/`).
    pub resources: PathBuf,
    pub lock: Mutex<()>,
    /// Reject background work started before the last reset. Read and update under the store lock.
    reset_epoch: AtomicU64,
    /// profile id -> root + descendant browser PIDs (never a shell wrapper)
    pub running: Mutex<HashMap<String, RunTrack>>,
    pub starting: Mutex<HashMap<String, Instant>>,
    /// profile id -> long operation (export / import / duplicate); start/delete refuse meanwhile
    pub busy: Mutex<HashMap<String, &'static str>>,
    pub hist_lock: Mutex<()>,
    pub notifs: Mutex<Vec<Notif>>,
    pub settings: Mutex<Settings>,
    pub watchdog: Mutex<Wdog>,
    pub last_repin: Mutex<Instant>,
    pub relays: Mutex<Option<(Instant, Vec<Relay>)>>,
    /// profile id -> resource monitor counters (reset on start / stop)
    pub res: Mutex<HashMap<String, resources::Track>>,
    pub mcp: Mutex<crate::mcp::McpRuntime>,
    /// Serializes link imports (dialog and MCP) so id/name reservation stays atomic.
    pub link_lock: Mutex<()>,
}

/// `Instant` this far in the past, without panicking when the machine booted more recently.
fn ago(secs: u64) -> Instant {
    let now = Instant::now();
    now.checked_sub(Duration::from_secs(secs)).unwrap_or(now)
}

impl AppState {
    pub fn new(root: std::path::PathBuf) -> Self {
        Self {
            dirs: Dirs { root },
            resources: PathBuf::new(),
            lock: Mutex::new(()),
            reset_epoch: AtomicU64::new(0),
            running: Mutex::new(HashMap::new()),
            starting: Mutex::new(HashMap::new()),
            busy: Mutex::new(HashMap::new()),
            hist_lock: Mutex::new(()),
            notifs: Mutex::new(Vec::new()),
            settings: Mutex::new(Settings::default()),
            watchdog: Mutex::new(fresh_watchdog(&Settings::default())),
            last_repin: Mutex::new(ago(600)),
            relays: Mutex::new(None),
            res: Mutex::new(HashMap::new()),
            mcp: Mutex::new(crate::mcp::McpRuntime::default()),
            link_lock: Mutex::new(()),
        }
    }
    pub fn g(&self) -> MutexGuard<'_, ()> { self.lock.lock().unwrap() }
}

fn fresh_watchdog(settings: &Settings) -> Wdog {
    Wdog {
        provider: settings.vpn_provider.clone(), expected: settings.watchdog_expected_city.clone(),
        auto_repin: settings.watchdog_auto_repin_relay, auto_repin_proxy: settings.watchdog_auto_repin_proxy,
        check: settings.watchdog_check, ..Default::default()
    }
}

/// Best effort, for read-only lookups (empty when the store cannot be read). Anything that
/// writes the store back must use `load_profiles`, so an undecryptable store is never replaced.
fn profiles(state: &AppState) -> Vec<Profile> { load_profiles(state).unwrap_or_default() }
fn load_profiles(state: &AppState) -> Result<Vec<Profile>, String> {
    let mut list: Vec<Profile> = vault::load(&state.dirs.profiles(), false)?;
    let mut changed = false;
    for profile in &mut list {
        if profile.engine == "edge" { profile.engine = "chrome".into(); changed = true; }
    }
    if changed {
        let encrypt = state.settings.lock().unwrap().encrypt_profiles;
        let _ = vault::save(&state.dirs.profiles(), &list, encrypt);
    }
    Ok(list)
}
fn save_profiles(state: &AppState, list: &[Profile]) -> Result<(), String> {
    let encrypt = state.settings.lock().unwrap().encrypt_profiles;
    vault::save(&state.dirs.profiles(), &list, encrypt)
}
fn proxies(state: &AppState) -> Vec<Proxy> { read_json(&state.dirs.proxies()) }

fn is_running(state: &AppState, id: &str) -> bool {
    // Cheap path only: tracked PIDs are probed with OpenProcess, never with a process scan.
    // (A list call must never spawn one PowerShell query per profile.)
    if state.starting.lock().unwrap().get(id).is_some() { return true; }
    let mut running = state.running.lock().unwrap();
    if let Some(track) = running.get_mut(id) {
        track.pids.retain(|pid| engines::pid_alive(*pid));
        if !track.pids.is_empty() { return true; }
        running.remove(id);
    }
    false
}

/// Authoritative liveness including a process-tree scan (stop / stop-all / monitors).
fn is_running_deep(state: &AppState, id: &str) -> bool {
    if is_running(state, id) { return true; }
    let p = profiles(state).into_iter().find(|p| p.id == id);
    if let Some(p) = p {
        return !engines::pids_for(&state.dirs.profiledata().join(id), &proc_name(&p)).is_empty();
    }
    false
}

fn proc_name(p: &Profile) -> String { engines::proc_name(&p.engine, &p.custom_exe) }

fn view(state: &AppState, mut p: Profile) -> ProfileView {
    let running = is_running(state, &p.id);
    let protected = p.protected();
    p.password_hash = None;
    p.password_salt = None;
    ProfileView { p, running, password_protected: protected }
}

fn notify(app: &AppHandle, level: &str, title: &str, detail: &str) {
    let state = app.state::<AppState>();
    let mut list = state.notifs.lock().unwrap();
    list.push(Notif {
        id: uuid::Uuid::new_v4().to_string()[..10].to_string(),
        level: level.into(), title: title.chars().take(160).collect(), detail: detail.chars().take(800).collect(),
        ts: now(), read: false,
    });
    if list.len() > NOTIFY_CAP { let n = list.len() - NOTIFY_CAP; list.drain(..n); }
    let _ = write_json(&state.dirs.notifications(), &*list);
    toast(app, if level == "error" { "err" } else { "" }, title);
}

fn toast(app: &AppHandle, kind: &str, text: &str) {
    let _ = app.emit("toast", serde_json::json!({"kind": kind, "text": text}));
}

pub const NOTIFY_CAP: usize = 50;
const HISTORY_CAP: usize = 2000;
const TRASH_TTL_S: f64 = 30.0 * 86400.0;
const ARCHIVE_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const ARCHIVE_MAX_ENTRIES: usize = 100_000;
const ARCHIVE_META_MAX: u64 = 256 * 1024;
const ARCHIVE_SKIP_DIRS: [&str; 5] = ["cache2", "startupCache", "shader-cache", "crashes", "minidumps"];
const ARCHIVE_SKIP_FILES: [&str; 3] = ["parent.lock", "lock", ".parentlock"];
const ARCHIVE_DROP: [&str; 5] = ["id", "passwordHash", "passwordSalt", "running", "lastStart"];
const IMPORT_KEYS: [&str; 41] = [
    "name", "tags", "notes", "homepage", "engine", "customExe", "launchMode", "proxyId", "userAgent", "timezone",
    "language", "platform", "cpu", "memory", "mac", "deviceName", "webglVendor", "webglRenderer",
    "screenW", "screenH", "webrtc", "dnt", "persistCookies", "notesColor", "notesStyle", "mainWebsite",
    "statusId", "folderId", "ramCapMb", "cpuCapPct", "netKbps",
    "canvasMode", "webglMode", "webgpuMode", "clientRectsMode", "audioMode", "mediaDevices",
    "geolocation", "latitude", "longitude", "cpuArch",
];
/// Quick presets hold profile fields only; the name stays auto-generated.
pub const PRESET_FIELDS: [&str; 40] = [
    "tags", "notes", "homepage", "engine", "customExe", "launchMode", "proxyId", "userAgent", "timezone",
    "language", "platform", "cpu", "memory", "mac", "deviceName", "webglVendor", "webglRenderer",
    "screenW", "screenH", "webrtc", "dnt", "persistCookies", "notesColor", "notesStyle", "mainWebsite",
    "statusId", "folderId", "ramCapMb", "cpuCapPct", "netKbps",
    "canvasMode", "webglMode", "webgpuMode", "clientRectsMode", "audioMode", "mediaDevices",
    "geolocation", "latitude", "longitude", "cpuArch",
];
const RELAY_TTL: Duration = Duration::from_secs(600);

/// Append one activity event (capped, atomic). Never fails: history must not break actions.
fn hist(state: &AppState, kind: &str, prof: Option<&Profile>, detail: &str) {
    let _h = state.hist_lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<HistEvent> = read_list(&state.dirs.history());
    items.push(history_event(kind, prof, detail));
    if items.len() > HISTORY_CAP { let n = items.len() - HISTORY_CAP; items.drain(..n); }
    let _ = write_json(&state.dirs.history(), &items);
}

fn history_event(kind: &str, prof: Option<&Profile>, detail: &str) -> HistEvent {
    HistEvent {
        id: uuid::Uuid::new_v4().simple().to_string()[..10].to_string(),
        ts: now(),
        kind: kind.into(),
        profile_id: prof.map(|p| p.id.clone()),
        profile_name: prof.map(|p| p.name.chars().take(60).collect()),
        detail: detail.chars().take(300).collect(),
    }
}

/// Tolerant list load: entries that do not parse are skipped instead of dropping the file.
fn read_list<T: serde::de::DeserializeOwned>(path: &Path) -> Vec<T> {
    let raw: Vec<Value> = read_json(path);
    raw.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

fn new_id() -> String { uuid::Uuid::new_v4().to_string()[..8].to_string() }
fn hex4() -> String { uuid::Uuid::new_v4().simple().to_string()[..4].to_string() }

fn find_profile(state: &AppState, id: &str) -> Result<Profile, String> {
    if !valid_id(id) { return Err("bad profile id".into()); }
    load_profiles(state)?.into_iter().find(|p| p.id == id).ok_or_else(|| "profile not found".to_string())
}

/// Running / starting / busy interlock. Call with the `_g` lock held.
fn interlock(state: &AppState, id: &str) -> Result<(), String> {
    if let Some(op) = state.busy.lock().unwrap().get(id) { return Err(format!("profile is busy ({op})")); }
    if is_running(state, id) { return Err("profile is running — stop it first".into()); }
    Ok(())
}

struct Busy<'a> { state: &'a AppState, id: String }
impl Drop for Busy<'_> {
    fn drop(&mut self) { self.state.busy.lock().unwrap().remove(&self.id); }
}

/// Reserve a stopped profile for a long operation; released when the guard drops.
fn reserve<'a>(state: &'a AppState, id: &str, op: &'static str) -> Result<Busy<'a>, String> {
    let _g = state.g();
    interlock(state, id)?;
    state.busy.lock().unwrap().insert(id.to_string(), op);
    Ok(Busy { state, id: id.to_string() })
}

/// Blank proxy/status/folder refs that no longer exist; returns the cleared keys.
fn clear_dangling(state: &AppState, p: &mut Profile) -> Vec<&'static str> {
    let mut cleared = Vec::new();
    if !p.proxy_id.is_empty() && !proxies(state).iter().any(|x| x.id == p.proxy_id) { p.proxy_id.clear(); cleared.push("proxyId"); }
    let statuses: Vec<Status> = read_json(&state.dirs.statuses());
    if !p.status_id.is_empty() && !statuses.iter().any(|x| x.id == p.status_id) { p.status_id.clear(); cleared.push("statusId"); }
    let folders: Vec<Folder> = read_json(&state.dirs.folders());
    if !p.folder_id.is_empty() && !folders.iter().any(|x| x.id == p.folder_id) { p.folder_id.clear(); cleared.push("folderId"); }
    cleared
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64() }

fn hash_pw(salt: &str, pw: &str) -> String {
    let mut h = Sha256::new();
    h.update(salt.as_bytes());
    h.update(pw.as_bytes());
    hex::encode(h.finalize())
}

fn pw_ok(p: &Profile, given: Option<&str>) -> bool {
    match &p.password_hash {
        None => true,
        Some(stored) => match given {
            Some(g) if !g.is_empty() => {
                let salt = p.password_salt.clone().unwrap_or_default();
                hash_pw(&salt, g) == *stored
            }
            _ => false,
        },
    }
}

fn log_tail(state: &AppState, id: &str) -> String {
    fs::read_to_string(state.dirs.logs().join(format!("{id}.log")))
        .map(|s| s.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ").chars().take(300).collect())
        .unwrap_or_default()
}

fn apply_patch(p: &mut Profile, data: &Value) -> Result<(), String> {
    if let Some(v) = data.get("name").and_then(|v| v.as_str()) { p.name = trim_name(v)?; }
    for (key, field) in [
        ("tags", &mut p.tags), ("notes", &mut p.notes), ("notesColor", &mut p.notes_color),
        ("notesStyle", &mut p.notes_style),
        ("timezone", &mut p.timezone), ("language", &mut p.language), ("cpu", &mut p.cpu),
        ("memory", &mut p.memory), ("webglVendor", &mut p.webgl_vendor),
        ("webglRenderer", &mut p.webgl_renderer), ("mac", &mut p.mac),
        ("deviceName", &mut p.device_name), ("userAgent", &mut p.user_agent),
    ] {
        if let Some(v) = data.get(key) { *field = v.as_str().unwrap_or("").chars().take(400).collect(); }
    }
    if let Some(v) = data.get("mainWebsite").and_then(|v| v.as_str()) {
        let v = if v.is_empty() { "none" } else { v };
        if !main_website_ok(v) { return Err(MAIN_WEBSITE_ERR.into()); }
        p.main_website = v.into();
    }
    if let Some(v) = data.get("homepage").and_then(|v| v.as_str()) {
        if !valid_url(v) { return Err("homepage must be an http(s) URL".into()); }
        p.homepage = v.into();
    }
    let engine_touched = data.get("engine").is_some() || data.get("customExe").is_some();
    if let Some(v) = data.get("engine").and_then(|v| v.as_str()) {
        let v = if v == "edge" { "chrome" } else { v };
        if !engine_ok(v) { return Err("unknown engine".into()); }
        p.engine = v.into();
    }
    if let Some(v) = data.get("customExe") { p.custom_exe = v.as_str().unwrap_or("").trim().chars().take(400).collect(); }
    if p.engine == "custom" && engine_touched { p.custom_exe = custom_exe_ok(&p.custom_exe)?; }
    for (key, max, field) in [
        ("ramCapMb", RAM_CAP_MAX, &mut p.ram_cap_mb), ("cpuCapPct", CPU_CAP_MAX, &mut p.cpu_cap_pct),
        ("netKbps", NET_KBPS_MAX, &mut p.net_kbps),
    ] {
        if let Some(v) = data.get(key) { *field = clamp_limit(v, max, key)?; }
    }
    if let Some(v) = data.get("launchMode").and_then(|v| v.as_str()) {
        if !mode_ok(v) { return Err("unknown launch mode".into()); }
        p.launch_mode = v.into();
    }
    if p.engine == "mullvad" { p.launch_mode = "direct".into(); }
    if let Some(v) = data.get("proxyId").and_then(|v| v.as_str()) { p.proxy_id = v.into(); }
    if let Some(v) = data.get("statusId").and_then(|v| v.as_str()) { p.status_id = v.into(); }
    if let Some(v) = data.get("folderId").and_then(|v| v.as_str()) { p.folder_id = v.into(); }
    // Older values ("real", "replace") read as auto.
    if let Some(v) = data.get("webrtc").and_then(|v| v.as_str()) { p.webrtc = if webrtc_ok(v) { v.into() } else { "auto".into() }; }
    if let Some(v) = data.get("dnt").and_then(|v| v.as_bool()) { p.dnt = v; }
    if let Some(v) = data.get("persistCookies").and_then(|v| v.as_bool()) { p.persist_cookies = v; }
    if let Some(v) = data.get("platform").and_then(|v| v.as_str()) {
        if !platform_ok(v) { return Err(format!("platform must be one of {}", PLATFORM_IDS.join(", "))); }
        p.platform = v.into();
    }
    for (key, field) in [
        ("canvasMode", &mut p.canvas_mode), ("webglMode", &mut p.webgl_mode),
        ("clientRectsMode", &mut p.client_rects_mode), ("audioMode", &mut p.audio_mode),
    ] {
        if let Some(v) = data.get(key).and_then(|v| v.as_str()) {
            if !spoof_mode_ok(v) { return Err(format!("{key} must be noise, real or off")); }
            *field = v.into();
        }
    }
    if let Some(v) = data.get("webgpuMode").and_then(|v| v.as_str()) {
        if !webgpu_mode_ok(v) { return Err("webgpuMode must be real or off".into()); }
        p.webgpu_mode = v.into();
    }
    if let Some(v) = data.get("geolocation").and_then(|v| v.as_str()) {
        if !geolocation_ok(v) { return Err("geolocation must be auto or manual".into()); }
        p.geolocation = v.into();
    }
    if let Some(v) = data.get("cpuArch").and_then(|v| v.as_str()) {
        if !cpu_arch_ok(v) { return Err("cpuArch must be x86_64, x86 or arm64".into()); }
        p.cpu_arch = v.into();
    }
    if let Some(v) = data.get("mediaDevices").and_then(|v| v.as_str()) {
        let [a, b, c] = media_devices(v).ok_or("mediaDevices must look like 2/2/1 (each 0-16)")?;
        p.media_devices = format!("{a}/{b}/{c}");
    }
    for (key, limit, field) in [("latitude", 90.0, &mut p.latitude), ("longitude", 180.0, &mut p.longitude)] {
        if let Some(v) = data.get(key) {
            let s = match v { Value::Number(n) => n.to_string(), _ => v.as_str().unwrap_or("").trim().to_string() };
            if !coord_ok(&s, limit) { return Err(format!("{key} must be a number between -{limit} and {limit}")); }
            *field = s;
        }
    }
    if let Some(v) = data.get("screenW").and_then(|v| v.as_i64()) { p.screen_w = (v as i32).clamp(640, 7680); }
    if let Some(v) = data.get("screenH").and_then(|v| v.as_i64()) { p.screen_h = (v as i32).clamp(640, 4320); }
    Ok(())
}
fn default_profile() -> Profile {
    Profile {
        id: String::new(), name: String::new(), tags: String::new(), notes: String::new(),
        notes_color: "gray".into(), notes_style: "text".into(), main_website: "none".into(),
        platform: "windows".into(), engine: "mullvad".into(), custom_exe: String::new(), launch_mode: "direct".into(),
        homepage: String::new(), proxy_id: String::new(), persist_cookies: true, webrtc: "auto".into(),
        dnt: false, timezone: String::new(), language: String::new(), cpu: String::new(),
        memory: String::new(), screen_w: 1920, screen_h: 1080, webgl_vendor: String::new(),
        webgl_renderer: String::new(), mac: String::new(), device_name: String::new(),
        status_id: String::new(), folder_id: String::new(), user_agent: String::new(),
        password_salt: None, password_hash: None, last_start: None, ram_cap_mb: 0, cpu_cap_pct: 0, net_kbps: 0,
        canvas_mode: "noise".into(), webgl_mode: "noise".into(), webgpu_mode: "real".into(),
        client_rects_mode: "noise".into(), audio_mode: "noise".into(), media_devices: "2/2/1".into(),
        geolocation: "auto".into(), latitude: String::new(), longitude: String::new(), cpu_arch: "x86_64".into(),
    }
}

/// Validate preset fields against the profile whitelist and canonicalize them with apply_patch.
/// Unknown keys are rejected; `name` is ignored because quick-create names the profile.
fn clean_preset_fields(raw: &serde_json::Map<String, Value>) -> Result<serde_json::Map<String, Value>, String> {
    for key in raw.keys() {
        if key != "name" && !PRESET_FIELDS.contains(&key.as_str()) {
            return Err(format!("quick preset: unknown field “{key}”"));
        }
    }
    let picked: serde_json::Map<String, Value> =
        raw.iter().filter(|(k, _)| PRESET_FIELDS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut p = default_profile();
    apply_patch(&mut p, &Value::Object(picked.clone()))?;
    let full = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    Ok(picked.keys().filter_map(|k| full.get(k).map(|v| (k.clone(), v.clone()))).collect())
}

fn clean_preset(value: &Value, taken: &mut HashSet<String>) -> Result<QuickPreset, String> {
    let o = value.as_object().ok_or("each quick preset must be an object")?;
    for key in o.keys() { if !matches!(key.as_str(), "id" | "name" | "fields") { return Err(format!("quick preset: unknown field “{key}”")); } }
    let id = o.get("id").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if !valid_id(&id) { return Err("quick preset id must be 1-24 lowercase letters, digits or -".into()); }
    if !taken.insert(id.clone()) { return Err(format!("duplicate quick preset id “{id}”")); }
    let name = trim_name(o.get("name").and_then(Value::as_str).unwrap_or_default()).map_err(|e| format!("quick preset: {e}"))?;
    let fields = match o.get("fields") {
        None => serde_json::Map::new(),
        Some(Value::Object(m)) => clean_preset_fields(m).map_err(|e| format!("preset “{name}”: {e}"))?,
        Some(_) => return Err("quick preset fields must be an object".into()),
    };
    Ok(QuickPreset { id, name, fields })
}

fn clean_presets(value: &Value) -> Result<Vec<QuickPreset>, String> {
    let list = value.as_array().ok_or("quick_presets must be an array")?;
    if list.is_empty() { return Err("at least one quick preset is required".into()); }
    if list.len() > 20 { return Err("at most 20 quick presets are allowed".into()); }
    let mut taken = HashSet::new();
    list.iter().map(|v| clean_preset(v, &mut taken)).collect()
}

/// Repair old or hand-edited settings: one valid preset, valid selection, whitelisted fields.
pub(crate) fn normalize_quick_presets(s: &mut Settings) {
    let mut clean = Vec::new();
    let mut taken = HashSet::new();
    for preset in s.quick_presets.drain(..) {
        if !valid_id(&preset.id) || !taken.insert(preset.id.clone()) { continue; }
        let name = trim_name(&preset.name).unwrap_or_else(|_| "Preset".into());
        let fields = clean_preset_fields(&preset.fields).unwrap_or_default();
        clean.push(QuickPreset { id: preset.id, name, fields });
    }
    if clean.is_empty() {
        s.quick_presets = vec![QuickPreset { id: "default".into(), name: "Default".into(), fields: Default::default() }];
    } else {
        s.quick_presets = clean;
    }
    if !s.quick_presets.iter().any(|p| p.id == s.quick_preset_id) {
        s.quick_preset_id = s.quick_presets[0].id.clone();
    }
}

fn free_preset_id(presets: &[QuickPreset]) -> String {
    (0..50).map(|_| new_id()).find(|id| !presets.iter().any(|p| p.id == *id)).unwrap_or_else(new_id)
}

fn next_preset_name(presets: &[QuickPreset], base: &str) -> String {
    let taken: HashSet<String> = presets.iter().map(|p| p.name.to_lowercase()).collect();
    let base: String = (if base.trim().is_empty() { "Preset" } else { base.trim() }).chars().take(55).collect();
    if !taken.contains(&base.to_lowercase()) { return base; }
    for n in 2..=999 {
        let candidate = format!("{base} ({n})");
        if !taken.contains(&candidate.to_lowercase()) { return candidate; }
    }
    format!("{base} copy")
}

fn next_quick_name(state: &AppState) -> String {
    let taken: HashSet<String> = profiles(state).into_iter().map(|p| p.name).collect();
    (1..=9999).map(|n| format!("Profile {n}")).find(|n| !taken.contains(n)).unwrap_or_else(|| format!("Profile {}", new_id()))
}

fn quick_create_data(s: &Settings, name: &str, folder_id: Option<&str>) -> Result<Value, String> {
    let preset = s.quick_presets.iter().find(|p| p.id == s.quick_preset_id)
        .ok_or("quick preset not found")?;
    let mut data = preset.fields.clone();
    data.remove("name");
    data.insert("name".into(), Value::String(trim_name(name)?));
    if let Some(folder) = folder_id { data.insert("folderId".into(), Value::String(folder.chars().take(24).collect())); }
    Ok(Value::Object(data))
}

/* ---------------- commands ---------------- */

/// Always reads the store again; callers (UI and MCP) never see a cached snapshot.
pub(crate) fn list_views(state: &AppState) -> Result<Vec<ProfileView>, String> {
    Ok(load_profiles(state)?.into_iter().map(|p| view(state, p)).collect())
}

#[tauri::command(async)]
pub fn profiles_list(state: State<'_, AppState>) -> Result<Vec<ProfileView>, String> {
    list_views(&state)
}

#[tauri::command]
pub fn profiles_create(state: State<'_, AppState>, data: Value) -> Result<ProfileView, String> {
    create_profile(&state, data)
}

pub(crate) fn create_profile(state: &AppState, data: Value) -> Result<ProfileView, String> {
    let _g = state.g();
    let mut p = default_profile();
    apply_patch(&mut p, &data)?;
    p.id = uuid::Uuid::new_v4().to_string()[..8].to_string();
    let mut list = load_profiles(state)?;
    list.push(p.clone());
    save_profiles(state, &list)?;
    Ok(view(state, p))
}

#[tauri::command]
pub fn profiles_update(state: State<'_, AppState>, id: String, data: Value) -> Result<ProfileView, String> {
    let _g = state.g();
    let mut list = load_profiles(&state)?;
    let p = list.iter_mut().find(|p| p.id == id).ok_or("profile not found")?;
    apply_patch(p, &data)?;
    let out = p.clone();
    save_profiles(&state, &list)?;
    Ok(view(&state, out))
}

/// Default: move to the trash together with its data dir. purge: skip the trash (the data dir is removed).
#[tauri::command(async)]
pub fn profiles_delete(app: AppHandle, state: State<'_, AppState>, id: String, data: Option<bool>, purge: Option<bool>) -> Result<Value, String> {
    let with_data = data.unwrap_or(true);
    let purge = purge.unwrap_or(false);
    trash_autopurge(&app);
    let mut doomed = None;
    let mut data_kept = false;
    let prof = {
        let _g = state.g();
        let list = load_profiles(&state)?;
        let prof = list.iter().find(|p| p.id == id).cloned().ok_or("profile not found")?;
        interlock(&state, &id)?;
        let keep: Vec<Profile> = list.into_iter().filter(|p| p.id != id).collect();
        if purge {
            save_profiles(&state, &keep)?;
            if with_data { doomed = stage_out(&state.dirs.profiledata().join(&id)); }
        } else {
            let mut trash = load_trash(&state);
            if trash.iter().any(|t| t.profile.id == id) {
                return Err("an older copy of this profile is in the trash — restore or purge it first".into());
            }
            let (src, dst) = (state.dirs.profiledata().join(&id), state.dirs.trashdata().join(&id));
            if with_data && src.is_dir() {
                fs::create_dir_all(state.dirs.trashdata()).map_err(|e| e.to_string())?;
                rm_staged(stage_out(&dst)); // stale leftover: no record references it
                fs::rename(&src, &dst).map_err(|e| format!("data folder is in use: {e}"))?;
                data_kept = true;
            }
            let before = trash.clone();
            trash.push(TrashRec { deleted_at: now(), data_kept, profile: prof.clone() });
            let res = write_json(&state.dirs.trash(), &trash).and_then(|_| {
                save_profiles(&state, &keep).map_err(|e| { let _ = write_json(&state.dirs.trash(), &before); e })
            });
            if let Err(e) = res {
                if data_kept { let _ = fs::rename(&dst, &src); }
                return Err(format!("delete failed: {e}"));
            }
        }
        prof
    };
    if purge {
        let left = rm_staged(doomed);
        hist(&state, "delete", Some(&prof), if with_data { "deleted permanently, data removed" } else { "deleted permanently, data folder kept" });
        return Ok(serde_json::json!({"ok": true, "trashed": false, "dataLeft": left}));
    }
    hist(&state, "delete", Some(&prof), if data_kept { "moved to trash with its data" } else { "moved to trash, data folder kept in place" });
    Ok(serde_json::json!({"ok": true, "trashed": true, "dataKept": data_kept}))
}

#[tauri::command(async)]
pub fn profiles_duplicate(state: State<'_, AppState>, id: String, data: Option<bool>) -> Result<ProfileView, String> {
    let data = data.unwrap_or(false);
    let src = find_profile(&state, &id)?;
    let _busy = if data { Some(reserve(&state, &id, "duplicate")?) } else { None };
    let mut clone = src.clone();
    clone.id = new_id();
    clone.name = format!("{} copy", src.name.chars().take(50).collect::<String>());
    clone.password_hash = None;
    clone.password_salt = None;
    clone.last_start = None;
    let src_dir = state.dirs.profiledata().join(&id);
    let dst_dir = state.dirs.profiledata().join(&clone.id);
    if data && src_dir.is_dir() {
        if let Err(e) = copy_dir(&src_dir, &dst_dir) {
            let _ = fs::remove_dir_all(&dst_dir);
            return Err(e);
        }
    }
    {
        let _g = state.g();
        let mut list = load_profiles(&state)?;
        list.push(clone.clone());
        if let Err(e) = save_profiles(&state, &list) {
            if data { let _ = fs::remove_dir_all(&dst_dir); }
            return Err(e);
        }
    }
    hist(&state, "duplicate", Some(&clone), &format!("copy of “{}”{}", src.name, if data { " with data" } else { "" }));
    Ok(view(&state, clone))
}

#[tauri::command(async)]
pub fn profiles_start(app: AppHandle, state: State<'_, AppState>, id: String, password: Option<String>) -> Result<Value, String> {
    // Keep lookup, launch, and registering the child on the same side of a store reset.
    let _g = state.g();
    let prof = load_profiles(&state)?.into_iter().find(|p| p.id == id).ok_or("profile not found")?;
    if !pw_ok(&prof, password.as_deref()) {
        notify(&app, "warn", &format!("“{}” is password-protected", prof.name), "start refused");
        hist(&state, "start-fail", Some(&prof), if password.as_deref().unwrap_or("").is_empty() { "refused: no password given" } else { "refused: wrong password" });
        return Err("password required".into());
    }
    if is_running(&state, &id) { return Ok(serde_json::json!({"ok": true, "note": "already running"})); }
    if let Some(op) = state.busy.lock().unwrap().get(&id) { return Err(format!("profile is busy ({op})")); }
    if state.settings.lock().unwrap().one_profile_at_a_time
        && profiles(&state).iter().any(|p| p.id != id && is_running(&state, &p.id)) {
        return Err("another profile is running (one at a time)".into());
    }
    state.starting.lock().unwrap().insert(id.clone(), Instant::now());
    state.res.lock().unwrap().remove(&id);
    let (detail, throttle, launched) = match launch(&app, &state, &prof) {
        Ok(d) => d,
        Err(e) => {
            state.starting.lock().unwrap().remove(&id);
            hist(&state, "start-fail", Some(&prof), &e);
            notify(&app, "error", &format!("“{}” did not start", prof.name), &e);
            return Err(e);
        }
    };
    state.running.lock().unwrap().insert(id.clone(), RunTrack { pids: HashSet::from([launched.pid]) });
    hist(&state, "start", Some(&prof), &detail);
    if let Ok(mut list) = load_profiles(&state) {
        if let Some(p) = list.iter_mut().find(|p| p.id == id) { p.last_start = Some(now_string()); }
        let _ = save_profiles(&state, &list);
    }
    let epoch = state.reset_epoch.load(Ordering::Relaxed);
    if let Some(kbps) = throttle { spawn_throttle(&app, &prof, kbps, epoch); }
    spawn_watch(app.clone(), prof.clone(), launched, epoch);
    Ok(serde_json::json!({"ok": true}))
}

/// Follow the launched root process; if it hands off (shortcut helper or browser singleton), adopt
/// the real browser PIDs that hold the profile dir. Also stamps the window AUMID for taskbar groups.
fn spawn_watch(app: AppHandle, prof: Profile, launched: engines::Launched, epoch: u64) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let id = prof.id.clone();
        let dir = state.dirs.profiledata().join(&id);
        let pname = proc_name(&prof);
        let aumid = format!("AntySnake.{id}");
        let short = crate::engines::short_name(&prof.engine, &prof.custom_exe);
        let brand = crate::engines::window_brand(&prof.engine, &prof.custom_exe);
        let prefix = format!("{short} {}", prof.name);
        let started = Instant::now();
        let mut handle = launched.handle;
        let mut tagged_until = Instant::now() + Duration::from_secs(12);
        let mut scanned = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(800));
            if epoch != state.reset_epoch.load(Ordering::Relaxed) {
                engines::close_process(handle);
                break;
            }
            let mut current = {
                let mut running = state.running.lock().unwrap();
                match running.get_mut(&id) {
                    Some(track) => {
                        track.pids.retain(|pid| engines::pid_alive(*pid));
                        track.pids.iter().copied().collect::<Vec<_>>()
                    }
                    None => {
                        engines::close_process(handle);
                        break; // stopped by the user
                    }
                }
            };
            // Adopt descendants and late-starting children a few times a minute; window titles
            // and AUMIDs are only ever applied to this profile's PIDs.
            if scanned.elapsed() >= Duration::from_secs(5) {
                scanned = Instant::now();
                let found = engines::pids_for(&dir, &pname);
                if let Some(track) = state.running.lock().unwrap().get_mut(&id) {
                    track.pids.extend(found.into_iter().filter(|pid| engines::pid_alive(*pid)));
                    current = track.pids.iter().copied().collect();
                }
            }
            if Instant::now() < tagged_until {
                if engines::tag_windows(&current, &aumid) > 0 { tagged_until = Instant::now() + Duration::from_secs(3); }
            }
            if !current.is_empty() { engines::title_windows(&current, &prefix, &brand); }
            if !engines::process_exited(handle) {
                state.starting.lock().unwrap().remove(&id);
                continue;
            }
            engines::close_process(handle);
            handle = 0;
            let found = engines::pids_for(&dir, &pname);
            if !found.is_empty() {
                if let Some(track) = state.running.lock().unwrap().get_mut(&id) {
                    track.pids.extend(found);
                }
                state.starting.lock().unwrap().remove(&id);
                continue;
            }
            if state.running.lock().unwrap().get(&id).map(|t| !t.pids.is_empty()).unwrap_or(false) {
                continue;
            }
            if started.elapsed() < Duration::from_secs(6) {
                let alive = (0..3).any(|i| {
                    if i > 0 { std::thread::sleep(Duration::from_millis(1500)); }
                    !engines::pids_for(&dir, &pname).is_empty()
                });
                if alive {
                    let found = engines::pids_for(&dir, &pname);
                    if let Some(track) = state.running.lock().unwrap().get_mut(&id) { track.pids.extend(found); }
                    state.starting.lock().unwrap().remove(&id);
                    continue;
                }
                let _g = state.g();
                if epoch != state.reset_epoch.load(Ordering::Relaxed) { break; }
                state.running.lock().unwrap().remove(&id);
                state.starting.lock().unwrap().remove(&id);
                let tail = log_tail(&state, &id);
                hist(&state, "start-fail", Some(&prof), if tail.is_empty() { "browser exited right after launch" } else { &tail });
                notify(&app, "error", &format!("“{}” did not start", prof.name), &tail);
                break;
            }
            state.running.lock().unwrap().remove(&id);
            state.starting.lock().unwrap().remove(&id);
            break;
        }
    });
}

/// Chromium network throttle: attach over DevTools, then hold the session until the browser exits.
fn spawn_throttle(app: &AppHandle, prof: &Profile, kbps: i64, epoch: u64) {
    let app = app.clone();
    let prof = prof.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let attached = resources::throttle_attach(&state.dirs.profiledata().join(&prof.id), kbps);
        let guard = state.g();
        if epoch != state.reset_epoch.load(Ordering::Relaxed) { return; }
        match attached {
            Ok(sock) => {
                hist(&state, "throttle", Some(&prof), &format!("network limited to {kbps} kbit/s (first tab)"));
                drop(guard);
                resources::hold(sock);
            }
            Err(e) => {
                hist(&state, "throttle", Some(&prof), &format!("network throttle not applied: {e}"));
                notify(&app, "warn", &format!("“{}”: network throttle not applied", prof.name), &e);
            }
        }
    });
}

/// Direct launch by engine family. Every non-custom engine uses its app-owned build (provisioned
/// on first use), falling back to a system install only if provisioning fails. Gecko gets user.js
/// and bookmarks; Chromium gets the proxy switch and optional DevTools throttling.
/// Returns (history detail, throttle kbps to apply, launched root).
fn launch(app: &AppHandle, state: &AppState, prof: &Profile) -> Result<(String, Option<i64>, engines::Launched), String> {
    let id = &prof.id;
    let family = engines::family(&prof.engine, &prof.custom_exe);
    let (exe, fallback) = if prof.engine == "custom" {
        (engines::system_exe(&prof.engine, &prof.custom_exe)?, None)
    } else {
        let recipe = crate::managed::recipe(&prof.engine).ok_or("unknown engine")?;
        if crate::managed::installed_exe(&state.dirs.root, &prof.engine).is_none() {
            notify(app, "info", &format!("Downloading {}", engines::label(&prof.engine)), &format!("One-time {} MB app-owned download, verified by SHA-256", recipe.bytes / 1024 / 1024));
        }
        match crate::managed::provision(&state.dirs.root, &state.resources, &prof.engine, |got, total| {
            let _ = app.emit("engine-provision", serde_json::json!({"engine": prof.engine, "version": recipe.version, "downloaded": got, "total": total}));
        }) {
            Ok(exe) => (exe, None),
            Err(error) => match engines::system_exe(&prof.engine, &prof.custom_exe) {
                Ok(system) => {
                    let note = format!("managed {} {} unavailable ({error}); fell back to the system install", engines::label(&prof.engine), recipe.version);
                    notify(app, "warn", &format!("Using system {}", engines::label(&prof.engine)), &note);
                    (system, Some(note))
                }
                Err(_) => return Err(format!("{} {} download failed: {error}", engines::label(&prof.engine), recipe.version)),
            },
        }
    };
    let data_dir = state.dirs.profiledata().join(id);
    fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let proxy = proxies(state).into_iter().find(|p| p.id == prof.proxy_id);
    let mw = if prof.main_website.is_empty() { "none" } else { prof.main_website.as_str() };
    let homepages = library::match_items(&library::load(&state.dirs, "homepages"), mw);
    let bookmarks = library::match_items(&library::load(&state.dirs, "bookmarks"), mw);
    let kbps = resources::effective(prof.net_kbps, state.settings.lock().unwrap().net_kbps);
    let mut extra: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut bm_hash = None;
    let mut throttle = None;
    if family == engines::CHROMIUM {
        if let Some(px) = proxy.as_ref().filter(|p| !p.host.trim().is_empty() && p.port > 0) {
            extra.push(engines::chromium_proxy(&px.r#type, &px.host, px.port));
        }
        // Keep the Chromium fingerprint from looking like a bare automation browser.
        extra.push("--disable-blink-features=AutomationControlled".into());
        if prof.screen_w > 0 && prof.screen_h > 0 {
            extra.push(format!("--window-size={},{}", prof.screen_w, prof.screen_h));
        }
        if !prof.language.trim().is_empty() {
            extra.push(format!("--lang={}", prof.language.trim().split(',').next().unwrap_or("en-US")));
        }
        if !prof.user_agent.trim().is_empty() {
            extra.push(format!("--user-agent={}", prof.user_agent.trim()));
        }
        if prof.dnt {
            extra.push("--enable-do-not-track".into());
        }
        if matches!(prof.webrtc.as_str(), "disable" | "disable_udp") {
            extra.push("--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into());
        }
        if kbps > 0 {
            let _ = fs::remove_file(data_dir.join("DevToolsActivePort"));
            extra.push("--remote-debugging-port=0".into());
            extra.push("--remote-allow-origins=*".into());
            throttle = Some(kbps);
            notes.push(format!("throttle {kbps} kbit/s"));
        }
        if !bookmarks.is_empty() { notes.push("bookmarks are Gecko-only".into()); }
    } else {
        let (bm_prefs, hash) = library::prepare_bookmarks(&data_dir, &bookmarks).unwrap_or((String::new(), None));
        fs::write(data_dir.join("user.js"), prefs::user_js(prof, proxy.as_ref()) + &bm_prefs).map_err(|e| e.to_string())?;
        if !bm_prefs.is_empty() { notes.push("bookmark import queued".into()); }
        bm_hash = hash;
        if kbps > 0 { notes.push("throttle unsupported on this engine".into()); }
    }
    let urls = library::startup_urls(&prof.homepage, &homepages);
    let log_path = state.dirs.logs().join(format!("{id}.log"));
    let args = engines::launch_args(family, &data_dir, &urls, &extra);
    let launched = match engines::spawn_browser_taskbar(&exe, &args, &data_dir, id, &log_path) {
        Ok(launched) => launched,
        Err(e) => {
            #[cfg(windows)]
            {
                notes.push(format!("taskbar launch unavailable ({e}); launched directly"));
                engines::spawn_browser_plain(&exe, &args, &log_path)?
            }
            #[cfg(not(windows))]
            { return Err(e); }
        }
    };
    if let Some(note) = fallback { notes.push(note); }
    library::commit_marker(&data_dir, bm_hash);
    if family != engines::CHROMIUM && kbps > 0 {
        if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&log_path) {
            let _ = writeln!(f, "[antysnake] network throttle ({kbps} kbit/s) unsupported on this engine");
        }
    }
    Ok((
        format!(
            "{} engine ({family}){}; libraries ({mw}): {} homepage(s), {} bookmark(s){}",
            prof.engine,
            crate::managed::version(&prof.engine).map(|v| format!(" {v}")).unwrap_or_default(),
            homepages.len(), bookmarks.len(),
            if notes.is_empty() { String::new() } else { format!("; {}", notes.join(", ")) }
        ),
        throttle,
        launched,
    ))
}

fn stop_child(state: &AppState, id: &str) -> Result<(), String> {
    let pids: Vec<u32> = state.running.lock().unwrap().remove(id).map(|t| t.pids.into_iter().collect()).unwrap_or_default();
    if pids.is_empty() { return Ok(()); }
    let errors: Vec<String> = pids.iter().filter_map(|&pid| engines::kill_pid(pid).err()).collect();
    // A tree kill can stop another target before taskkill reaches it. Report only real failures.
    if !errors.is_empty() {
        let remaining: Vec<u32> = pids.into_iter().filter(|pid| engines::pid_alive(*pid)).collect();
        if !remaining.is_empty() { return Err(errors[0].clone()); }
    }
    Ok(())
}

/// Kill every tracked and every profile-dir process of this profile; returns how many pids were found.
fn kill_profile(state: &AppState, p: &Profile) -> Result<usize, String> {
    let dir = state.dirs.profiledata().join(&p.id);
    let exe = proc_name(p);
    let mut all: HashSet<u32> = engines::try_pids_for(&dir, &exe)?.into_iter().collect();
    all.extend(state.running.lock().unwrap().remove(&p.id).map(|t| t.pids).unwrap_or_default());
    let pids: Vec<u32> = all.into_iter().collect();
    let errors: HashMap<u32, String> = pids.iter().filter_map(|&pid| engines::kill_pid(pid).err().map(|e| (pid, e))).collect();
    state.starting.lock().unwrap().remove(&p.id);
    state.res.lock().unwrap().remove(&p.id);
    // A tree kill can stop another target before taskkill reaches it. Report only real failures.
    if !errors.is_empty() {
        let remaining: Vec<u32> = pids.iter().copied().filter(|pid| engines::pid_alive(*pid)).collect();
        if let Some(e) = remaining.iter().find_map(|pid| errors.get(pid)) { return Err(e.clone()); }
    }
    Ok(pids.len())
}

/// "YYYY-MM-DD HH:MM" (UTC).
fn now_string() -> String {
    let (y, m, d, hh, mm, _) = crate::store::civil(now() as i64);
    format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}")
}

#[tauri::command]
pub fn profiles_stop(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let _g = state.g();
    match profiles(&state).into_iter().find(|p| p.id == id) {
        Some(p) => { kill_profile(&state, &p)?; hist(&state, "stop", Some(&p), "stopped"); }
        None => {
            stop_child(&state, &id)?;
            state.starting.lock().unwrap().remove(&id);
            state.res.lock().unwrap().remove(&id);
        }
    }
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command]
pub fn profiles_stop_all(state: State<'_, AppState>) -> Value {
    let _g = state.g();
    // Unconditional sweep: also catches browsers left over from a previous app run.
    let mut stopped = 0; let mut failed = 0;
    for p in profiles(&state) {
        match kill_profile(&state, &p) {
            Ok(0) => { failed += 1; hist(&state, "stop", Some(&p), "stop all — no browser process found"); }
            Ok(_) => { stopped += 1; hist(&state, "stop", Some(&p), "stop all"); }
            Err(e) => { failed += 1; hist(&state, "stop", Some(&p), &e); }
        }
    }
    serde_json::json!({"stopped": stopped, "failed": failed})
}

fn reset_all(state: &AppState) -> Result<(), String> {
    let _g = state.g();
    if !state.busy.lock().unwrap().is_empty() { return Err("a profile operation is in progress".into()); }
    let _h = state.hist_lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut notifs = state.notifs.lock().unwrap();
    let dirs = &state.dirs;
    let settings = Settings::default();
    let empty = Value::Array(Vec::new());
    let mut stores: Vec<_> = [dirs.profiles(), dirs.proxies(), dirs.statuses(), dirs.folders(), dirs.templates(),
        dirs.library("bookmarks"), dirs.library("homepages"), dirs.library("extensions"), dirs.trash(),
        dirs.notifications(), dirs.root.join("apikeys.json")].into_iter().map(|path| (path, empty.clone())).collect();
    stores.push((dirs.settings(), serde_json::to_value(&settings).map_err(|e| e.to_string())?));
    // Create the clear event before replacing history; it is the only entry in the new store.
    let event = history_event("clear", None, "everything reset to defaults");
    stores.push((dirs.history(), serde_json::to_value([event]).map_err(|e| e.to_string())?));

    replace_json_batch(&dirs.root, &stores, || {
        // Don't treat an unreadable profiles store as empty: we could miss a running browser.
        // Plaintext or encrypted; an encrypted store whose key is unavailable is an error too.
        let profiles: Vec<Profile> = vault::load(&dirs.profiles(), true)?;
        for p in profiles {
            if !valid_id(&p.id) { return Err("profiles.json contains an invalid profile ID".into()); }
            kill_profile(state, &p)?;
        }
        let unlisted: Vec<_> = state.running.lock().unwrap().keys().cloned().collect();
        for id in unlisted { stop_child(state, &id)?; }
        Ok(())
    })?;

    state.reset_epoch.fetch_add(1, Ordering::Relaxed);
    state.starting.lock().unwrap().clear();
    state.running.lock().unwrap().clear();
    state.res.lock().unwrap().clear();
    notifs.clear();
    *state.watchdog.lock().unwrap() = fresh_watchdog(&settings);
    *state.last_repin.lock().unwrap() = ago(600);
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

#[tauri::command]
pub fn profiles_password(state: State<'_, AppState>, id: String, password: String, current: Option<String>) -> Result<ProfileView, String> {
    let _g = state.g();
    let mut list = load_profiles(&state)?;
    let p = list.iter_mut().find(|p| p.id == id).ok_or("profile not found")?;
    if !pw_ok(p, current.as_deref()) { return Err("current password required".into()); }
    let what = if password.is_empty() { "password removed" } else if p.protected() { "password changed" } else { "password set" };
    if password.is_empty() {
        p.password_hash = None; p.password_salt = None;
    } else {
        if password.len() < 4 || password.len() > 64 { return Err("password must be 4-64 characters".into()); }
        let salt = uuid::Uuid::new_v4().to_string().replace('-', "");
        p.password_hash = Some(hash_pw(&salt, &password));
        p.password_salt = Some(salt);
    }
    let out = p.clone();
    save_profiles(&state, &list)?;
    hist(&state, "password", Some(&out), what);
    Ok(view(&state, out))
}

#[tauri::command]
pub fn profiles_open_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let dir = state.dirs.profiledata().join(&id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    engines::open_folder(&dir)
}

#[tauri::command]
pub fn profiles_log(state: State<'_, AppState>, id: String) -> String { log_tail(&state, &id) }

#[tauri::command]
pub fn profiles_size(state: State<'_, AppState>, id: String) -> u64 { dir_size(&state.dirs.profiledata().join(&id)) }

/* ------------- proxies ------------- */

#[tauri::command]
pub fn proxies_list(state: State<'_, AppState>) -> Vec<Proxy> {
    proxies(&state).into_iter().map(|mut p| { p.password = if p.password.is_empty() { String::new() } else { "***".into() }; p }).collect()
}

fn clean_proxy(data: &Value, base: Option<&Proxy>) -> Result<Proxy, String> {
    let mut p = base.cloned().unwrap_or(Proxy { id: String::new(), name: String::new(), r#type: "http".into(), host: String::new(), port: 0, login: String::new(), password: String::new(), change_url: String::new(), last_check: None });
    if let Some(v) = data.get("type").and_then(|v| v.as_str()) { if !proxy_type_ok(v) { return Err("unsupported proxy type".into()); } p.r#type = if v == "https" { "http".into() } else { v.into() }; }
    if let Some(v) = data.get("host").and_then(|v| v.as_str()) { p.host = v.trim().chars().take(255).collect(); }
    if let Some(v) = data.get("port") { p.port = v.as_u64().unwrap_or(0) as u16; }
    if let Some(v) = data.get("login").and_then(|v| v.as_str()) { p.login = v.into(); }
    if let Some(v) = data.get("password").and_then(|v| v.as_str()) { if !v.is_empty() && v != "***" { p.password = v.into(); } }
    if let Some(v) = data.get("name").and_then(|v| v.as_str()) { p.name = v.chars().take(60).collect(); }
    if let Some(v) = data.get("changeUrl").and_then(|v| v.as_str()) {
        let u = v.trim();
        if !u.is_empty() && !(u.starts_with("http://") || u.starts_with("https://")) { return Err("change-IP URL must start with http(s)://".into()); }
        p.change_url = u.chars().take(512).collect();
    }
    if p.host.is_empty() { return Err("host is required".into()); }
    if p.port == 0 { return Err("port must be 1-65535".into()); }
    if p.name.is_empty() { p.name = p.host.clone(); }
    Ok(p)
}

#[tauri::command]
pub fn proxies_create(state: State<'_, AppState>, data: Value) -> Result<Proxy, String> {
    let _g = state.g();
    let mut p = clean_proxy(&data, None)?;
    p.id = uuid::Uuid::new_v4().to_string()[..8].to_string();
    let mut list = proxies(&state);
    list.push(p.clone());
    write_json(&state.dirs.proxies(), &list)?;
    Ok(p)
}

#[tauri::command]
pub fn proxies_update(state: State<'_, AppState>, id: String, data: Value) -> Result<Proxy, String> {
    let _g = state.g();
    let mut list = proxies(&state);
    let existing = list.iter().find(|p| p.id == id).cloned().ok_or("proxy not found")?;
    let changed = ["type", "host", "port", "login", "password"].iter().any(|k| {
        data.get(*k).map(|v| v.to_string().trim_matches('"') != match *k {
            "type" => existing.r#type.clone(), "host" => existing.host.clone(),
            "port" => existing.port.to_string(), "login" => existing.login.clone(), _ => existing.password.clone(),
        }).unwrap_or(false)
    }) || data.get("changeUrl").and_then(|v| v.as_str()).map(str::trim).is_some_and(|v| v != existing.change_url);
    let mut p = clean_proxy(&data, Some(&existing))?;
    if changed { p.last_check = None; }
    let idx = list.iter().position(|x| x.id == id).unwrap();
    list[idx] = p.clone();
    write_json(&state.dirs.proxies(), &list)?;
    Ok(p)
}

#[tauri::command]
pub fn proxies_delete(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let _g = state.g();
    let mut list = proxies(&state);
    list.retain(|p| p.id != id);
    write_json(&state.dirs.proxies(), &list)?;
    let mut profs = load_profiles(&state)?;
    let mut touched = false;
    for p in profs.iter_mut() { if p.proxy_id == id { p.proxy_id.clear(); touched = true; } }
    if touched { save_profiles(&state, &profs)?; }
    Ok(serde_json::json!({"ok": true}))
}

/// Runs one proxy check and (when `record`) stores the result. `kind` is the history entry.
fn proxy_check_run(state: &AppState, id: &str, record: bool, kind: &str) -> Result<Option<ProxyCheck>, String> {
    let p = proxies(state).into_iter().find(|p| p.id == id).ok_or("proxy not found")?;
    let url = proxy_url(&p.host, p.port, &p.login, &p.password, &p.r#type);
    let client = reqwest::blocking::Client::builder()
        .proxy(reqwest::Proxy::all(&url).map_err(|e| e.to_string())?)
        .timeout(Duration::from_secs(25))
        .build().map_err(|e| e.to_string())?;
    let result = match client.get("https://ipinfo.io/json").send() {
        Ok(r) => match r.json::<Value>() {
            Ok(j) if j.get("ip").and_then(|v| v.as_str()).is_some() => ProxyCheck {
                ok: true, ip: j["ip"].as_str().unwrap_or("").into(), city: j["city"].as_str().unwrap_or("").into(),
                org: j["org"].as_str().unwrap_or("").into(), error: String::new(), when: now_string(),
            },
            _ => ProxyCheck { ok: false, ip: String::new(), city: String::new(), org: String::new(), error: "bad answer".into(), when: now_string() },
        },
        Err(e) => ProxyCheck { ok: false, ip: String::new(), city: String::new(), org: String::new(), error: e.to_string().chars().take(120).collect(), when: now_string() },
    };
    if record {
        let _g = state.g();
        let mut list = proxies(state);
        if let Some(x) = list.iter_mut().find(|x| x.id == id) { x.last_check = Some(result.clone()); }
        let _ = write_json(&state.dirs.proxies(), &list);
    }
    let detail = if result.ok { format!("{}: ok {} {}", p.name, result.ip, result.city) } else { format!("{}: failed — {}", p.name, result.error) };
    hist(state, kind, None, detail.trim());
    Ok(Some(result))
}

#[tauri::command(async)]
pub fn proxies_check(state: State<'_, AppState>, id: String) -> Result<Option<ProxyCheck>, String> {
    proxy_check_run(&state, &id, true, "proxy-check")
}

/// Asks the provider's change-IP URL for a new exit, then re-checks the proxy.
fn proxies_repin_inner(state: &AppState, id: &str) -> Result<String, String> {
    let p = proxies(state).into_iter().find(|p| p.id == id).ok_or("proxy not found")?;
    if p.change_url.is_empty() { return Err("this proxy has no change-IP URL".into()); }
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let resp = client.get(&p.change_url).send().map_err(|e| format!("change-IP request failed: {e}"))?;
    if !resp.status().is_success() { return Err(format!("change-IP URL answered {}", resp.status())); }
    let check = proxy_check_run(state, id, true, "proxy-repin")?;
    Ok(check.and_then(|c| if c.ok { Some(c.ip) } else { None }).unwrap_or_default())
}

#[tauri::command(async)]
pub fn proxies_repin(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let ip = proxies_repin_inner(&state, &id)?;
    Ok(serde_json::json!({"ok": true, "ip": ip}))
}

/* ------------- rdp ------------- */

/// Tolerant load: bad ids are dropped, blobs are normalised (an unusable blob counts as no password).
fn rdp_servers(state: &AppState) -> Vec<RdpServer> {
    read_list::<RdpServer>(&state.dirs.rdp()).into_iter()
        .filter(|s| valid_id(&s.id))
        .map(|mut s| { s.pw_blob = s.pw_blob.as_deref().and_then(rdp::norm_blob); s })
        .collect()
}

fn find_rdp(state: &AppState, id: &str) -> Result<RdpServer, String> {
    if !valid_id(id) { return Err("bad rdp id".into()); }
    rdp_servers(state).into_iter().find(|s| s.id == id).ok_or_else(|| "rdp server not found".to_string())
}

fn rdp_views(state: &AppState) -> Vec<RdpView> { rdp_servers(state).into_iter().map(RdpView::from).collect() }

#[tauri::command]
pub fn rdp_list(state: State<'_, AppState>) -> Vec<RdpView> { rdp_views(&state) }

/// Password (see rdp::pw_change): non-empty string sets it (DPAPI, before the lock); on update an
/// absent field keeps the blob and "" clears it; on create absent / "" means no password.
#[tauri::command(async)]
pub fn rdp_create(state: State<'_, AppState>, data: Value) -> Result<RdpView, String> {
    let change = rdp::pw_change(&data)?;
    let mut s = rdp::blank();
    rdp::apply(&mut s, &data, true)?;
    if let rdp::PwChange::Set(pw) = change { s.pw_blob = Some(rdp::protect(&pw)?); }
    s.id = new_id();
    let _g = state.g();
    let mut list = rdp_servers(&state);
    if list.len() >= rdp::RDP_MAX_ITEMS { return Err(format!("too many RDP servers ({})", rdp::RDP_MAX_ITEMS)); }
    list.push(s.clone());
    write_json(&state.dirs.rdp(), &list)?;
    Ok(s.into())
}

#[tauri::command(async)]
pub fn rdp_update(state: State<'_, AppState>, id: String, data: Value) -> Result<RdpView, String> {
    let change = rdp::pw_change(&data)?;
    rdp::apply(&mut find_rdp(&state, &id)?, &data, false)?;
    let blob = match &change { rdp::PwChange::Set(pw) => Some(rdp::protect(pw)?), _ => None };
    let _g = state.g();
    let mut list = rdp_servers(&state);
    let s = list.iter_mut().find(|s| s.id == id).ok_or("rdp server not found")?;
    rdp::apply(s, &data, false)?;
    match change {
        rdp::PwChange::Set(_) => s.pw_blob = blob,
        rdp::PwChange::Clear => s.pw_blob = None,
        rdp::PwChange::Keep => {}
    }
    let out = s.clone();
    write_json(&state.dirs.rdp(), &list)?;
    Ok(out.into())
}

#[tauri::command]
pub fn rdp_delete(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    if !valid_id(&id) { return Err("bad rdp id".into()); }
    let gone = {
        let _g = state.g();
        let mut list = rdp_servers(&state);
        let idx = list.iter().position(|s| s.id == id).ok_or("rdp server not found")?;
        let gone = list.remove(idx);
        write_json(&state.dirs.rdp(), &list)?;
        gone
    };
    rdp::sweep_tmp(&state.dirs.rdp_tmp(), Some(&id));
    hist(&state, "rdp-delete", None, &format!("{} ({})", gone.name, rdp::full_address(&gone.host, gone.port)));
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command(async)]
pub fn rdp_open(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let s = find_rdp(&state, &id)?;
    let addr = rdp::full_address(&s.host, s.port);
    let dir = state.dirs.rdp_tmp();
    fs::create_dir_all(&dir).map_err(|e| format!("could not prepare the .rdp file: {e}"))?;
    rdp::sweep_tmp(&dir, Some(&id));
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let file = dir.join(rdp::tmp_name(&id, millis));
    fs::write(&file, rdp::encode(&rdp::render(&s))).map_err(|e| format!("could not write the .rdp file: {e}"))?;
    if let Err(e) = rdp::launch(&file) {
        let _ = fs::remove_file(&file);
        hist(&state, "rdp-open", None, &format!("{}: failed — {e}", s.name));
        notify(&app, "error", &format!("Could not open RDP “{}”", s.name), &e);
        return Err(e);
    }
    rdp::remove_later(file);
    {
        let _g = state.g();
        let mut list = rdp_servers(&state);
        if let Some(x) = list.iter_mut().find(|x| x.id == id) { x.last_open = Some(now_string()); }
        let _ = write_json(&state.dirs.rdp(), &list);
    }
    hist(&state, "rdp-open", None, &format!("{} ({addr}){}", s.name, if s.pw_blob.is_some() { "" } else { ", no saved password" }));
    notify(&app, "info", &format!("Opened RDP “{}”", s.name), &addr);
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command(async)]
pub fn rdp_check(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let s = find_rdp(&state, &id)?;
    let addr = rdp::full_address(&s.host, s.port);
    match rdp::tcp_check(&s.host, s.port, rdp::CHECK_TIMEOUT) {
        Ok(ms) => {
            hist(&state, "rdp-check", None, &format!("{} ({addr}): reachable in {ms} ms", s.name));
            Ok(serde_json::json!({"ok": true, "ms": ms}))
        }
        Err(e) => {
            hist(&state, "rdp-check", None, &format!("{} ({addr}): failed — {e}", s.name));
            Ok(serde_json::json!({"ok": false, "error": e}))
        }
    }
}

/* ------------- statuses / folders ------------- */

#[tauri::command]
pub fn statuses_list(state: State<'_, AppState>) -> Vec<Status> { read_json(&state.dirs.statuses()) }

#[tauri::command]
pub fn statuses_create(state: State<'_, AppState>, data: Value) -> Result<Status, String> {
    let _g = state.g();
    let name = trim_name(data.get("name").and_then(|v| v.as_str()).unwrap_or(""))?;
    let color = data.get("color").and_then(|v| v.as_str()).unwrap_or("gray").to_string();
    let s = Status { id: uuid::Uuid::new_v4().to_string()[..8].to_string(), name, color };
    let mut list = statuses_list(state.clone());
    list.push(s.clone());
    write_json(&state.dirs.statuses(), &list)?;
    Ok(s)
}

#[tauri::command]
pub fn statuses_update(state: State<'_, AppState>, id: String, data: Value) -> Result<Status, String> {
    let _g = state.g();
    let mut list = statuses_list(state.clone());
    let s = list.iter_mut().find(|s| s.id == id).ok_or("status not found")?;
    if let Some(v) = data.get("name").and_then(|v| v.as_str()) { s.name = trim_name(v)?; }
    if let Some(v) = data.get("color").and_then(|v| v.as_str()) { s.color = v.into(); }
    let out = s.clone();
    write_json(&state.dirs.statuses(), &list)?;
    Ok(out)
}

#[tauri::command]
pub fn statuses_delete(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let _g = state.g();
    let mut list = statuses_list(state.clone());
    list.retain(|s| s.id != id);
    write_json(&state.dirs.statuses(), &list)?;
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command]
pub fn folders_list(state: State<'_, AppState>) -> Vec<Folder> { read_json(&state.dirs.folders()) }

#[tauri::command]
pub fn folders_create(state: State<'_, AppState>, data: Value) -> Result<Folder, String> {
    let _g = state.g();
    let name = trim_name(data.get("name").and_then(|v| v.as_str()).unwrap_or(""))?;
    let f = Folder { id: uuid::Uuid::new_v4().to_string()[..8].to_string(), name };
    let mut list = folders_list(state.clone());
    list.push(f.clone());
    write_json(&state.dirs.folders(), &list)?;
    Ok(f)
}

#[tauri::command]
pub fn folders_delete(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let _g = state.g();
    let mut list = folders_list(state.clone());
    list.retain(|f| f.id != id);
    write_json(&state.dirs.folders(), &list)?;
    Ok(serde_json::json!({"ok": true}))
}

/* ------------- settings / watchdog / notifs ------------- */

#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Settings { state.settings.lock().unwrap().clone() }

#[tauri::command]
pub fn settings_set(app: AppHandle, state: State<'_, AppState>, key: String, value: Value) -> Result<Settings, String> {
    let s = apply_setting(&state, &key, value)?;
    match key.as_str() {
        "mcp_enabled" => {
            if s.mcp_enabled {
                crate::mcp::ensure_token(&state)?;
                crate::mcp::start(&app)?;
            } else {
                crate::mcp::stop(&app);
            }
        }
        "mcp_port" if s.mcp_enabled => crate::mcp::start(&app)?,
        _ => {}
    }
    Ok(s)
}

#[tauri::command]
pub fn mcp_status(app: AppHandle, state: State<'_, AppState>) -> Value {
    let s = state.settings.lock().unwrap();
    let last = state.mcp.lock().unwrap().last_error.clone();
    serde_json::json!({
        "enabled": s.mcp_enabled,
        "running": crate::mcp::running(&app),
        "port": s.mcp_port,
        "endpoint": format!("http://127.0.0.1:{}/mcp", s.mcp_port),
        "token": s.mcp_token,
        "lastError": last,
    })
}

#[tauri::command]
pub fn mcp_regenerate_token(state: State<'_, AppState>) -> Result<Value, String> {
    let token = crate::mcp::new_token();
    apply_setting(&state, "mcp_token", Value::String(token.clone()))?;
    Ok(serde_json::json!({"ok": true, "token": token}))
}

/// Validate, persist (atomic write) and publish one setting.
fn apply_setting(state: &AppState, key: &str, value: Value) -> Result<Settings, String> {
    let key = key.to_string();
    let _g = state.g();
    let mut s = state.settings.lock().unwrap();
    let mut next = s.clone();
    let changed = match key.as_str() {
        "watchdog_check" | "watchdog_auto_repin" | "watchdog_auto_repin_relay" | "watchdog_auto_repin_proxy" | "one_profile_at_a_time" => {
            let b = value.as_bool().ok_or_else(|| format!("{key} must be true/false"))?;
            let slot = match key.as_str() {
                "watchdog_check" => &mut next.watchdog_check,
                "watchdog_auto_repin" | "watchdog_auto_repin_relay" => &mut next.watchdog_auto_repin_relay,
                "watchdog_auto_repin_proxy" => &mut next.watchdog_auto_repin_proxy,
                _ => &mut next.one_profile_at_a_time,
            };
            let changed = *slot != b;
            *slot = b;
            changed.then(|| format!("{key}: {}", if b { "on" } else { "off" }))
        }
        "theme" => {
            let t = value.as_str().filter(|t| matches!(*t, "dark" | "light")).ok_or("theme must be \"dark\" or \"light\"")?;
            let changed = next.theme != t;
            next.theme = t.into();
            changed.then(|| format!("theme: {t}"))
        }
        "watchdog_expected_city" => {
            // Empty = no city check (any healthy exit is fine).
            let v = value.as_str().map(str::trim).ok_or("city must be text")?;
            if v.chars().any(|c| c.is_control()) { return Err("city must not contain control characters".into()); }
            let v: String = v.chars().take(80).collect();
            let changed = next.watchdog_expected_city != v;
            next.watchdog_expected_city = v.clone();
            changed.then(|| format!("expected city: {}", if v.is_empty() { "(any)" } else { v.as_str() }))
        }
        "vpn_provider" => {
            let v = value.as_str().filter(|v| vpn::provider_ok(v)).ok_or("vpn_provider must be \"off\", \"mullvad\" or \"generic\"")?;
            let changed = next.vpn_provider != v;
            next.vpn_provider = v.into();
            changed.then(|| format!("VPN provider: {v}"))
        }
        "ram_cap_mb" | "cpu_cap_pct" | "net_kbps" => {
            let (max, slot, unit) = match key.as_str() {
                "ram_cap_mb" => (RAM_CAP_MAX, &mut next.ram_cap_mb, "MB"),
                "cpu_cap_pct" => (CPU_CAP_MAX, &mut next.cpu_cap_pct, "%"),
                _ => (NET_KBPS_MAX, &mut next.net_kbps, "kbit/s"),
            };
            let n = clamp_limit(&value, max, &key)?;
            let changed = *slot != n;
            *slot = n;
            changed.then(|| if n == 0 { format!("{key}: off") } else { format!("{key}: {n} {unit}") })
        }
        "watchdog_pin" => {
            let v = value.as_str().filter(|v| crate::validate::valid_location(v)).ok_or("pin must look like us-nyc-wg-003")?;
            let changed = next.watchdog_pin != v;
            next.watchdog_pin = v.to_string();
            changed.then(|| format!("pin: {v}"))
        }
        "encrypt_profiles" => {
            let b = value.as_bool().ok_or("encrypt_profiles must be true/false")?;
            let changed = next.encrypt_profiles != b;
            next.encrypt_profiles = b;
            changed.then(|| format!("profile encryption at rest: {}", if b { "on" } else { "off" }))
        }
        "mcp_enabled" => {
            let b = value.as_bool().ok_or("mcp_enabled must be true/false")?;
            let changed = next.mcp_enabled != b;
            next.mcp_enabled = b;
            changed.then(|| format!("MCP server: {}", if b { "on" } else { "off" }))
        }
        "mcp_port" => {
            let n = value.as_u64().filter(|n| crate::mcp::port_ok(*n as i64)).ok_or("mcp_port must be 1024-65535")?;
            let changed = next.mcp_port as u64 != n;
            next.mcp_port = n as u16;
            changed.then(|| format!("MCP port: {n}"))
        }
        "mcp_token" => {
            let t = value.as_str().ok_or("mcp_token must be text")?;
            if !t.is_empty() && (t.len() != 64 || !t.bytes().all(|c| c.is_ascii_hexdigit())) {
                return Err("mcp_token must be 64 hex characters".into());
            }
            let changed = next.mcp_token != t;
            next.mcp_token = t.to_string();
            changed.then(|| "MCP token rotated".to_string())
        }
        "quick_presets" => {
            let presets = clean_presets(&value)?;
            let changed = next.quick_presets != presets;
            next.quick_presets = presets;
            if !next.quick_presets.iter().any(|p| p.id == next.quick_preset_id) {
                next.quick_preset_id = next.quick_presets[0].id.clone();
            }
            changed.then(|| format!("quick presets: {}", next.quick_presets.len()))
        }
        "quick_preset_id" => {
            let id = value.as_str().filter(|id| next.quick_presets.iter().any(|p| p.id == *id))
                .ok_or("quick_preset_id must name an existing preset")?;
            let changed = next.quick_preset_id != id;
            next.quick_preset_id = id.to_string();
            changed.then(|| format!("quick preset selected: {id}"))
        }
        _ => return Err("unknown setting".into()),
    };
    // Re-write the profile store in the new format right away (store lock held). The JSON is
    // carried over as-is; if the settings write then fails, the old bytes are put back.
    let mut store_before = None;
    if key == "encrypt_profiles" && state.dirs.profiles().exists() {
        let path = state.dirs.profiles();
        let old = fs::read(&path).map_err(|e| format!("profiles.json: {e}"))?;
        let list: Value = vault::load(&path, true)?;
        vault::save(&path, &list, next.encrypt_profiles)?;
        store_before = Some((path, old));
    }
    if let Err(e) = write_json(&state.dirs.settings(), &next) {
        if let Some((path, old)) = store_before { let _ = fs::write(path, old); }
        return Err(e);
    }
    *s = next;
    {
        let mut wd = state.watchdog.lock().unwrap();
        wd.auto_repin = s.watchdog_auto_repin_relay;
        wd.auto_repin_proxy = s.watchdog_auto_repin_proxy;
        wd.check = s.watchdog_check;
        if wd.provider != s.vpn_provider {
            *wd = Wdog { provider: s.vpn_provider.clone(), expected: s.watchdog_expected_city.clone(), auto_repin: s.watchdog_auto_repin_relay, auto_repin_proxy: s.watchdog_auto_repin_proxy, check: s.watchdog_check, stale: true, ..Default::default() };
        } else {
            wd.expected = s.watchdog_expected_city.clone();
        }
    }
    if let Some(c) = changed { hist(state, "settings", None, &c); }
    Ok(s.clone())
}

#[tauri::command]
pub fn watchdog_state(state: State<'_, AppState>) -> Wdog { state.watchdog.lock().unwrap().clone() }

fn settings_now(state: &AppState) -> Settings { state.settings.lock().unwrap().clone() }

#[tauri::command]
pub fn quick_preset_list(state: State<'_, AppState>) -> Value {
    let s = settings_now(&state);
    serde_json::json!({"presets": s.quick_presets, "selectedId": s.quick_preset_id})
}

pub(crate) fn select_quick_preset(state: &AppState, id: &str) -> Result<Settings, String> {
    apply_setting(state, "quick_preset_id", Value::String(id.to_string()))
}

#[tauri::command]
pub fn quick_preset_select(state: State<'_, AppState>, id: String) -> Result<Settings, String> {
    select_quick_preset(&state, &id)
}

#[tauri::command]
pub fn quick_preset_rename(state: State<'_, AppState>, id: String, name: String) -> Result<Settings, String> {
    let name = trim_name(&name)?;
    let s = settings_now(&state);
    let mut list = s.quick_presets;
    let preset = list.iter_mut().find(|p| p.id == id).ok_or("quick preset not found")?;
    preset.name = name;
    apply_setting(&state, "quick_presets", serde_json::to_value(list).map_err(|e| e.to_string())?)
}

pub(crate) fn delete_quick_preset(state: &AppState, id: &str) -> Result<Settings, String> {
    let s = settings_now(state);
    if s.quick_presets.len() <= 1 { return Err("the last quick preset cannot be deleted".into()); }
    let mut list = s.quick_presets;
    let before = list.len();
    list.retain(|p| p.id != id);
    if list.len() == before { return Err("quick preset not found".into()); }
    apply_setting(state, "quick_presets", serde_json::to_value(list).map_err(|e| e.to_string())?)
}

#[tauri::command]
pub fn quick_preset_delete(state: State<'_, AppState>, id: String) -> Result<Settings, String> {
    delete_quick_preset(&state, &id)
}

/// New preset seeded from `from` (or the selected one); fields are copied, not linked.
#[tauri::command]
pub fn quick_preset_create(state: State<'_, AppState>, from: Option<String>) -> Result<Settings, String> {
    let s = settings_now(&state);
    let source = from.as_deref().filter(|id| !id.is_empty()).unwrap_or(&s.quick_preset_id);
    let from_preset = s.quick_presets.iter().find(|p| p.id == source).ok_or("quick preset not found")?.clone();
    let mut list = s.quick_presets;
    let name = next_preset_name(&list, &format!("{} copy", from_preset.name));
    list.push(QuickPreset { id: free_preset_id(&list), name, fields: from_preset.fields });
    apply_setting(&state, "quick_presets", serde_json::to_value(list).map_err(|e| e.to_string())?)
}

/// Capture a profile's whitelisted fields under a prompted preset name.
#[tauri::command]
pub fn quick_preset_save(state: State<'_, AppState>, profile_id: String, name: String) -> Result<Settings, String> {
    let name = trim_name(&name)?;
    let prof = find_profile(&state, &profile_id)?;
    let full = serde_json::to_value(&prof).map_err(|e| e.to_string())?;
    let snap: serde_json::Map<String, Value> =
        PRESET_FIELDS.iter().filter_map(|k| full.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    let fields = clean_preset_fields(&snap)?;
    let s = settings_now(&state);
    let mut list = s.quick_presets;
    let name = next_preset_name(&list, &name);
    list.push(QuickPreset { id: free_preset_id(&list), name, fields });
    apply_setting(&state, "quick_presets", serde_json::to_value(list).map_err(|e| e.to_string())?)
}

/// Header Quick button: selected preset fields, then the generated/overridden name and folder.
pub(crate) fn quick_create_profile(state: &AppState, name: Option<String>, folder_id: Option<String>) -> Result<ProfileView, String> {
    let s = settings_now(state);
    let name = match name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => next_quick_name(state),
    };
    let data = quick_create_data(&s, &name, folder_id.as_deref())?;
    create_profile(state, data)
}

#[tauri::command]
pub fn profiles_quick_create(state: State<'_, AppState>, name: Option<String>, folder_id: Option<String>) -> Result<ProfileView, String> {
    quick_create_profile(&state, name, folder_id)
}

#[tauri::command]
pub fn watchdog_repin(app: AppHandle, state: State<'_, AppState>) -> Result<Value, String> {
    let _g = state.g();
    let (pin, provider) = { let s = state.settings.lock().unwrap(); (s.watchdog_pin.clone(), s.vpn_provider.clone()) };
    if !vpn::can_repin(&provider) {
        return Err("re-pin needs the Mullvad provider — switch vpn_provider to \"mullvad\" or change the exit in your VPN app".into());
    }
    let out = match engines::repin(&pin) {
        Ok(o) => o,
        Err(e) => {
            hist(&state, "repin", None, &format!("manual → {pin}: failed — {e}"));
            return Err(e);
        }
    };
    *state.last_repin.lock().unwrap() = Instant::now();
    state.watchdog.lock().unwrap().last_repin = Some(now_string());
    hist(&state, "repin", None, &format!("manual → {pin}: ok — {out}"));
    notify(&app, "info", &format!("Exit re-pinned to {pin}"), &out.chars().take(200).collect::<String>());
    Ok(serde_json::json!({"ok": true, "output": out}))
}

#[tauri::command]
pub fn notifications_list(state: State<'_, AppState>) -> Vec<Notif> { state.notifs.lock().unwrap().clone() }

/// Marks one notification read (id given) or all of them.
#[tauri::command]
pub fn notifications_read(state: State<'_, AppState>, id: Option<String>) -> Result<Value, String> {
    let mut list = state.notifs.lock().unwrap();
    match id.as_deref().filter(|i| !i.is_empty()) {
        Some(i) => list.iter_mut().find(|n| n.id == i).ok_or("notification not found")?.read = true,
        None => for n in list.iter_mut() { n.read = true; },
    }
    let _ = write_json(&state.dirs.notifications(), &*list);
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command]
pub fn notifications_dismiss(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let mut list = state.notifs.lock().unwrap();
    let before = list.len();
    list.retain(|n| n.id != id);
    if list.len() == before { return Err("notification not found".into()); }
    write_json(&state.dirs.notifications(), &*list)?;
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> Value {
    serde_json::json!({"version": app.package_info().version.to_string(), "dataDir": state.dirs.root.display().to_string()})
}

fn zip_put<W: Write + std::io::Seek>(z: &mut zip::ZipWriter<W>, name: &str, body: &[u8], opt: zip::write::SimpleFileOptions) -> Result<(), String> {
    z.start_file(name, opt).map_err(|e| e.to_string())?;
    z.write_all(body).map_err(|e| e.to_string())
}

/// Bundle of local state for bug reports: versions, engine states, settings, history tail and logs.
#[tauri::command]
pub fn app_diagnostics(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let dir = state.dirs.root.join("diagnostics");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("diagnostics-{}.zip", now_string().replace([':', ' '], "-")));
    let mut z = zip::ZipWriter::new(fs::File::create(&path).map_err(|e| e.to_string())?);
    let opt = zip::write::SimpleFileOptions::default();

    #[cfg(windows)]
    let webview = Command::new("reg")
        .args(["query", r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "/v", "pv"])
        .output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    #[cfg(not(windows))]
    let webview = String::new();
    let info = format!(
        "version: {}\nos: {} {}\ndata: {}\nwebview2: {}\nengines: {}\n",
        app.package_info().version, std::env::consts::OS, std::env::consts::ARCH,
        state.dirs.root.display(), webview.replace('\n', " "),
        serde_json::to_string(&engines::discover(Some(&state.dirs.root))).unwrap_or_default(),
    );
    zip_put(&mut z, "info.txt", info.as_bytes(), opt)?;
    if let Ok(s) = fs::read(state.dirs.settings()) { zip_put(&mut z, "settings.json", &s, opt)?; }
    let mut hist = read_list::<HistEvent>(&state.dirs.history());
    if hist.len() > 200 { hist.drain(..hist.len() - 200); }
    zip_put(&mut z, "history.json", serde_json::to_string_pretty(&hist).unwrap_or_default().as_bytes(), opt)?;
    if let Ok(entries) = fs::read_dir(state.dirs.logs()) {
        for entry in entries.flatten().take(20) {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("log") { continue; }
            if let Ok(text) = fs::read_to_string(&p) {
                let lines: Vec<&str> = text.lines().collect();
                let tail = lines[lines.len().saturating_sub(300)..].join("\n");
                zip_put(&mut z, &format!("logs/{}", entry.file_name().to_string_lossy()), tail.as_bytes(), opt)?;
            }
        }
    }
    for name in ["startup.log", "panic.log"] {
        if let Ok(text) = fs::read_to_string(dir.join(name)) { zip_put(&mut z, name, text.as_bytes(), opt)?; }
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/* ------------- templates ------------- */

fn templates(state: &AppState) -> Vec<Template> {
    read_list::<Template>(&state.dirs.templates())
        .into_iter()
        .filter(|t| valid_id(&t.id))
        .map(|mut t| { t.fields.retain(|k, _| TEMPLATE_FIELDS.contains(&k.as_str())); t })
        .collect()
}

/// Whitelisted fingerprint/hardware fields, validated the same way as profile fields.
fn clean_template_fields(raw: &serde_json::Map<String, Value>) -> Result<serde_json::Map<String, Value>, String> {
    let picked: serde_json::Map<String, Value> =
        raw.iter().filter(|(k, _)| TEMPLATE_FIELDS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut p = default_profile();
    apply_patch(&mut p, &Value::Object(picked.clone()))?;
    let full = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    Ok(picked.keys().filter_map(|k| full.get(k).map(|v| (k.clone(), v.clone()))).collect())
}

#[tauri::command]
pub fn templates_list(state: State<'_, AppState>) -> Vec<Template> { templates(&state) }

#[tauri::command]
pub fn templates_delete(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let _g = state.g();
    let mut list = templates(&state);
    let before = list.len();
    list.retain(|t| t.id != id);
    if list.len() == before { return Err("template not found".into()); }
    write_json(&state.dirs.templates(), &list)?;
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command]
pub fn profiles_save_template(state: State<'_, AppState>, id: String, name: String) -> Result<Template, String> {
    let name = trim_name(&name)?;
    let _g = state.g();
    let prof = find_profile(&state, &id)?;
    let full = serde_json::to_value(&prof).map_err(|e| e.to_string())?;
    let snap: serde_json::Map<String, Value> =
        TEMPLATE_FIELDS.iter().filter_map(|k| full.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    let t = Template { id: new_id(), name, fields: clean_template_fields(&snap)? };
    let mut list = templates(&state);
    list.push(t.clone());
    write_json(&state.dirs.templates(), &list)?;
    Ok(t)
}

#[tauri::command]
pub fn profiles_from_template(state: State<'_, AppState>, template_id: String, name: String) -> Result<ProfileView, String> {
    let name = trim_name(&name)?;
    let p = {
        let _g = state.g();
        let tpl = templates(&state).into_iter().find(|t| t.id == template_id).ok_or("template not found")?;
        let mut p = default_profile();
        apply_patch(&mut p, &Value::Object(clean_template_fields(&tpl.fields).map_err(|e| format!("template: {e}"))?))?;
        p.name = name;
        p.id = new_id();
        let mut list = load_profiles(&state)?;
        list.push(p.clone());
        save_profiles(&state, &list)?;
        hist(&state, "template-apply", Some(&p), &format!("created from template “{}”", tpl.name));
        p
    };
    Ok(view(&state, p))
}

#[tauri::command]
pub fn profiles_apply_template(state: State<'_, AppState>, id: String, template_id: String) -> Result<ProfileView, String> {
    let out = {
        let _g = state.g();
        let tpl = templates(&state).into_iter().find(|t| t.id == template_id).ok_or("template not found")?;
        let fields = clean_template_fields(&tpl.fields).map_err(|e| format!("template: {e}"))?;
        let mut list = load_profiles(&state)?;
        let p = list.iter_mut().find(|p| p.id == id).ok_or("profile not found")?;
        apply_patch(p, &Value::Object(fields))?;
        let out = p.clone();
        save_profiles(&state, &list)?;
        hist(&state, "template-apply", Some(&out), &format!("applied template “{}”", tpl.name));
        out
    };
    Ok(view(&state, out))
}

/* ------------- libraries ------------- */

fn lib_view(kind: &str, items: Vec<LibItem>) -> Vec<LibItem> {
    items.into_iter().map(|mut x| { x.kind = kind.to_string(); x }).collect()
}

/// Validated fields of a library item (create: `current` None, everything required but order).
fn clean_lib_item(kind: &str, data: &Value, current: Option<&LibItem>) -> Result<LibItem, String> {
    if !data.is_object() { return Err("data must be an object".into()); }
    let mut it = current.cloned().unwrap_or(LibItem {
        id: String::new(), kind: String::new(), name: String::new(), url: String::new(), main_website: "all".into(), order: -1,
    });
    if current.is_none() || data.get("name").is_some() {
        it.name = lib_name(data.get("name").and_then(|v| v.as_str()).unwrap_or(""))?;
    }
    if current.is_none() || data.get("url").is_some() {
        it.url = lib_url(kind, data.get("url").and_then(|v| v.as_str()).unwrap_or(""))?;
    }
    if let Some(v) = data.get("mainWebsite") {
        let mw = v.as_str().filter(|m| main_website_ok(m))
            .ok_or_else(|| MAIN_WEBSITE_ERR.to_string())?;
        it.main_website = mw.into();
    }
    if let Some(v) = data.get("order") {
        let o = v.as_i64().filter(|_| !v.is_f64()).ok_or("order must be an integer")?;
        if !(0..=LIB_ORDER_MAX).contains(&o) { return Err(format!("order must be 0-{LIB_ORDER_MAX}")); }
        it.order = o;
    }
    it.kind = String::new();
    Ok(it)
}

#[tauri::command]
pub fn library_list(state: State<'_, AppState>, kind: String) -> Result<Vec<LibItem>, String> {
    let kind = lib_kind(&kind)?;
    let _g = state.g();
    Ok(lib_view(kind, library::sorted(library::load(&state.dirs, kind))))
}

#[tauri::command]
pub fn library_create(state: State<'_, AppState>, kind: String, data: Value) -> Result<LibItem, String> {
    let kind = lib_kind(&kind)?;
    let _g = state.g();
    let mut items = library::load(&state.dirs, kind);
    if items.len() >= library::LIB_MAX_ITEMS { return Err(format!("library is full ({} items)", library::LIB_MAX_ITEMS)); }
    let mut it = clean_lib_item(kind, &data, None)?;
    if it.order < 0 { it.order = (items.iter().map(|x| x.order).max().unwrap_or(-1) + 1).clamp(0, LIB_ORDER_MAX); }
    it.id = new_id();
    items.push(it.clone());
    write_json(&state.dirs.library(kind), &items)?;
    it.kind = kind.into();
    Ok(it)
}

#[tauri::command]
pub fn library_update(state: State<'_, AppState>, kind: String, id: String, data: Value) -> Result<LibItem, String> {
    let kind = lib_kind(&kind)?;
    let _g = state.g();
    let mut items = library::load(&state.dirs, kind);
    let idx = items.iter().position(|x| x.id == id).ok_or("item not found")?;
    let it = clean_lib_item(kind, &data, Some(&items[idx]))?;
    items[idx] = it.clone();
    write_json(&state.dirs.library(kind), &items)?;
    Ok(LibItem { kind: kind.into(), ..it })
}

#[tauri::command]
pub fn library_delete(state: State<'_, AppState>, kind: String, id: String) -> Result<Value, String> {
    let kind = lib_kind(&kind)?;
    let _g = state.g();
    let mut items = library::load(&state.dirs, kind);
    let before = items.len();
    items.retain(|x| x.id != id);
    if items.len() == before { return Err("item not found".into()); }
    write_json(&state.dirs.library(kind), &items)?;
    Ok(serde_json::json!({"ok": true}))
}

/// Items a profile with this mainWebsite receives at start (same rule as the launcher).
#[tauri::command]
pub fn library_match(state: State<'_, AppState>, main_website: String) -> Result<Value, String> {
    let mw = if main_website.is_empty() { "none" } else { main_website.as_str() };
    if !main_website_ok(mw) { return Err(MAIN_WEBSITE_ERR.to_string()); }
    let _g = state.g();
    let mut out = serde_json::Map::new();
    for kind in LIB_KINDS {
        let items = lib_view(kind, library::match_items(&library::load(&state.dirs, kind), mw));
        out.insert(kind.into(), serde_json::to_value(items).map_err(|e| e.to_string())?);
    }
    Ok(Value::Object(out))
}

/* ------------- trash ------------- */

fn load_trash(state: &AppState) -> Vec<TrashRec> {
    read_list::<TrashRec>(&state.dirs.trash()).into_iter().filter(|t| valid_id(&t.profile.id)).collect()
}

/// Drop records older than 30 days (one JSON read when nothing is due). Never fails.
fn trash_autopurge(app: &AppHandle) {
    let state = app.state::<AppState>();
    let cutoff = now() - TRASH_TTL_S;
    let (old, doomed) = {
        let _g = state.g();
        let (old, keep): (Vec<TrashRec>, Vec<TrashRec>) =
            load_trash(&state).into_iter().partition(|t| t.deleted_at > 0.0 && t.deleted_at < cutoff);
        if old.is_empty() || write_json(&state.dirs.trash(), &keep).is_err() { return; }
        let doomed: Vec<Option<PathBuf>> = old.iter().filter(|t| t.data_kept)
            .map(|t| stage_out(&state.dirs.trashdata().join(&t.profile.id))).collect();
        (old, doomed)
    };
    for d in doomed { rm_staged(d); }
    for t in &old { hist(&state, "purge", Some(&t.profile), "auto-purged after 30 days in trash"); }
    let names = old.iter().map(|t| t.profile.name.as_str()).collect::<Vec<_>>().join(", ");
    notify(app, "info", &format!("Trash: {} profile(s) purged after 30 days", old.len()), &names);
}

#[tauri::command(async)]
pub fn trash_list(app: AppHandle, state: State<'_, AppState>) -> Vec<TrashView> {
    trash_autopurge(&app);
    let mut items: Vec<TrashView> = load_trash(&state).into_iter().map(|t| TrashView {
        name: if t.profile.name.is_empty() { t.profile.id.clone() } else { t.profile.name.clone() },
        id: t.profile.id, deleted_at: t.deleted_at, data_kept: t.data_kept,
    }).collect();
    items.sort_by(|a, b| b.deleted_at.total_cmp(&a.deleted_at));
    items
}

#[tauri::command(async)]
pub fn trash_restore(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<ProfileView, String> {
    trash_autopurge(&app);
    let (prof, moved, missing, cleared) = {
        let _g = state.g();
        let mut trash = load_trash(&state);
        let idx = trash.iter().position(|t| t.profile.id == id).ok_or("not in trash")?;
        let mut list = load_profiles(&state)?;
        if list.iter().any(|p| p.id == id) { return Err("conflict: a profile with this id already exists".into()); }
        let rec = trash[idx].clone();
        let (src, dst) = (state.dirs.trashdata().join(&id), state.dirs.profiledata().join(&id));
        let (mut moved, mut missing) = (false, false);
        if rec.data_kept {
            if src.is_dir() {
                if dst.exists() { return Err("conflict: profiledata already has a folder for this id".into()); }
                fs::rename(&src, &dst).map_err(|e| format!("could not move data back: {e}"))?;
                moved = true;
            } else {
                missing = true;
            }
        }
        let mut prof = rec.profile;
        let cleared = clear_dangling(&state, &mut prof);
        list.push(prof.clone());
        if let Err(e) = save_profiles(&state, &list) {
            if moved { let _ = fs::rename(&dst, &src); }
            return Err(format!("restore failed: {e}"));
        }
        trash.remove(idx);
        let _ = write_json(&state.dirs.trash(), &trash);
        (prof, moved, missing, cleared)
    };
    let mut detail = String::from("restored from trash");
    if moved { detail.push_str(" with its data"); }
    if missing { detail.push_str(" (trashed data missing)"); }
    if !cleared.is_empty() { detail.push_str(&format!("; cleared dangling {}", cleared.join(", "))); }
    hist(&state, "restore", Some(&prof), &detail);
    Ok(view(&state, prof))
}

#[tauri::command(async)]
pub fn trash_purge(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let (rec, doomed) = {
        let _g = state.g();
        let mut trash = load_trash(&state);
        let idx = trash.iter().position(|t| t.profile.id == id).ok_or("not in trash")?;
        let rec = trash.remove(idx);
        write_json(&state.dirs.trash(), &trash)?;
        (rec, stage_out(&state.dirs.trashdata().join(&id))) // trashedata only: a live profile never lives here
    };
    let left = rm_staged(doomed);
    hist(&state, "purge", Some(&rec.profile), if rec.data_kept { "deleted forever from trash with its data" } else { "deleted forever from trash" });
    Ok(serde_json::json!({"ok": true, "dataLeft": left}))
}

/* ------------- history ------------- */

#[tauri::command]
pub fn history_list(state: State<'_, AppState>, profile: Option<String>, limit: Option<i64>) -> Result<Vec<HistEvent>, String> {
    let profile = profile.filter(|p| !p.is_empty());
    if let Some(p) = &profile { if !valid_id(p) { return Err("bad profile id".into()); } }
    let limit = limit.unwrap_or(100);
    if !(1..=200).contains(&limit) { return Err("limit must be 1-200".into()); }
    let items: Vec<HistEvent> = { let _h = state.hist_lock.lock().unwrap_or_else(|e| e.into_inner()); read_list(&state.dirs.history()) };
    Ok(items.into_iter().enumerate().rev()
        .filter(|(_, e)| profile.as_ref().map_or(true, |p| e.profile_id.as_ref() == Some(p)))
        .take(limit as usize)
        .map(|(i, mut e)| { if e.id.is_empty() { e.id = format!("h{i}-{}", e.ts as i64); } e })
        .collect())
}

#[tauri::command]
pub fn history_clear(state: State<'_, AppState>) -> Result<Value, String> {
    let _h = state.hist_lock.lock().unwrap_or_else(|e| e.into_inner());
    write_json(&state.dirs.history(), &Vec::<HistEvent>::new())?;
    Ok(serde_json::json!({"ok": true}))
}

/* ------------- cookies backup / restore ------------- */

fn backup_entry(path: &Path) -> Option<CookieBackup> {
    let meta = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    Some(CookieBackup { file: path.file_name()?.to_string_lossy().into_owned(), bytes: meta.len(), mtime: mtime_secs(&meta) })
}

#[tauri::command]
pub fn cookies_backups(state: State<'_, AppState>, id: String) -> Result<Vec<CookieBackup>, String> {
    if !valid_id(&id) { return Err("bad profile id".into()); }
    let mut items: Vec<CookieBackup> = fs::read_dir(state.dirs.backups().join(&id))
        .map(|rd| rd.flatten()
            .filter(|e| backup_name_ok(&e.file_name().to_string_lossy()))
            .filter_map(|e| backup_entry(&e.path()))
            .collect())
        .unwrap_or_default();
    items.sort_by(|a, b| b.file.cmp(&a.file));
    Ok(items)
}

fn sqlite_copy(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::metadata(src).map_err(|e| e.to_string())?.len() == 0 { return Err("cookie db is empty".into()); }
    let s = rusqlite::Connection::open(src).map_err(|e| e.to_string())?;
    s.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let mut t = rusqlite::Connection::open(dst).map_err(|e| e.to_string())?;
    let backup = rusqlite::backup::Backup::new(&s, &mut t).map_err(|e| e.to_string())?;
    let res = backup.run_to_completion(512, Duration::from_millis(10), None).map_err(|e| e.to_string());
    drop(backup);
    res
}

/// Consistent copy of cookies.sqlite via the SQLite online-backup API.
#[tauri::command(async)]
pub fn cookies_export(state: State<'_, AppState>, id: String) -> Result<CookieBackup, String> {
    let prof = find_profile(&state, &id)?;
    let src = state.dirs.profiledata().join(&id).join("cookies.sqlite");
    if !src.is_file() { return Err("not found: nothing to export yet — open the profile once".into()); }
    let _busy = reserve(&state, &id, "cookie export")?;
    let dir = state.dirs.backups().join(&id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (name, dst, tmp) = (0..20)
        .map(|_| { let n = format!("{}-cookies-{}.sqlite", file_stamp(), hex4()); (n.clone(), dir.join(&n), dir.join(format!("{n}.tmp"))) })
        .find(|(_, d, t)| !d.exists() && !t.exists())
        .ok_or("could not pick a unique backup name")?;
    let res = sqlite_copy(&src, &tmp).and_then(|_| fs::rename(&tmp, &dst).map_err(|e| e.to_string()));
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("export failed: {e}"));
    }
    hist(&state, "export", Some(&prof), &format!("cookies → {name}"));
    backup_entry(&dst).ok_or_else(|| "export failed: backup vanished".to_string())
}

#[tauri::command(async)]
pub fn cookies_import(state: State<'_, AppState>, id: String, file: String) -> Result<Value, String> {
    let prof = find_profile(&state, &id)?;
    if !backup_name_ok(&file) { return Err("bad backup name".into()); }
    let src = state.dirs.backups().join(&id).join(&file);
    if backup_entry(&src).is_none() { return Err("backup not found".into()); }
    let mut head = [0u8; 16];
    let is_db = fs::File::open(&src).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"SQLite format 3\0";
    if !is_db { return Err("backup is not a SQLite database".into()); }
    let _busy = reserve(&state, &id, "cookie import")?;
    let target = state.dirs.profiledata().join(&id);
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let staged = target.join(".cookies.sqlite.tmp");
    let res = fs::copy(&src, &staged).and_then(|_| fs::rename(&staged, target.join("cookies.sqlite")));
    if let Err(e) = res {
        let _ = fs::remove_file(&staged);
        return Err(format!("restore failed: {e}"));
    }
    for side in ["cookies.sqlite-wal", "cookies.sqlite-shm"] { let _ = fs::remove_file(target.join(side)); }
    hist(&state, "import", Some(&prof), &format!("cookies ← {file}"));
    Ok(serde_json::json!({"ok": true}))
}

/* ------------- profile archives (zip export / import) ------------- */

fn archive_dirs(state: &AppState) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(state.dirs.backups())
        .map(|rd| rd.flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .filter_map(|e| { let n = e.file_name().to_string_lossy().into_owned(); archive_dir_ok(&n).then(|| (n, e.path())) })
            .collect())
        .unwrap_or_default();
    out.sort();
    out
}

fn archive_entry(dir: &str, path: &Path, names: &HashMap<String, String>) -> Option<ArchiveItem> {
    let meta = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    Some(ArchiveItem {
        dir: dir.into(), file: path.file_name()?.to_string_lossy().into_owned(), bytes: meta.len(),
        mtime: mtime_secs(&meta), profile_name: names.get(dir).cloned(),
    })
}

#[tauri::command]
pub fn archive_list(state: State<'_, AppState>) -> Vec<ArchiveItem> {
    let _ = fs::create_dir_all(state.dirs.backups().join(IMPORT_DIR));
    let names: HashMap<String, String> = profiles(&state).into_iter().map(|p| (p.id, p.name)).collect();
    let mut items: Vec<ArchiveItem> = Vec::new();
    for (dir, path) in archive_dirs(&state) {
        if let Ok(rd) = fs::read_dir(&path) {
            items.extend(rd.flatten()
                .filter(|e| archive_name_ok(&e.file_name().to_string_lossy()))
                .filter_map(|e| archive_entry(&dir, &e.path(), &names)));
        }
    }
    items.sort_by(|a, b| b.mtime.total_cmp(&a.mtime));
    items
}

fn zip_tree(zw: &mut zip::ZipWriter<fs::File>, root: &Path, dir: &Path, files: &mut usize) -> Result<(), String> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let ft = e.file_type().map_err(|e| e.to_string())?;
        if ft.is_symlink() { continue; } // junctions included
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
        let path = e.path();
        if ft.is_dir() {
            if !ARCHIVE_SKIP_DIRS.contains(&name.as_str()) { zip_tree(zw, root, &path, files)?; }
            continue;
        }
        if !ft.is_file() || name.ends_with(".sqlite-wal") || name.ends_with(".sqlite-shm") || ARCHIVE_SKIP_FILES.contains(&name.as_str()) {
            continue;
        }
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?
            .components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6))
            .large_file(size >= u32::MAX as u64);
        zw.start_file(format!("data/{rel}"), opts).map_err(|e| e.to_string())?;
        let mut f = fs::File::open(&path).map_err(|e| format!("{rel}: {e}"))?;
        std::io::copy(&mut f, zw).map_err(|e| format!("{rel}: {e}"))?;
        *files += 1;
    }
    Ok(())
}

fn write_archive(prof: &Profile, data_root: &Path, with_data: bool, out: &Path) -> Result<usize, String> {
    let mut files = 0usize;
    let mut meta = serde_json::to_value(prof).map_err(|e| e.to_string())?;
    if let Some(o) = meta.as_object_mut() { for k in ARCHIVE_DROP { o.remove(k); } }
    let mut zw = zip::ZipWriter::new(fs::File::create(out).map_err(|e| e.to_string())?);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zw.start_file("profile.json", opts).map_err(|e| e.to_string())?;
    zw.write_all(serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
    if with_data && data_root.is_dir() { zip_tree(&mut zw, data_root, data_root, &mut files)?; }
    zw.finish().map_err(|e| e.to_string())?;
    Ok(files)
}

/// Zip of profile.json (no id / password fields) plus, optionally, the data dir.
#[tauri::command(async)]
pub fn archive_export(state: State<'_, AppState>, id: String, data: Option<bool>) -> Result<ArchiveItem, String> {
    let with_data = data.unwrap_or(false);
    let prof = find_profile(&state, &id)?;
    let _busy = reserve(&state, &id, "export")?;
    let dir = state.dirs.backups().join(&id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (name, dst, tmp) = (0..20)
        .map(|_| { let n = format!("{}-{}-archive.zip", file_stamp(), hex4()); (n.clone(), dir.join(&n), dir.join(format!("{n}.tmp"))) })
        .find(|(_, d, t)| !d.exists() && !t.exists())
        .ok_or("could not pick a unique archive name")?;
    let res = write_archive(&prof, &state.dirs.profiledata().join(&id), with_data, &tmp)
        .and_then(|n| fs::rename(&tmp, &dst).map(|_| n).map_err(|e| e.to_string()));
    let files = match res {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return Err(format!("export failed: {e}"));
        }
    };
    hist(&state, "export", Some(&prof), &format!("archive {name}{}", if with_data { format!(" with data ({files} files)") } else { " (settings only)".into() }));
    let names: HashMap<String, String> = [(prof.id.clone(), prof.name.clone())].into();
    archive_entry(&id, &dst, &names).ok_or_else(|| "export failed: archive vanished".to_string())
}

struct ArchivePlan { profile: Profile, members: Vec<(usize, String, u64)>, cleared: Vec<&'static str> }

fn read_archive(state: &AppState, za: &mut zip::ZipArchive<fs::File>) -> Result<ArchivePlan, String> {
    if za.len() > ARCHIVE_MAX_ENTRIES { return Err("too many entries".into()); }
    let mut total: u64 = 0;
    let mut meta: Option<(usize, u64)> = None;
    let mut members = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..za.len() {
        let e = za.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = std::str::from_utf8(e.name_raw()).map_err(|_| "unsafe path in archive (not UTF-8)".to_string())?.to_string();
        if !safe_member(&name) || e.enclosed_name().is_none() {
            return Err(format!("unsafe path in archive: {}", name.chars().take(80).collect::<String>()));
        }
        if e.unix_mode().map_or(false, |m| m & 0o170000 == 0o120000) { return Err("symlinks are not allowed".into()); }
        if !seen.insert(name.to_ascii_lowercase()) { return Err("duplicate entry in archive".into()); }
        total = total.saturating_add(e.size());
        if name == "profile.json" {
            meta = Some((i, e.size()));
        } else if let Some(rel) = name.strip_prefix("data/") {
            if !e.is_dir() && !rel.is_empty() { members.push((i, rel.to_string(), e.size())); }
        }
    }
    if total > ARCHIVE_MAX_BYTES { return Err("archive is too large".into()); }
    let (mi, _) = meta.filter(|(_, s)| *s <= ARCHIVE_META_MAX).ok_or("profile.json missing or too large")?;
    let mut raw = String::new();
    za.by_index(mi).map_err(|e| e.to_string())?.take(ARCHIVE_META_MAX + 1).read_to_string(&mut raw)
        .map_err(|e| format!("profile.json: {e}"))?;
    if raw.len() as u64 > ARCHIVE_META_MAX { return Err("profile.json missing or too large".into()); }
    let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("profile.json: {e}"))?;
    let obj = parsed.as_object().ok_or("profile.json must be an object")?;
    let fields: serde_json::Map<String, Value> =
        obj.iter().filter(|(k, _)| IMPORT_KEYS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let mut fields = fields;
    let base: String = fields.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().chars().take(49).collect();
    let mut engine_reset = false;
    if fields.get("engine").and_then(|v| v.as_str()) == Some("custom")
        && custom_exe_ok(fields.get("customExe").and_then(|v| v.as_str()).unwrap_or("")).is_err() {
        fields.insert("engine".into(), "mullvad".into());
        fields.remove("customExe");
        engine_reset = true;
    }
    let mut p = default_profile();
    apply_patch(&mut p, &Value::Object(fields)).map_err(|e| format!("profile.json: {e}"))?;
    p.name = format!("{} (imported)", if base.trim().is_empty() { "profile" } else { base.trim() });
    let mut cleared = clear_dangling(state, &mut p);
    if engine_reset { cleared.push("engine (custom exe missing)"); }
    Ok(ArchivePlan { profile: p, members, cleared })
}

fn extract_members(za: &mut zip::ZipArchive<fs::File>, members: &[(usize, String, u64)], staged: &Path) -> Result<usize, String> {
    let mut written: u64 = 0;
    for (i, rel, size) in members {
        let target = rel.split('/').fold(staged.to_path_buf(), |p, part| p.join(part));
        if !target.starts_with(staged) { return Err("unsafe path in archive".into()); }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut entry = za.by_index(*i).map_err(|e| e.to_string())?;
        let mut out = fs::File::create(&target).map_err(|e| format!("{rel}: {e}"))?;
        let n = std::io::copy(&mut (&mut entry).take(size + 1), &mut out).map_err(|e| format!("{rel}: {e}"))?;
        if n > *size { return Err(format!("{rel}: entry is larger than declared")); }
        written += n;
        if written > ARCHIVE_MAX_BYTES { return Err("archive is too large".into()); }
    }
    Ok(members.len())
}

/// Import a profile archive from backups/<dir>/<file> (or the only match across backup dirs)
/// as a new profile with a fresh id; data members are extracted to a staged dir first.
#[tauri::command(async)]
pub fn archive_import(state: State<'_, AppState>, file: String, dir: Option<String>) -> Result<ProfileView, String> {
    if !archive_name_ok(&file) { return Err("bad archive name".into()); }
    let dir = dir.filter(|d| !d.is_empty());
    if let Some(d) = &dir { if !archive_dir_ok(d) { return Err("bad archive folder".into()); } }
    let root = fs::canonicalize(state.dirs.backups()).map_err(|_| "archive not found".to_string())?;
    let candidates: Vec<(String, PathBuf)> = match &dir {
        Some(d) => vec![(d.clone(), state.dirs.backups().join(d))],
        None => archive_dirs(&state),
    };
    let hits: Vec<(String, PathBuf)> = candidates.into_iter().filter_map(|(d, p)| {
        let f = p.join(&file);
        let meta = fs::symlink_metadata(&f).ok()?;
        if !meta.is_file() { return None; }
        let real = fs::canonicalize(&f).ok()?;
        (real.parent()?.parent()? == root.as_path()).then_some((d, real))
    }).collect();
    let (src_dir, src) = match hits.len() {
        0 => return Err("archive not found".into()),
        1 => hits.into_iter().next().unwrap(),
        _ => return Err("archive name is ambiguous — pass dir".into()),
    };
    if fs::metadata(&src).map(|m| m.len()).unwrap_or(0) > ARCHIVE_MAX_BYTES { return Err("archive is too large".into()); }
    let mut za = zip::ZipArchive::new(fs::File::open(&src).map_err(|e| e.to_string())?)
        .map_err(|e| format!("not a valid profile archive: {e}"))?;
    let ArchivePlan { mut profile, members, cleared } = read_archive(&state, &mut za)?;
    let taken: HashSet<String> = profiles(&state).into_iter().map(|p| p.id)
        .chain(load_trash(&state).into_iter().map(|t| t.profile.id)).collect();
    let new = (0..20).map(|_| new_id())
        .find(|i| !taken.contains(i) && !state.dirs.profiledata().join(i).exists())
        .ok_or("could not pick a new profile id")?;
    let staged = state.dirs.profiledata().join(format!(".imp-{new}"));
    let mut extracted = 0;
    if !members.is_empty() {
        fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
        match extract_members(&mut za, &members, &staged) {
            Ok(n) => extracted = n,
            Err(e) => { let _ = fs::remove_dir_all(&staged); return Err(e); }
        }
    }
    drop(za);
    profile.id = new.clone();
    let res = (|| -> Result<(), String> {
        let _g = state.g();
        let final_dir = state.dirs.profiledata().join(&new);
        if !members.is_empty() { fs::rename(&staged, &final_dir).map_err(|e| e.to_string())?; }
        let mut list = load_profiles(&state)?;
        list.push(profile.clone());
        save_profiles(&state, &list).map_err(|e| {
            let _ = fs::remove_dir_all(&final_dir);
            e
        })
    })();
    if let Err(e) = res {
        let _ = fs::remove_dir_all(&staged);
        return Err(format!("import failed: {e}"));
    }
    let mut detail = format!("archive {src_dir}/{file}");
    if extracted > 0 { detail.push_str(&format!(" with data ({extracted} files)")); }
    if !cleared.is_empty() { detail.push_str(&format!("; cleared dangling {}", cleared.join(", "))); }
    hist(&state, "import", Some(&profile), &detail);
    Ok(view(&state, profile))
}

/* ------------- inbound deep links (antysnake://import) ------------- */

pub struct PreparedLink {
    kind: link::Kind,
    doc: link::Doc,
    bundle: Option<PathBuf>,
    members: Vec<(usize, String, u64)>,
}

fn download_bundle(state: &AppState, url: &str, sha256: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(state.dirs.link_tmp()).map_err(|e| e.to_string())?;
    let path = state.dirs.link_tmp().join(format!("{}.zip", uuid::Uuid::new_v4().simple()));
    match link::download(url, sha256, &path) {
        Ok(_) => Ok(path),
        Err(e) => { let _ = fs::remove_file(&path); Err(e) }
    }
}

fn prepare_link(state: &AppState, raw: &str) -> Result<PreparedLink, String> {
    let (mut kind, inline) = link::parse_url(raw)?;
    if let Some(doc) = inline { return Ok(PreparedLink { kind, doc, bundle: None, members: Vec::new() }); }
    let link::Kind::Remote { url, sha256, name_hint, engine_hint, .. } = &kind else {
        return Err("unsupported link".into());
    };
    let path = download_bundle(state, url, sha256)?;
    let bundle = match link::read_bundle(&path, name_hint.as_deref(), engine_hint.as_deref()) {
        Ok(b) => b,
        Err(e) => { let _ = fs::remove_file(&path); return Err(e); }
    };
    if let link::Kind::Remote { bytes, .. } = &mut kind { *bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0); }
    Ok(PreparedLink { kind, doc: bundle.doc, bundle: Some(path), members: bundle.members })
}

pub(crate) fn preview_link(state: &AppState, url: &str) -> Result<link::LinkSummary, String> {
    let prep = prepare_link(state, url)?;
    let summary = link::summarize(&prep.kind, &prep.doc);
    if let Some(path) = prep.bundle { let _ = fs::remove_file(path); }
    Ok(summary)
}

#[tauri::command(async)]
pub fn link_preview(state: State<'_, AppState>, url: String) -> Result<link::LinkSummary, String> {
    preview_link(&state, &url)
}

/// Take the cold-start link, if any (atomically, so a reload cannot show it twice).
#[tauri::command]
pub fn link_pending() -> Option<String> {
    link::take_pending()
}

fn fresh_profile_id(state: &AppState, extra: &HashSet<String>) -> Result<String, String> {
    let taken: HashSet<String> = profiles(state).into_iter().map(|p| p.id)
        .chain(load_trash(state).into_iter().map(|t| t.profile.id))
        .chain(extra.iter().cloned()).collect();
    (0..50).map(|_| new_id())
        .find(|i| !taken.contains(i) && !state.dirs.profiledata().join(i).exists())
        .ok_or_else(|| "could not pick a new profile id".to_string())
}

/// Accept a link: re-parse, re-download if remote, then commit a brand-new profile.
/// Returns the profile and a short notification detail.
pub(crate) fn accept_link(state: &AppState, url: &str) -> Result<(Profile, String), String> {
    // Deep links and MCP calls share this path; the lock makes concurrent accepts pick
    // distinct ids and names instead of staging over each other.
    let _link = state.link_lock.lock().unwrap_or_else(|e| e.into_inner());
    let prep = prepare_link(state, url)?;
    let PreparedLink { kind, doc, bundle, members } = prep;
    let engine = doc.profile.get("engine").and_then(Value::as_str).unwrap_or("mullvad").to_string();
    let remote_file = kind_file_name(&kind);

    // Extract bundle data next to its final location before taking the store lock.
    let mut new = fresh_profile_id(state, &HashSet::new())?;
    let mut staged = state.dirs.profiledata().join(format!(".link-{new}"));
    if !members.is_empty() {
        fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
        if let Err(e) = link::extract_members(bundle.as_deref().ok_or("bundle file missing")?, &members, &staged) {
            let _ = fs::remove_dir_all(&staged);
            if let Some(p) = &bundle { let _ = fs::remove_file(p); }
            return Err(e);
        }
    }
    let needs_data = !members.is_empty() || !doc.cookies.is_empty() || !doc.storage.is_empty();
    if needs_data && !staged.is_dir() { fs::create_dir_all(&staged).map_err(|e| e.to_string())?; }

    let result = (|| -> Result<Profile, String> {
        let _g = state.g();
        let mut list = load_profiles(state)?;
        let taken_trash = load_trash(state);
        if list.iter().any(|p| p.id == new) || taken_trash.iter().any(|t| t.profile.id == new) {
            let renamed = fresh_profile_id(state, &HashSet::new())?;
            let next = state.dirs.profiledata().join(format!(".link-{renamed}"));
            if staged.is_dir() { fs::rename(&staged, &next).map_err(|e| e.to_string())?; staged = next; }
            new = renamed;
        }

        let names: HashSet<String> = list.iter().map(|p| p.name.to_lowercase())
            .chain(taken_trash.iter().map(|t| t.profile.name.to_lowercase())).collect();
        let wanted = doc.profile.get("name").and_then(Value::as_str).unwrap_or("profile");
        let unique = link::unique_name(&names, wanted);

        let mut p = default_profile();
        apply_patch(&mut p, &Value::Object(doc.profile.clone()))?;
        p.id = new.clone();
        p.name = unique.clone();
        p.password_hash = None;
        p.password_salt = None;
        let cleared = clear_dangling(state, &mut p);

        // Cookie / storage writes happen in the staged dir, before anything is saved.
        if !doc.cookies.is_empty() { link::apply_cookies(&staged, &engine, &doc.cookies)?; }
        if !doc.storage.is_empty() { link::apply_storage(&staged, &engine, &doc.storage)?; }
        for side in ["cookies.sqlite-wal", "cookies.sqlite-shm"] { let _ = fs::remove_file(staged.join(side)); }

        // Proxies dedupe on host:port:login against the store and earlier link proxies.
        let old_proxies = proxies(state);
        let mut all_proxies = old_proxies.clone();
        let mut map: HashMap<String, String> = HashMap::new();
        let mut by_key: HashMap<String, String> = old_proxies.iter().map(|x| (import::proxy_key(x), x.id.clone())).collect();
        let mut taken: HashSet<String> = list.iter().map(|x| x.id.clone())
            .chain(taken_trash.iter().map(|t| t.profile.id.clone()))
            .chain(all_proxies.iter().map(|x| x.id.clone())).collect();
        for seed in &doc.proxies {
            let key = format!("{}:{}:{}", seed.host.to_ascii_lowercase(), seed.port, seed.login);
            if let Some(id) = by_key.get(&key) { map.insert(seed.id.clone(), id.clone()); continue; }
            let id = (0..50).map(|_| new_id()).find(|i| !taken.contains(i) && !state.dirs.profiledata().join(i).exists())
                .ok_or("could not pick a proxy id")?;
            taken.insert(id.clone());
            all_proxies.push(Proxy {
                id: id.clone(), name: seed.name.chars().take(60).collect(), r#type: seed.r#type.clone(),
                host: seed.host.clone(), port: seed.port, login: seed.login.clone(), password: seed.password.clone(),
                change_url: seed.change_url.clone(), last_check: None,
            });
            by_key.insert(key, id.clone());
            map.insert(seed.id.clone(), id);
        }
        if let Some(requested) = doc.profile.get("proxyId").and_then(Value::as_str) {
            p.proxy_id = map.get(requested).cloned().unwrap_or_default();
        }

        let final_dir = state.dirs.profiledata().join(&new);
        if needs_data {
            fs::rename(&staged, &final_dir).map_err(|e| e.to_string())?;
        }
        let rollback_proxies = (all_proxies.len() != old_proxies.len()).then(|| old_proxies.clone());
        let res = (|| -> Result<(), String> {
            if rollback_proxies.is_some() { write_json(&state.dirs.proxies(), &all_proxies)?; }
            list.push(p.clone());
            save_profiles(&state, &list).map_err(|e| e.to_string())
        })();
        if let Err(e) = res {
            if let Some(old) = rollback_proxies { let _ = write_json(&state.dirs.proxies(), &old); }
            if needs_data { let _ = fs::remove_dir_all(&final_dir); }
            return Err(e);
        }
        let mut detail = format!("deep link ({})", remote_file);
        if !cleared.is_empty() { detail.push_str(&format!("; cleared dangling {}", cleared.join(", "))); }
        hist(&state, "import", Some(&p), &detail);
        Ok(p)
    })();
    if let Some(path) = &bundle { let _ = fs::remove_file(path); }
    if result.is_err() { let _ = fs::remove_dir_all(&staged); }
    let p = result?;
    Ok((p, format!("{} prox(ies), {} cookie(s), {} localStorage entr(ies), source {}",
        doc.proxies.len(), doc.cookies.len(), doc.storage.len(), remote_file)))
}

/// Shared accept for the dialog command and the MCP tool: commit, notify, return the view.
pub(crate) fn accept_link_view(app: &AppHandle, state: &AppState, url: &str) -> Result<ProfileView, String> {
    let (p, detail) = accept_link(state, url)?;
    notify(app, "success", &format!("Opened “{}” from link", p.name), &detail);
    let _ = app.emit("profiles-changed", ());
    Ok(view(state, p))
}

#[tauri::command(async)]
pub fn link_accept(app: AppHandle, state: State<'_, AppState>, url: String) -> Result<ProfileView, String> {
    accept_link_view(&app, &state, &url)
}

fn kind_file_name(kind: &link::Kind) -> String {
    match kind {
        link::Kind::Inline { .. } => "inline link".into(),
        link::Kind::Remote { host, .. } => host.clone(),
    }
}

/* ------------- watchdog loop ---------------- */

pub fn spawn_watchdog(app: AppHandle) {
    std::thread::spawn(move || loop {
        let state = app.state::<AppState>();
        let client = match reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).build() {
            Ok(c) => c,
            Err(_) => { std::thread::sleep(Duration::from_secs(60)); continue; }
        };
        let (epoch, cfg) = {
            let _g = state.g();
            (state.reset_epoch.load(Ordering::Relaxed), state.settings.lock().unwrap().clone())
        };
        let mut wd = fresh_watchdog(&cfg);
        if cfg.vpn_provider != "off" && cfg.watchdog_check {
            match client.get(vpn::check_url(&cfg.vpn_provider)).send().and_then(|r| r.json::<Value>()) {
                Ok(j) => {
                    let e = vpn::evaluate(&cfg.vpn_provider, &j, &cfg.watchdog_expected_city);
                    (wd.city, wd.ip, wd.healthy, wd.mismatch) = (e.city, e.ip, e.healthy, e.mismatch);
                }
                Err(_) => wd.stale = true,
            }
        } else {
            wd.stale = true;
        }
        {
            let _g = state.g();
            if epoch != state.reset_epoch.load(Ordering::Relaxed) { continue; }
            {
                let mut watchdog = state.watchdog.lock().unwrap();
                wd.last_repin = watchdog.last_repin.clone();
                *watchdog = wd.clone();
            }
            let _ = app.emit("watchdog", &wd);
            let cooldown = state.last_repin.lock().unwrap().elapsed() > Duration::from_secs(300);
            let mismatch = wd.mismatch && cooldown;
            // Relay re-pin: only while nothing runs (moving the tunnel under a live profile is brutal).
            if mismatch && vpn::can_repin(&wd.provider) && wd.auto_repin
                && !profiles(&state).iter().any(|p| is_running_deep(&state, &p.id)) {
                let res = engines::repin(&cfg.watchdog_pin);
                hist(&state, "repin", None, &format!("auto → {}: {}", cfg.watchdog_pin, if res.is_ok() { "ok" } else { "failed" }));
                if res.is_ok() {
                    *state.last_repin.lock().unwrap() = Instant::now();
                    state.watchdog.lock().unwrap().last_repin = Some(now_string());
                    notify(&app, "info", &format!("Exit watchdog re-pinned to {}", cfg.watchdog_pin), "");
                }
            }
            // Proxy re-pin: only proxies of running profiles, and only those with a change-IP URL.
            if mismatch && wd.auto_repin_proxy {
                let ids: Vec<String> = profiles(&state).into_iter()
                    .filter(|p| is_running_deep(&state, &p.id) && !p.proxy_id.is_empty())
                    .map(|p| p.proxy_id)
                    .collect();
                for id in ids {
                    let has_url = proxies(&state).iter().any(|x| x.id == id && !x.change_url.is_empty());
                    if !has_url { continue; }
                    match proxies_repin_inner(&state, &id) {
                        Ok(ip) => { *state.last_repin.lock().unwrap() = Instant::now(); notify(&app, "info", &format!("Proxy re-pinned ({})", ip), ""); }
                        Err(e) => hist(&state, "proxy-repin", None, &format!("auto {id}: failed — {e}")),
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(60));
    });
}

/* ------------- resource caps monitor ---------------- */

/// Every 5 s: RAM / CPU of each capped profile's process tree. Over a cap the tree is set to
/// BelowNormal priority, back under it returns to Normal; caps never stop a profile. One
/// PowerShell snapshot per tick (plus one priority call when something changes), only while
/// some cap is set.
pub fn spawn_resource_monitor(app: AppHandle) {
    std::thread::spawn(move || {
        let cores = resources::cores();
        loop {
            std::thread::sleep(resources::TICK);
            let state = app.state::<AppState>();
            let (epoch, capped): (_, Vec<(Profile, i64, i64)>) = {
                let _g = state.g();
                let (g_ram, g_cpu) = { let s = state.settings.lock().unwrap(); (s.ram_cap_mb, s.cpu_cap_pct) };
                let capped: Vec<_> = profiles(&state).into_iter()
                    .map(|p| { let (r, c) = (resources::effective(p.ram_cap_mb, g_ram), resources::effective(p.cpu_cap_pct, g_cpu)); (p, r, c) })
                    .filter(|(p, r, c)| (*r > 0 || *c > 0) && !proc_name(p).is_empty())
                    .collect();
                if capped.is_empty() {
                    // Caps switched off: hand back Normal priority to anything still lowered.
                    let lowered: Vec<u32> = state.res.lock().unwrap().drain().flat_map(|(_, t)| t.lowered).collect();
                    resources::set_priority(&[], &lowered);
                    continue;
                }
                (state.reset_epoch.load(Ordering::Relaxed), capped)
            };
            let targets: Vec<(String, String)> = capped.iter()
                .map(|(p, _, _)| (proc_name(p), state.dirs.profiledata().join(&p.id).display().to_string()))
                .collect();
            let snaps = resources::snapshot(&targets);
            let _g = state.g();
            if epoch != state.reset_epoch.load(Ordering::Relaxed) { continue; }
            let now = Instant::now();
            let (mut lower, mut restore) = (Vec::new(), Vec::new());
            let mut hits: Vec<(Profile, &'static str, f64, i64)> = Vec::new();
            {
                let mut res = state.res.lock().unwrap();
                // A profile whose cap was removed keeps running: restore what was lowered.
                let uncapped: Vec<String> = res.keys().filter(|id| !capped.iter().any(|(p, _, _)| &p.id == *id)).cloned().collect();
                for id in uncapped { if let Some(t) = res.remove(&id) { restore.extend(t.lowered); } }
                for ((p, ram_cap, cpu_cap), procs) in capped.iter().zip(snaps.iter()) {
                    if procs.is_empty() { res.remove(&p.id); continue; }
                    let t = res.entry(p.id.clone()).or_default();
                    let ram_mb = procs.iter().map(|x| x.ws_bytes as f64).sum::<f64>() / (1024.0 * 1024.0);
                    let cur: HashMap<u32, f64> = procs.iter().map(|x| (x.pid, x.cpu_s)).collect();
                    let cpu = t.last.as_ref().map(|(at, prev)| resources::cpu_pct(prev, &cur, now.duration_since(*at).as_secs_f64(), cores));
                    t.last = Some((now, cur));
                    let verdict = resources::judge(ram_mb, cpu, *ram_cap, *cpu_cap);
                    let pids: Vec<u32> = procs.iter().map(|x| x.pid).collect();
                    let step = resources::step(t, &verdict, &pids);
                    lower.extend(step.lower);
                    restore.extend(step.restore);
                    if let (true, resources::Verdict::Throttle { metric, value, cap }) = (step.notify, verdict) {
                        hits.push((p.clone(), metric, value, cap));
                    }
                }
            }
            resources::set_priority(&lower, &restore);
            for (p, metric, value, cap) in hits {
                let detail = if metric == "RAM" {
                    format!("RAM {value:.0} MB is over the {cap} MB cap; browser priority lowered until it drops back under")
                } else {
                    format!("CPU {value:.0}% is over the {cap}% cap; browser priority lowered until it drops back under")
                };
                hist(&state, "resource-throttle", Some(&p), &detail);
                notify(&app, "warn", &format!("{metric} cap hit — throttling {}", p.name), &detail);
            }
        }
    });
}

/* ------------- engines / relays / imports ---------------- */

#[tauri::command(async)]
pub fn clear_everything(app: AppHandle, state: State<'_, AppState>) -> Result<Value, String> {
    reset_all(&state)?;
    toast(&app, "ok", "Everything has been reset to defaults");
    Ok(serde_json::json!({"ok": true}))
}

#[tauri::command(async)]
pub fn engines_list(state: State<'_, AppState>) -> Vec<EngineInfo> { engines::discover(Some(&state.dirs.root)) }

#[tauri::command(async)]
pub fn engines_provision(app: AppHandle, state: State<'_, AppState>, engine: String) -> Result<EngineInfo, String> {
    let recipe = crate::managed::recipe(&engine).ok_or("unknown managed engine")?;
    let _g = state.g();
    if crate::managed::installed_exe(&state.dirs.root, &engine).is_none() {
        notify(&app, "info", &format!("Downloading {}", engines::label(&engine)), &format!("One-time {} MB app-owned download, verified by SHA-256", recipe.bytes / 1024 / 1024));
    }
    let result = crate::managed::provision(&state.dirs.root, &state.resources, &engine, |got, total| {
        let _ = app.emit("engine-provision", serde_json::json!({"engine": engine, "version": recipe.version, "downloaded": got, "total": total}));
    });
    match result {
        Ok(exe) => {
            hist(&state, "engine-download", None, &format!("{} {} ready at {}", engines::label(&engine), recipe.version, exe.display()));
            engines::discover(Some(&state.dirs.root)).into_iter().find(|e| e.id == engine).ok_or("engine missing".into())
        }
        Err(e) => {
            hist(&state, "engine-download", None, &format!("{} {} failed: {e}", engines::label(&engine), recipe.version));
            notify(&app, "error", &format!("{} download failed", engines::label(&engine)), &e);
            Err(e)
        }
    }
}

#[tauri::command(async)]
pub fn engines_import_pack(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<Value, String> {
    let result = crate::managed::import_pack(&state.dirs.root, Path::new(&path))?;
    let imported = result.get("imported").and_then(Value::as_u64).unwrap_or(0);
    let skipped = result.get("skipped").and_then(Value::as_u64).unwrap_or(0);
    let detail = format!("offline pack: {imported} imported, {skipped} skipped");
    hist(&state, "engine-pack", None, &detail);
    notify(&app, if imported > 0 { "info" } else { "warn" }, "Offline engine pack processed", &detail);
    Ok(result)
}

/// Startup-only sweep of superseded managed builds and crash leftovers.
pub fn cleanup_managed_versions(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        let state = app.state::<AppState>();
        let mut running: HashSet<String> = HashSet::new();
        for p in profiles(&state) {
            if engine_of(&p).is_some() && !engines::pids_for(&state.dirs.profiledata().join(&p.id), &proc_name(&p)).is_empty() {
                running.insert(engine_of(&p).unwrap().to_string());
            }
        }
        let removed = crate::managed::cleanup(&state.dirs.root, &running);
        if !removed.is_empty() {
            hist(&state, "engine-cleanup", None, &format!("removed {} old managed build(s)", removed.len()));
        }
    });
}

fn engine_of(p: &Profile) -> Option<&str> {
    crate::managed::recipe(&p.engine).map(|_| p.engine.as_str())
}

/// Mullvad relays (host, city, country), cached for 10 minutes.
#[tauri::command(async)]
pub fn relays_list(state: State<'_, AppState>) -> Result<Vec<Relay>, String> {
    if let Some((at, list)) = state.relays.lock().unwrap().as_ref() {
        if at.elapsed() < RELAY_TTL && !list.is_empty() { return Ok(list.clone()); }
    }
    let list = engines::parse_relays(&engines::relay_list_raw()?);
    if list.is_empty() { return Err("Mullvad CLI returned no relays".into()); }
    *state.relays.lock().unwrap() = Some((Instant::now(), list.clone()));
    Ok(list)
}

fn import_text(file: &str) -> Result<String, String> {
    let path = Path::new(file.trim());
    if !path.is_absolute() { return Err("file must be an absolute path".into()); }
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "json" | "csv" | "txt") { return Err("file must be .json, .csv or .txt".into()); }
    let meta = fs::metadata(path).map_err(|_| "file not found".to_string())?;
    if !meta.is_file() { return Err("file not found".into()); }
    if meta.len() > import::MAX_BYTES { return Err(format!("file is too large (max {} MB)", import::MAX_BYTES / 1024 / 1024)); }
    import::decode(&fs::read(path).map_err(|e| e.to_string())?)
}

pub(crate) fn import_validate(patch: &serde_json::Map<String, Value>) -> Result<(), String> {
    let mut p = default_profile();
    apply_patch(&mut p, &Value::Object(patch.clone()))
}

/// Create proxies / folders / profiles from a plan (store lock held by the caller).
/// Earlier writes are rolled back when a later one fails.
fn commit_import(state: &AppState, plan: &import::Plan) -> Result<Vec<Profile>, String> {
    let (old_proxies, old_folders) = (proxies(state), read_json::<Vec<Folder>>(&state.dirs.folders()));
    let mut list = load_profiles(state)?;
    let mut taken: HashSet<String> = list.iter().map(|p| p.id.clone())
        .chain(load_trash(state).into_iter().map(|t| t.profile.id))
        .chain(old_proxies.iter().map(|p| p.id.clone()))
        .chain(old_folders.iter().map(|f| f.id.clone())).collect();
    let mut fresh = || -> Result<String, String> {
        let id = (0..50).map(|_| new_id()).find(|i| !taken.contains(i) && !state.dirs.profiledata().join(i).exists())
            .ok_or("could not pick a new id")?;
        taken.insert(id.clone());
        Ok(id)
    };
    let mut px_ids = Vec::new();
    let mut all_px = old_proxies.clone();
    for spec in &plan.new_proxies {
        let id = fresh()?;
        all_px.push(Proxy {
            id: id.clone(), name: format!("{}:{}", spec.host, spec.port).chars().take(60).collect(), r#type: spec.r#type.clone(),
            host: spec.host.clone(), port: spec.port, login: spec.login.clone(), password: spec.password.clone(), change_url: String::new(), last_check: None,
        });
        px_ids.push(id);
    }
    let mut f_ids = Vec::new();
    let mut all_f = old_folders.clone();
    for name in &plan.new_folders {
        let id = fresh()?;
        all_f.push(Folder { id: id.clone(), name: name.clone() });
        f_ids.push(id);
    }
    let resolve = |r: &Option<import::Ref>, new: &[String]| match r {
        Some(import::Ref::Existing(id)) => id.clone(),
        Some(import::Ref::New(i)) => new.get(*i).cloned().unwrap_or_default(),
        None => String::new(),
    };
    let mut created = Vec::new();
    for item in &plan.items {
        let mut p = default_profile();
        apply_patch(&mut p, &Value::Object(item.patch.clone()))?;
        p.id = fresh()?;
        p.password_hash = None;
        p.password_salt = None;
        p.proxy_id = resolve(&item.proxy, &px_ids);
        p.folder_id = resolve(&item.folder, &f_ids);
        created.push(p.clone());
        list.push(p);
    }
    if !plan.new_proxies.is_empty() { write_json(&state.dirs.proxies(), &all_px)?; }
    if !plan.new_folders.is_empty() {
        if let Err(e) = write_json(&state.dirs.folders(), &all_f) {
            let _ = write_json(&state.dirs.proxies(), &old_proxies);
            return Err(e);
        }
    }
    if let Err(e) = save_profiles(&state, &list) {
        let _ = write_json(&state.dirs.proxies(), &old_proxies);
        let _ = write_json(&state.dirs.folders(), &old_folders);
        return Err(e);
    }
    Ok(created)
}

fn run_import(state: &AppState, source: &str, file: &str, dry_run: bool) -> Result<(ImportSummary, usize), String> {
    if !import::SOURCES.contains(&source) { return Err("source must be dolphin, octo or generic".into()); }
    let text = import_text(file)?;
    let _g = state.g();
    let folders: Vec<Folder> = read_json(&state.dirs.folders());
    let plan = import::plan(source, &text, &proxies(state), &folders, &import_validate)?;
    let mut sum = ImportSummary {
        imported: plan.items.len(), skipped: plan.skipped, errors: plan.errors.clone(), dry_run,
        proxies_created: plan.new_proxies.len(), proxies_reused: plan.proxies_reused, folders_created: plan.new_folders.len(),
    };
    if dry_run || plan.items.is_empty() {
        if !dry_run { sum.proxies_created = 0; sum.folders_created = 0; }
        return Ok((sum, 0));
    }
    let created = commit_import(state, &plan).map_err(|e| format!("import failed: {e}"))?;
    Ok((sum, created.len()))
}

/// Import profiles from a Dolphin / Octo / generic JSON or CSV export. dryRun parses and
/// validates only. Imported profiles never carry a password.
#[tauri::command(async)]
pub fn profiles_import(app: AppHandle, state: State<'_, AppState>, source: String, file: String, dry_run: Option<bool>) -> Result<ImportSummary, String> {
    let dry_run = dry_run.unwrap_or(false);
    let (sum, created) = run_import(&state, &source, &file, dry_run)?;
    if !dry_run {
        let name = Path::new(&file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let detail = format!(
            "{source} import from {name}: {created} profile(s), {} skipped, {} new prox(ies), {} reused, {} new folder(s)",
            sum.skipped, sum.proxies_created, sum.proxies_reused, sum.folders_created
        );
        hist(&state, "import", None, &detail);
        let level = if created == 0 { "warn" } else if sum.skipped > 0 { "info" } else { "success" };
        notify(&app, level, &format!("Imported {created} profile(s) from {source}"), &detail);
    }
    Ok(sum)
}

/// One-time data move from the GeckoAnty identifier (done before the store opened).
pub fn note_migration(app: &AppHandle, how: &str, from: &Path) {
    let state = app.state::<AppState>();
    let detail = format!("data {how} from {}", from.display());
    hist(&state, "migrate", None, &detail);
    notify(app, "info", "Imported your GeckoAnty data", &detail);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_fields_validate_and_reach_user_js() {
        let mut p = default_profile();
        assert_eq!((p.canvas_mode.as_str(), p.webgpu_mode.as_str(), p.media_devices.as_str()), ("noise", "real", "2/2/1"));
        apply_patch(&mut p, &serde_json::json!({
            "platform": "macos_arm", "cpuArch": "arm64", "webglMode": "off", "webgpuMode": "off",
            "webrtc": "disable_udp", "mediaDevices": "1/1/0", "geolocation": "manual",
            "latitude": "40.7128", "longitude": -74.006, "engine": "firefox",
        })).unwrap();
        assert_eq!(p.longitude, "-74.006");
        let js = prefs::user_js(&p, None);
        for needle in [
            "privacy.resistFingerprinting\", true", "webgl.disabled\", true", "dom.webgpu.enabled\", false",
            "media.peerconnection.ice.relay_only\", true", "media.navigator.video.enabled\", false",
            "geo.provider.network.url", "40.7128",
        ] {
            assert!(js.contains(needle), "missing {needle} in\n{js}");
        }
        p.engine = "camoufox".into();
        assert!(!prefs::user_js(&p, None).contains("privacy.resistFingerprinting\", true"));
        for bad in [
            serde_json::json!({"canvasMode": "fake"}), serde_json::json!({"webgpuMode": "noise"}),
            serde_json::json!({"platform": "beos"}), serde_json::json!({"mediaDevices": "2/2"}),
            serde_json::json!({"latitude": "91"}), serde_json::json!({"cpuArch": "mips"}),
        ] {
            assert!(apply_patch(&mut p, &bad).is_err(), "{bad} should be rejected");
        }
        apply_patch(&mut p, &serde_json::json!({"webrtc": "replace"})).unwrap();
        assert_eq!(p.webrtc, "auto");
    }

    fn tmp_state() -> AppState {
        let root = std::env::temp_dir().join(format!("gk-test-{}", uuid::Uuid::new_v4().simple()));
        let st = AppState::new(root);
        st.dirs.ensure().unwrap();
        st
    }

    fn zip_with(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zw = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (n, body) in entries {
            zw.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            zw.write_all(body).unwrap();
        }
        zw.finish().unwrap();
    }

    #[test]
    fn edge_profiles_migrate_to_chrome_and_persist() {
        let st = tmp_state();
        let mut p = default_profile();
        p.id = "deadbeef".into();
        p.engine = "edge".into();
        write_json(&st.dirs.profiles(), &[&p]).unwrap();
        let loaded = load_profiles(&st).unwrap();
        assert_eq!(loaded[0].engine, "chrome");
        let raw = fs::read_to_string(st.dirs.profiles()).unwrap();
        assert!(raw.contains("\"chrome\"") && !raw.contains("\"edge\""));
        let mut changed = default_profile();
        apply_patch(&mut changed, &serde_json::json!({"engine": "edge"})).unwrap();
        assert_eq!(changed.engine, "chrome");
        fs::remove_dir_all(&st.dirs.root).unwrap();
    }

    #[test]
    fn tracking_uses_live_pids_not_a_launcher_handle() {
        let st = tmp_state();
        #[cfg(windows)]
        let mut gone = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        #[cfg(not(windows))]
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let dead = gone.id();
        gone.wait().unwrap();
        st.running.lock().unwrap().insert("alive".into(), RunTrack { pids: HashSet::from([std::process::id()]) });
        st.running.lock().unwrap().insert("dead".into(), RunTrack { pids: HashSet::from([dead]) });
        assert!(is_running(&st, "alive"));
        assert!(!is_running(&st, "dead"));
        assert!(!st.running.lock().unwrap().contains_key("dead"));
        st.starting.lock().unwrap().insert("starting".into(), Instant::now());
        assert!(is_running(&st, "starting"));
        fs::remove_dir_all(&st.dirs.root).unwrap();
    }

    #[test]
    fn clear_everything_resets_stores_and_preserves_data() {
        let st = tmp_state();
        let root = &st.dirs.root;
        let lists = ["profiles.json", "proxies.json", "statuses.json", "folders.json", "templates.json",
            "bookmarks.json", "homepages.json", "extensions.json", "trash.json", "notifications.json", "apikeys.json"];
        for name in lists { fs::write(root.join(name), "[{}]").unwrap(); }
        let mut prof = default_profile();
        prof.id = "abcd1234".into();
        prof.engine = "custom".into(); // stop the tracked child without scanning for a browser executable
        write_json(&st.dirs.profiles(), &[&prof]).unwrap();
        #[cfg(windows)]
        let mut child = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]).spawn().unwrap();
        #[cfg(not(windows))]
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        assert!(child.try_wait().unwrap().is_none());
        st.running.lock().unwrap().insert(prof.id.clone(), RunTrack { pids: HashSet::from([child.id()]) });
        st.starting.lock().unwrap().insert(prof.id.clone(), Instant::now());
        st.starting.lock().unwrap().insert("unlisted".into(), Instant::now());
        st.notifs.lock().unwrap().push(Notif {
            id: "old".into(), level: "warn".into(), title: "old".into(), detail: String::new(), ts: 1.0, read: false,
        });
        apply_setting(&st, "theme", serde_json::json!("dark")).unwrap();
        apply_setting(&st, "vpn_provider", serde_json::json!("generic")).unwrap();
        st.watchdog.lock().unwrap().ip = Some("old IP".into());
        st.watchdog.lock().unwrap().last_repin = Some("old re-pin".into());
        *st.last_repin.lock().unwrap() = Instant::now();

        let profile_data = st.dirs.profiledata().join(&prof.id);
        fs::create_dir(&profile_data).unwrap();
        let preserved = [profile_data.join("prefs.js"), st.dirs.backups().join("saved.zip"), st.dirs.rdp()];
        for path in &preserved { fs::write(path, "keep me").unwrap(); }

        reset_all(&st).unwrap();

        let json = |path: &Path| serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap();
        for name in lists { assert_eq!(json(&root.join(name)), serde_json::json!([]), "{name}"); }
        let expected = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json(&st.dirs.settings()), expected);
        assert_eq!(serde_json::to_value(&*st.settings.lock().unwrap()).unwrap(), expected);
        let history: Vec<HistEvent> = serde_json::from_value(json(&st.dirs.history())).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!((&*history[0].kind, &*history[0].detail), ("clear", "everything reset to defaults"));
        for path in &preserved { assert_eq!(fs::read_to_string(path).unwrap(), "keep me"); }
        assert!(st.running.lock().unwrap().is_empty());
        assert!(st.starting.lock().unwrap().is_empty());
        assert!(st.notifs.lock().unwrap().is_empty());
        assert_eq!(serde_json::to_value(&*st.watchdog.lock().unwrap()).unwrap(), serde_json::to_value(fresh_watchdog(&Settings::default())).unwrap());
        assert!(st.last_repin.lock().unwrap().elapsed() >= Duration::from_secs(600));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn clear_everything_leaves_stores_unchanged_on_staging_failure() {
        let st = tmp_state();
        fs::write(st.dirs.profiles(), "[ ]").unwrap();
        fs::write(st.dirs.proxies(), "[{}]").unwrap();
        apply_setting(&st, "theme", serde_json::json!("dark")).unwrap();
        fs::write(st.dirs.history(), "[]").unwrap();
        let old_history = fs::read(st.dirs.history()).unwrap();
        let old_settings = fs::read(st.dirs.settings()).unwrap();
        fs::create_dir(st.dirs.library("extensions")).unwrap();
        st.starting.lock().unwrap().insert("unlisted".into(), Instant::now());

        assert!(reset_all(&st).unwrap_err().contains("extensions.json"));
        assert_eq!(fs::read_to_string(st.dirs.profiles()).unwrap(), "[ ]");
        assert_eq!(fs::read_to_string(st.dirs.proxies()).unwrap(), "[{}]");
        assert!(!st.dirs.statuses().exists());
        assert_eq!(fs::read(st.dirs.history()).unwrap(), old_history);
        assert_eq!(fs::read(st.dirs.settings()).unwrap(), old_settings);
        assert_eq!(st.settings.lock().unwrap().theme, "dark");
        assert!(st.starting.lock().unwrap().contains_key("unlisted"));
        fs::remove_dir_all(&st.dirs.root).unwrap();
    }

    #[test]
    fn encrypt_profiles_toggle_rewrites_store() {
        let st = tmp_state();
        let mut prof = default_profile();
        prof.id = "ab12cd34".into();
        prof.name = "Plain name".into();
        save_profiles(&st, std::slice::from_ref(&prof)).unwrap();
        assert!(fs::read_to_string(st.dirs.profiles()).unwrap().contains("Plain name"));

        apply_setting(&st, "encrypt_profiles", serde_json::json!(true)).unwrap();
        let raw = fs::read_to_string(st.dirs.profiles()).unwrap();
        assert!(raw.contains("\"encrypted\": true") && !raw.contains("Plain name"));
        assert_eq!(load_profiles(&st).unwrap()[0].name, "Plain name");
        // later writes stay encrypted
        let mut list = load_profiles(&st).unwrap();
        list[0].name = "Renamed".into();
        save_profiles(&st, &list).unwrap();
        assert!(!fs::read_to_string(st.dirs.profiles()).unwrap().contains("Renamed"));
        assert_eq!(profiles(&st)[0].name, "Renamed");

        apply_setting(&st, "encrypt_profiles", serde_json::json!(false)).unwrap();
        let raw = fs::read_to_string(st.dirs.profiles()).unwrap();
        assert!(raw.contains("Renamed") && !raw.contains("encrypted"));
        assert!(apply_setting(&st, "encrypt_profiles", serde_json::json!("yes")).is_err());

        // undecryptable store: an error for list / writes / reset, never an empty list
        apply_setting(&st, "encrypt_profiles", serde_json::json!(true)).unwrap();
        let mut env: Value = serde_json::from_slice(&fs::read(st.dirs.profiles()).unwrap()).unwrap();
        env["key"] = serde_json::json!("01000000d08c9ddf0115d1118c7a00c04fc297eb01000000");
        fs::write(st.dirs.profiles(), env.to_string()).unwrap();
        assert_eq!(load_profiles(&st).unwrap_err(), vault::KEY_UNAVAILABLE);
        assert_eq!(find_profile(&st, "ab12cd34").unwrap_err(), vault::KEY_UNAVAILABLE);
        assert_eq!(reset_all(&st).unwrap_err(), vault::KEY_UNAVAILABLE);
        fs::remove_dir_all(&st.dirs.root).unwrap();
    }

    #[test]
    fn clear_everything_handles_encrypted_store() {
        let st = tmp_state();
        apply_setting(&st, "encrypt_profiles", serde_json::json!(true)).unwrap();
        let mut prof = default_profile();
        prof.id = "abcd1234".into();
        prof.engine = "custom".into();
        save_profiles(&st, &[prof]).unwrap();
        assert!(fs::read_to_string(st.dirs.profiles()).unwrap().contains("\"encrypted\": true"));
        reset_all(&st).unwrap();
        assert_eq!(fs::read_to_string(st.dirs.profiles()).unwrap().trim(), "[]");
        assert!(!st.settings.lock().unwrap().encrypt_profiles);
        fs::remove_dir_all(&st.dirs.root).unwrap();
    }

    #[test]
    fn rdp_list_hides_blob() {
        let st = tmp_state();
        let blob = "01000000d08c9ddf0115d1118c7a00c04fc297eb01000000";
        let raw = serde_json::json!([
            {"id": "ab12cd34", "name": "Box", "host": "10.0.0.5", "pwBlob": blob.to_ascii_uppercase()},
            {"id": "ef56ab78", "name": "Bad blob", "host": "h", "port": 3390, "pwBlob": "zz"},
            {"id": "../evil", "name": "x", "host": "h"},
            {"name": "no id"}
        ]);
        fs::write(st.dirs.rdp(), raw.to_string()).unwrap();
        let views = rdp_views(&st);
        assert_eq!(views.len(), 2);
        let text = serde_json::to_string(&views).unwrap();
        assert!(!text.contains("pwBlob") && !text.contains(blob) && !text.contains(&blob.to_ascii_uppercase()));
        assert!(views[0].has_password && views[0].port == 3389 && !views[1].has_password);
        assert_eq!(rdp::render(&find_rdp(&st, "ab12cd34").unwrap()).lines().nth(3).unwrap(), format!("password 51:b:{blob}"));
        assert!(find_rdp(&st, "../evil").is_err() && find_rdp(&st, "00000000").is_err());
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn archive_roundtrip() {
        let st = tmp_state();
        let mut p = default_profile();
        p.id = "abc12345".into();
        p.name = "x".repeat(60);
        p.main_website = "crypto".into();
        p.proxy_id = "gone".into();
        p.password_hash = Some("h".into());
        p.password_salt = Some("s".into());
        let data = st.dirs.profiledata().join(&p.id);
        fs::create_dir_all(data.join("cache2/entries")).unwrap();
        fs::create_dir_all(data.join("storage/default")).unwrap();
        fs::write(data.join("prefs.js"), "x").unwrap();
        fs::write(data.join("storage/default/a.txt"), "hello").unwrap();
        fs::write(data.join("cache2/entries/big"), "cache").unwrap();
        fs::write(data.join("cookies.sqlite-wal"), "wal").unwrap();
        fs::write(data.join("parent.lock"), "").unwrap();
        let out = st.dirs.backups().join("t.zip");
        assert_eq!(write_archive(&p, &data, true, &out).unwrap(), 2);

        let mut za = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
        let names: Vec<String> = za.file_names().map(|s| s.to_string()).collect();
        assert!(names.contains(&"data/storage/default/a.txt".to_string()));
        assert!(!names.iter().any(|n| n.contains("cache2") || n.ends_with("-wal") || n.ends_with("parent.lock")));
        let mut meta = String::new();
        za.by_name("profile.json").unwrap().read_to_string(&mut meta).unwrap();
        assert!(!meta.contains("passwordHash") && !meta.contains("\"id\"") && !meta.contains("lastStart"));

        let plan = read_archive(&st, &mut za).unwrap();
        assert!(plan.profile.name.ends_with(" (imported)") && plan.profile.name.chars().count() <= 60);
        assert_eq!(plan.profile.main_website, "crypto");
        assert!(plan.profile.proxy_id.is_empty() && plan.cleared.contains(&"proxyId"));
        assert!(plan.profile.password_hash.is_none());
        let staged = st.dirs.profiledata().join(".imp-test");
        fs::create_dir_all(&staged).unwrap();
        assert_eq!(extract_members(&mut za, &plan.members, &staged).unwrap(), 2);
        assert_eq!(fs::read_to_string(staged.join("storage/default/a.txt")).unwrap(), "hello");
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn archive_rejects_bad() {
        let st = tmp_state();
        let check = |entries: &[(&str, &[u8])], want: &str| {
            let path = st.dirs.backups().join(format!("{}.zip", uuid::Uuid::new_v4().simple()));
            zip_with(&path, entries);
            let mut za = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            let err = read_archive(&st, &mut za).err().unwrap_or_default();
            assert!(err.contains(want), "{err} !~ {want}");
        };
        check(&[("profile.json", b"{}"), ("data/../../evil", b"x")], "unsafe path");
        check(&[("profile.json", b"{}"), ("C:/evil", b"x")], "unsafe path");
        check(&[("data/a", b"x")], "profile.json missing");
        check(&[("profile.json", b"[1]")], "must be an object");
        check(&[("profile.json", br#"{"engine":"netscape"}"#)], "unknown engine");
        check(&[("profile.json", br#"{"mainWebsite":"evil"}"#)], "mainWebsite");
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn profile_import_dry_run_and_commit() {
        let st = tmp_state();
        write_json(&st.dirs.proxies(), &vec![Proxy {
            id: "px000001".into(), name: "old".into(), r#type: "http".into(), host: "1.1.1.1".into(), port: 8000,
            login: "u".into(), password: "p".into(), change_url: String::new(), last_check: None,
        }]).unwrap();
        let file = st.dirs.root.join("export.csv");
        fs::write(&file, "\u{feff}name;tags;proxy;homepage;folder;password\n\
            A;x;http://u:p@1.1.1.1:8000;https://www.bybit.com;Team;secret\n\
            B;;socks5://2.2.2.2:1080;;team;\n\
            C;;socks5://2.2.2.2:1080;ftp://bad;;\n").unwrap();
        let path = file.display().to_string();

        let (dry, n) = run_import(&st, "dolphin", &path, true).unwrap();
        assert_eq!((dry.imported, dry.skipped, n, dry.proxies_created, dry.proxies_reused, dry.folders_created), (2, 1, 0, 1, 1, 1));
        assert!(dry.errors[0].starts_with("row 3:"));
        assert!(profiles(&st).is_empty() && proxies(&st).len() == 1);
        assert!(read_json::<Vec<Folder>>(&st.dirs.folders()).is_empty());

        let (sum, n) = run_import(&st, "dolphin", &path, false).unwrap();
        assert_eq!((sum.imported, n, sum.skipped), (2, 2, 1));
        let list = profiles(&st);
        assert_eq!(list.len(), 2);
        let a = list.iter().find(|p| p.name == "A").unwrap();
        let b = list.iter().find(|p| p.name == "B").unwrap();
        assert_eq!(a.tags, "dolphin,x");
        assert_eq!(a.main_website, "bybit");
        assert_eq!(a.proxy_id, "px000001");
        assert!(a.password_hash.is_none() && !a.protected());
        let px = proxies(&st);
        assert_eq!(px.len(), 2);
        assert_eq!(b.proxy_id, px[1].id);
        assert_eq!((px[1].r#type.as_str(), px[1].port), ("socks5", 1080));
        let folders: Vec<Folder> = read_json(&st.dirs.folders());
        assert_eq!(folders.len(), 1);
        assert_eq!((a.folder_id.as_str(), b.folder_id.as_str()), (folders[0].id.as_str(), folders[0].id.as_str()));
        // a re-import reuses the proxies and the folder it created the first time
        let (again, _) = run_import(&st, "dolphin", &path, true).unwrap();
        assert_eq!((again.proxies_created, again.folders_created), (0, 0));

        assert!(run_import(&st, "evil", &path, true).is_err());
        assert!(run_import(&st, "generic", "relative.csv", true).unwrap_err().contains("absolute"));
        assert!(run_import(&st, "generic", &st.dirs.root.join("x.zip").display().to_string(), true).unwrap_err().contains(".json, .csv"));
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn patch_limits_and_custom_exe() {
        let mut p = default_profile();
        apply_patch(&mut p, &serde_json::json!({"ramCapMb": 99999, "cpuCapPct": -4, "netKbps": 256.4})).unwrap();
        assert_eq!((p.ram_cap_mb, p.cpu_cap_pct, p.net_kbps), (8192, 0, 256));
        assert!(apply_patch(&mut p, &serde_json::json!({"netKbps": "fast"})).is_err());
        assert!(apply_patch(&mut p, &serde_json::json!({"engine": "custom"})).unwrap_err().contains("customExe"));
        assert!(apply_patch(&mut p, &serde_json::json!({"engine": "custom", "customExe": "C:\\nope\\x.exe"})).is_err());
        let exe = std::env::temp_dir().join(format!("gk-{}.exe", uuid::Uuid::new_v4().simple()));
        fs::write(&exe, b"MZ").unwrap();
        let mut p = default_profile();
        apply_patch(&mut p, &serde_json::json!({"engine": "custom", "customExe": exe.display().to_string()})).unwrap();
        assert_eq!(p.engine, "custom");
        apply_patch(&mut p, &serde_json::json!({"name": "renamed"})).unwrap(); // untouched engine: no re-check
        apply_patch(&mut p, &serde_json::json!({"mainWebsite": "kucoin"})).unwrap();
        assert!(apply_patch(&mut p, &serde_json::json!({"mainWebsite": "myspace"})).is_err());
        let _ = fs::remove_file(&exe);
    }

    #[test]
    fn quick_presets_default_merge_validate_and_delete_guard() {
        let st = tmp_state();
        let fresh: Settings = read_json(&st.dirs.settings());
        assert_eq!(fresh.quick_presets.len(), 1);
        assert_eq!((fresh.quick_presets[0].id.as_str(), fresh.quick_presets[0].name.as_str()), ("default", "Default"));
        assert!(fresh.quick_presets[0].fields.is_empty());
        assert_eq!(fresh.quick_preset_id, "default");

        // Preset fields win over defaults; the explicit name/folder override the preset afterwards.
        apply_setting(&st, "quick_presets", serde_json::json!([
            {"id": "fast", "name": "Fast", "fields": {
                "engine": "firefox", "name": "ignored preset name", "screenW": 1440,
                "canvasMode": "real", "notes": "from preset"
            }}
        ])).unwrap();
        select_quick_preset(&st, "fast").unwrap();
        let p = quick_create_profile(&st, Some("Override name".into()), Some("fold7".into())).unwrap();
        assert_eq!((p.p.name.as_str(), p.p.engine.as_str(), p.p.screen_w, p.p.folder_id.as_str()),
            ("Override name", "firefox", 1440, "fold7"));
        assert_eq!(p.p.canvas_mode, "real");
        assert_eq!(p.p.notes, "from preset");

        // Unknown preset fields and empty lists are rejected.
        assert!(apply_setting(&st, "quick_presets", serde_json::json!([
            {"id": "bad", "name": "Bad", "fields": {"bogus": 1}}
        ])).unwrap_err().contains("unknown field"));
        assert!(apply_setting(&st, "quick_presets", serde_json::json!([])).is_err());
        // Selection must exist.
        assert!(select_quick_preset(&st, "missing").is_err());

        let one: Settings = read_json(&st.dirs.settings());
        assert_eq!(one.quick_presets.len(), 1);
        assert_eq!(delete_quick_preset(&st, "fast").unwrap_err(), "the last quick preset cannot be deleted");
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn settings_limits_persist() {
        let st = tmp_state();
        let fresh: Settings = read_json(&st.dirs.settings());
        assert_eq!((fresh.ram_cap_mb, fresh.cpu_cap_pct, fresh.net_kbps), (0, 0, 0));
        assert_eq!((fresh.vpn_provider.as_str(), fresh.theme.as_str()), ("off", "dark"));
        assert!(!fresh.watchdog_auto_repin_relay && !fresh.watchdog_auto_repin_proxy && fresh.watchdog_check);
        apply_setting(&st, "ram_cap_mb", serde_json::json!(20000)).unwrap();
        apply_setting(&st, "cpu_cap_pct", serde_json::json!(75)).unwrap();
        let s = apply_setting(&st, "net_kbps", serde_json::json!(512)).unwrap();
        assert_eq!((s.ram_cap_mb, s.cpu_cap_pct, s.net_kbps), (8192, 75, 512));
        assert!(apply_setting(&st, "net_kbps", serde_json::json!("x")).is_err());
        let s = apply_setting(&st, "vpn_provider", serde_json::json!("generic")).unwrap();
        assert_eq!(st.watchdog.lock().unwrap().provider, "generic");
        assert!(apply_setting(&st, "vpn_provider", serde_json::json!("nord")).is_err());
        assert!(apply_setting(&st, "bogus", serde_json::json!(1)).is_err());
        let disk: Settings = read_json(&st.dirs.settings());
        assert_eq!((disk.ram_cap_mb, disk.cpu_cap_pct, disk.net_kbps, disk.vpn_provider.as_str()), (8192, 75, 512, "generic"));
        assert_eq!(s.net_kbps, 512);
        // older settings.json without the new keys still loads with defaults
        fs::write(st.dirs.settings(), r#"{"theme":"dark","watchdogPin":"us-nyc-wg-301"}"#).unwrap();
        let old: Settings = read_json(&st.dirs.settings());
        assert_eq!((old.ram_cap_mb, old.net_kbps, old.vpn_provider.as_str(), old.watchdog_pin.as_str()), (0, 0, "off", "us-nyc-wg-301"));
        // the pre-split key still lands on the relay toggle (one key per file: both together are a duplicate)
        fs::write(st.dirs.settings(), r#"{"watchdog_auto_repin":true}"#).unwrap();
        let mig: Settings = read_json(&st.dirs.settings());
        assert!(mig.watchdog_auto_repin_relay && !mig.watchdog_auto_repin_proxy);
        fs::write(st.dirs.settings(), r#"{"watchdogAutoRepin":true}"#).unwrap();
        let mig: Settings = read_json(&st.dirs.settings());
        assert!(mig.watchdog_auto_repin_relay);
        // both repair toggles are independent
        apply_setting(&st, "watchdog_auto_repin_relay", serde_json::json!(true)).unwrap();
        let s = apply_setting(&st, "watchdog_auto_repin_proxy", serde_json::json!(true)).unwrap();
        assert!(s.watchdog_auto_repin_proxy && s.watchdog_auto_repin_relay);
        let s = apply_setting(&st, "watchdog_auto_repin_relay", serde_json::json!(false)).unwrap();
        assert!(!s.watchdog_auto_repin_relay && s.watchdog_auto_repin_proxy);
        assert!(apply_setting(&st, "watchdog_check", serde_json::json!(false)).is_ok());
        assert!(apply_setting(&st, "watchdog_check", serde_json::json!("x")).is_err());
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn cookie_backup_copy() {
        let st = tmp_state();
        let src = st.dirs.root.join("cookies.sqlite");
        {
            let c = rusqlite::Connection::open(&src).unwrap();
            c.execute_batch("CREATE TABLE moz_cookies(name TEXT); INSERT INTO moz_cookies VALUES('a'),('b');").unwrap();
        }
        let dst = st.dirs.root.join("copy.sqlite");
        sqlite_copy(&src, &dst).unwrap();
        let c = rusqlite::Connection::open(&dst).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM moz_cookies", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        drop(c);
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn template_fields_whitelist() {
        let mut raw = serde_json::Map::new();
        raw.insert("engine".into(), "camoufox".into());
        raw.insert("screenW".into(), 100.into());
        raw.insert("proxyId".into(), "p1".into());
        raw.insert("name".into(), "n".into());
        let f = clean_template_fields(&raw).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f["screenW"], 640);
        raw.insert("engine".into(), "netscape".into());
        assert!(clean_template_fields(&raw).is_err());
        raw.insert("engine".into(), "custom".into());
        assert!(clean_template_fields(&raw).unwrap_err().contains("customExe"));
        raw.insert("engine".into(), "chromium".into());
        assert_eq!(clean_template_fields(&raw).unwrap()["engine"], "chromium");
    }

    #[test]
    fn history_cap_and_trash_records() {
        let st = tmp_state();
        let mut p = default_profile();
        p.id = "abc12345".into();
        p.name = "n".into();
        for _ in 0..(HISTORY_CAP + 5) { hist(&st, "start", Some(&p), "x"); }
        let items: Vec<HistEvent> = read_list(&st.dirs.history());
        assert_eq!(items.len(), HISTORY_CAP);
        assert_eq!(items[0].profile_id.as_deref(), Some("abc12345"));
        let rec = TrashRec { deleted_at: 1.0, data_kept: true, profile: p };
        write_json(&st.dirs.trash(), &vec![rec]).unwrap();
        let back = load_trash(&st);
        assert_eq!(back.len(), 1);
        assert!(serde_json::to_string(&back[0]).unwrap().contains("\"deletedAt\""));
    }

    #[test]
    fn link_accept_inline_suffixes_name_applies_data_and_dedupes_proxies() {
        use base64::Engine;
        let st = tmp_state();
        let mut old = default_profile();
        old.id = "abc12345".into();
        old.name = "Linked".into();
        save_profiles(&st, &[old.clone()]).unwrap();
        write_json(&st.dirs.proxies(), &vec![Proxy {
            id: "px000001".into(), name: "old".into(), r#type: "http".into(), host: "1.1.1.1".into(), port: 8000,
            login: "u".into(), password: "p".into(), change_url: String::new(), last_check: None,
        }]).unwrap();
        let doc = serde_json::json!({
            "v": 1,
            "profile": {"name": "Linked", "engine": "mullvad", "platform": "windows", "tags": "from,link",
                        "proxyId": "new", "canvasMode": "off", "webglMode": "noise"},
            "proxies": [
                {"id": "old", "name": "reuse", "type": "http", "host": "1.1.1.1", "port": 8000, "login": "u", "password": "p"},
                {"id": "new", "name": "ny", "type": "socks5", "host": "2.2.2.2", "port": 1080, "login": "a", "password": "b"}
            ],
            "cookies": [{"host": ".example.com", "name": "sid", "value": "abc", "path": "/", "expiry": 2000000000}],
            "localStorage": [{"origin": "https://example.com", "key": "greeting", "value": "héllo"}]
        });
        let url = format!("antysnake://import?data={}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&doc).unwrap()));

        let preview = preview_link(&st, &url).unwrap();
        assert_eq!((preview.source.as_str(), preview.proxy_count, preview.cookie_count, preview.storage_count), ("inline", 2, 1, 1));
        assert_eq!(profiles(&st).len(), 1, "preview must not write");

        let (p, _) = accept_link(&st, &url).unwrap();
        assert_eq!(p.name, "Linked (2)");
        assert_eq!(p.canvas_mode, "off");
        let all = profiles(&st);
        assert_eq!(all.len(), 2);
        let listed = list_views(&st).unwrap();
        let in_list = listed.iter().find(|v| v.p.id == p.id).expect("link import must be listed immediately");
        assert_eq!(in_list.p.proxy_id, p.proxy_id);
        assert!(!in_list.running);
        let px = proxies(&st);
        assert_eq!(px.len(), 2, "only the new proxy is created");
        assert_eq!(p.proxy_id, px[1].id);
        assert_eq!((px[1].host.as_str(), px[1].r#type.as_str()), ("2.2.2.2", "socks5"));

        let data = st.dirs.profiledata().join(&p.id);
        let c = rusqlite::Connection::open(data.join("cookies.sqlite")).unwrap();
        let (host, name, value, oa): (String, String, String, String) = c.query_row(
            "SELECT host, name, value, originAttributes FROM moz_cookies", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap();
        assert_eq!((host.as_str(), name.as_str(), value.as_str()), (".example.com", "sid", "abc"));
        assert_eq!(oa, "^firstPartyDomain=example.com");
        drop(c);

        let ls = data.join("storage/default/https+++example.com^firstPartyDomain=example.com/ls/data.sqlite");
        let c = rusqlite::Connection::open(ls).unwrap();
        let (conv, blob): (i64, Vec<u8>) = c.query_row("SELECT conversion_type, value FROM data WHERE key='greeting'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(conv, 0);
        let text: String = blob.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).map(|u| char::from_u32(u as u32).unwrap()).collect();
        assert_eq!(text, "héllo");

        let (again, _) = accept_link(&st, &url).unwrap();
        assert_eq!(again.name, "Linked (3)");
        assert_eq!(proxies(&st).len(), 2, "reuses the same host:port:login proxy");
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn concurrent_link_accepts_get_distinct_ids_and_names() {
        use base64::Engine;
        let st = tmp_state();
        let doc = serde_json::json!({
            "v": 1,
            "profile": {"name": "Twin", "engine": "firefox", "platform": "windows"},
            "cookies": [{"host": ".example.com", "name": "sid", "value": "v", "path": "/"}]
        });
        let url = format!("antysnake://import?data={}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&doc).unwrap()));
        let (a, b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| accept_link(&st, &url));
            let b = scope.spawn(|| accept_link(&st, &url));
            (a.join().unwrap().unwrap().0, b.join().unwrap().unwrap().0)
        });
        assert_ne!(a.id, b.id);
        assert_ne!(a.name, b.name);
        let names: HashSet<String> = load_profiles(&st).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, HashSet::from(["Twin".to_string(), "Twin (2)".to_string()]));
        assert!(st.dirs.profiledata().join(&a.id).join("cookies.sqlite").is_file());
        assert!(st.dirs.profiledata().join(&b.id).join("cookies.sqlite").is_file());
        let _ = fs::remove_dir_all(&st.dirs.root);
    }

    #[test]
    fn link_accept_bundle_extracts_data() {
        let st = tmp_state();
        let manifest = serde_json::json!({
            "v": 1,
            "profile": {"name": "From bundle", "engine": "firefox", "platform": "linux"},
            "proxies": [],
            "cookies": [],
            "localStorage": []
        });
        let path = st.dirs.link_tmp().join("b.zip");
        zip_with(&path, &[
            ("manifest.json", serde_json::to_vec(&manifest).unwrap().as_slice()),
            ("profiledata/prefs.js", b"user_pref(\"x\", 1);"),
            ("profiledata/storage/default/a", b"x"),
        ]);
        let bundle = link::read_bundle(&path, None, None).unwrap();
        assert_eq!(bundle.doc.profile["name"], "From bundle");
        let staged = st.dirs.profiledata().join(".test-link");
        fs::create_dir_all(&staged).unwrap();
        assert_eq!(link::extract_members(&path, &bundle.members, &staged).unwrap(), 2);
        assert_eq!(fs::read_to_string(staged.join("prefs.js")).unwrap(), "user_pref(\"x\", 1);");
        let _ = fs::remove_dir_all(&st.dirs.root);
    }
}
