//! Inbound deep links: `antysnake://import?...`.
//!
//! Two forms share one validated document: an inline base64url JSON payload and a remote
//! https zip bundle with a pinned SHA-256. Parsing is pure and always repeated on accept,
//! so the frontend only ever carries the URL between preview and accept.
use crate::import;
use crate::validate::{
    cpu_arch_ok, engine_ok, geolocation_ok, main_website_ok, mode_ok, platform_ok, proxy_type_ok,
    safe_member, spoof_mode_ok, trim_name, valid_id, valid_url, webgpu_mode_ok, webrtc_ok,
};
use crate::validate::PLATFORM_IDS;
use base64::Engine;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SCHEME: &str = "antysnake";
pub const HOST: &str = "import";
pub const MAX_INLINE_BYTES: usize = 512 * 1024;
pub const MAX_BUNDLE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const MAX_URL_LEN: usize = 800_000;
const MAX_PROXIES: usize = 500;
const MAX_COOKIES: usize = 20_000;
const MAX_STORAGE: usize = 20_000;
const MAX_ZIP_ENTRIES: usize = 100_000;
const MAX_UNPACKED: u64 = 4 * 1024 * 1024 * 1024;

/* ---------------- parsed document ---------------- */

#[derive(Debug, Clone, PartialEq)]
pub struct ProxySeed {
    pub id: String,
    pub name: String,
    pub r#type: String,
    pub host: String,
    pub port: u16,
    pub login: String,
    pub password: String,
    pub change_url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CookieSeed {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub expiry: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StorageSeed {
    pub origin: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Default)]
pub struct Doc {
    pub profile: Map<String, Value>,
    pub proxies: Vec<ProxySeed>,
    pub cookies: Vec<CookieSeed>,
    pub storage: Vec<StorageSeed>,
}

#[derive(Debug, Clone)]
pub enum Kind {
    Inline { bytes: usize },
    Remote { url: String, sha256: String, host: String, filename: String, bytes: u64, name_hint: Option<String>, engine_hint: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSummary {
    pub source: String,
    /// Remote bundle host; "inline link" for a data payload.
    pub source_host: String,
    pub name: String,
    pub engine: String,
    pub platform: String,
    pub proxy_count: usize,
    pub proxy_hosts: Vec<String>,
    pub cookie_count: usize,
    pub storage_count: usize,
    pub download_bytes: Option<u64>,
    pub filename: Option<String>,
}

/* ---------------- URL grammar ---------------- */

fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    if s.is_empty() { return Err("data is empty".into()); }
    if s.len() > MAX_INLINE_BYTES * 4 / 3 + 8 { return Err("inline payload is larger than 512 KiB".into()); }
    if !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'=')) {
        return Err("data is not valid base64url".into());
    }
    let unpadded = s.trim_end_matches('=');
    if s.len() - unpadded.len() > 2 { return Err("data is not valid base64url".into()); }
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(unpadded)
        .map_err(|_| "data is not valid base64url".to_string())?;
    if bytes.len() > MAX_INLINE_BYTES { return Err("inline payload is larger than 512 KiB".into()); }
    Ok(bytes)
}

fn reject_unknown(map: &Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{what}: unknown field “{}”", key.chars().take(40).collect::<String>()));
        }
    }
    Ok(())
}

fn str_field(map: &Map<String, Value>, key: &str, what: &str, max: usize) -> Result<Option<String>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => {
            if s.chars().count() > max { return Err(format!("{what}: {key} is longer than {max} characters")); }
            if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
                return Err(format!("{what}: {key} has control characters"));
            }
            Ok(Some(s.clone()))
        }
        Some(_) => Err(format!("{what}: {key} must be a string")),
    }
}

fn int_field(map: &Map<String, Value>, key: &str, what: &str) -> Result<Option<i64>, String> {
    match map.get(key) {
        None => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| format!("{what}: {key} must be an integer")),
    }
}

fn bool_field(map: &Map<String, Value>, key: &str, what: &str) -> Result<bool, String> {
    match map.get(key) {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{what}: {key} must be true or false")),
    }
}

const PROFILE_KEYS: [&str; 41] = [
    "name", "tags", "notes", "notesColor", "notesStyle", "mainWebsite", "platform", "engine",
    "customExe", "launchMode", "homepage", "proxyId", "userAgent", "timezone", "language", "cpu",
    "memory", "screenW", "screenH", "webglVendor", "webglRenderer", "mac", "deviceName", "dnt",
    "persistCookies", "webrtc", "statusId", "folderId", "ramCapMb", "cpuCapPct", "netKbps",
    "canvasMode", "webglMode", "webgpuMode", "clientRectsMode", "audioMode", "mediaDevices",
    "geolocation", "latitude", "longitude", "cpuArch",
];

const PROXY_KEYS: [&str; 8] = ["id", "name", "type", "host", "port", "login", "password", "changeUrl"];
const COOKIE_KEYS: [&str; 5] = ["host", "name", "value", "path", "expiry"];
const STORAGE_KEYS: [&str; 3] = ["origin", "key", "value"];

fn string_list<'a>(v: &'a Value, what: &str) -> Result<&'a Map<String, Value>, String> {
    v.as_object().ok_or_else(|| format!("{what} must be an object"))
}

fn parse_proxy(v: &Value, ix: usize, ids: &mut HashSet<String>) -> Result<ProxySeed, String> {
    let what = format!("proxies[{ix}]");
    let o = string_list(v, &what)?;
    reject_unknown(o, &PROXY_KEYS, &what)?;
    for key in ["id", "name", "type", "host"] {
        if !o.contains_key(key) { return Err(format!("{what}: {key} is required")); }
    }
    let id = str_field(o, "id", &what, 64)?.unwrap_or_default();
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
        return Err(format!("{what}: id must use letters, digits, - or _"));
    }
    if !ids.insert(id.clone()) { return Err(format!("{what}: duplicate proxy id “{id}”")); }
    let name = trim_name(&str_field(o, "name", &what, 60)?.unwrap_or_default()).map_err(|e| format!("{what}: {e}"))?;
    let r#type = str_field(o, "type", &what, 20)?.unwrap_or_default().to_ascii_lowercase();
    if !proxy_type_ok(&r#type) { return Err(format!("{what}: unsupported proxy type “{}”", r#type)); }
    let host = str_field(o, "host", &what, 255)?.unwrap_or_default();
    if !import::host_ok(host.trim()) { return Err(format!("{what}: invalid proxy host")); }
    let port = o.get("port").and_then(Value::as_i64).filter(|p| (1..=65535).contains(p))
        .ok_or_else(|| format!("{what}: port must be 1-65535"))? as u16;
    let login = str_field(o, "login", &what, 255)?.unwrap_or_default();
    let password = str_field(o, "password", &what, 255)?.unwrap_or_default();
    let change_url = str_field(o, "changeUrl", &what, 600)?.unwrap_or_default();
    if !change_url.is_empty() && !valid_url(&change_url) {
        return Err(format!("{what}: changeUrl must be an http(s) URL"));
    }
    Ok(ProxySeed {
        id, name, r#type, host: host.trim().to_string(), port,
        login, password, change_url,
    })
}

fn parse_cookie(v: &Value, ix: usize) -> Result<CookieSeed, String> {
    let what = format!("cookies[{ix}]");
    let o = string_list(v, &what)?;
    reject_unknown(o, &COOKIE_KEYS, &what)?;
    for key in ["host", "name", "value", "path"] {
        if !o.contains_key(key) { return Err(format!("{what}: {key} is required")); }
    }
    let host = str_field(o, "host", &what, 260)?.unwrap_or_default();
    let bare = host.strip_prefix('.').unwrap_or(&host);
    let host_ok = !bare.is_empty() && bare.len() <= 253
        && (bare.parse::<std::net::IpAddr>().is_ok()
            || bare.split('.').all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')));
    if !host_ok { return Err(format!("{what}: invalid cookie host")); }
    let name = str_field(o, "name", &what, 256)?.unwrap_or_default();
    if name.is_empty() || name.bytes().any(|b| matches!(b, b';' | b'=' | b',' | b' ') || b.is_ascii_control()) {
        return Err(format!("{what}: invalid cookie name"));
    }
    let value = str_field(o, "value", &what, 4096)?.unwrap_or_default();
    if value.bytes().any(|b| b.is_ascii_control() && b != b'\t') { return Err(format!("{what}: invalid cookie value")); }
    let path = str_field(o, "path", &what, 1024)?.unwrap_or_default();
    if !path.starts_with('/') || path.bytes().any(|b| b.is_ascii_control() || b == b';') {
        return Err(format!("{what}: cookie path must start with /"));
    }
    let expiry = match o.get("expiry") {
        None => None,
        Some(v) => Some(v.as_i64().filter(|n| *n >= 0).ok_or_else(|| format!("{what}: expiry must be a unix timestamp"))?),
    };
    Ok(CookieSeed { host, name, value, path, expiry })
}

fn parse_storage(v: &Value, ix: usize) -> Result<StorageSeed, String> {
    let what = format!("localStorage[{ix}]");
    let o = string_list(v, &what)?;
    reject_unknown(o, &STORAGE_KEYS, &what)?;
    for key in ["origin", "key", "value"] {
        if !o.contains_key(key) { return Err(format!("{what}: {key} is required")); }
    }
    let origin = str_field(o, "origin", &what, 400)?.unwrap_or_default();
    let parsed = url::Url::parse(&origin).map_err(|_| format!("{what}: origin is not a URL"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none()
        || !parsed.username().is_empty() || parsed.password().is_some() || parsed.query().is_some()
        || parsed.fragment().is_some() || !matches!(parsed.path(), "" | "/") {
        return Err(format!("{what}: origin must look like https://example.com"));
    }
    let key = str_field(o, "key", &what, 1024)?.unwrap_or_default();
    if key.is_empty() { return Err(format!("{what}: key is empty")); }
    let value = str_field(o, "value", &what, 256 * 1024)?.unwrap_or_default();
    Ok(StorageSeed { origin: parsed.origin().ascii_serialization(), key, value })
}

fn parse_doc(v: &Value, kind_hint: Option<&str>, require_identity: bool) -> Result<Doc, String> {
    let root = v.as_object().ok_or("payload must be a JSON object")?;
    reject_unknown(root, &["v", "profile", "proxies", "cookies", "localStorage"], "payload")?;
    match root.get("v") {
        Some(Value::Number(n)) if n.as_i64() == Some(1) => {}
        Some(_) => return Err("payload: v must be 1".into()),
        None => return Err("payload: v is required".into()),
    }
    let profile = root.get("profile").and_then(Value::as_object).ok_or("payload: profile is required")?;
    reject_unknown(profile, &PROFILE_KEYS, "profile")?;
    let mut clean = Map::new();

    let mut engine = str_field(profile, "engine", "profile", 30)?.unwrap_or_default().to_ascii_lowercase();
    if engine.is_empty() {
        if let Some(hint) = kind_hint { engine = hint.to_string(); }
    }
    if engine.is_empty() { return Err("profile: engine is required".into()); }
    if !engine_ok(&engine) { return Err(format!("profile: unsupported engine “{engine}”")); }
    clean.insert("engine".into(), Value::String(engine));

    let mut name = str_field(profile, "name", "profile", 60)?.unwrap_or_default();
    if name.trim().is_empty() && !require_identity {
        name = String::new();
    }
    if name.trim().is_empty() && require_identity { return Err("profile: name is required".into()); }
    if !name.is_empty() { clean.insert("name".into(), Value::String(trim_name(&name)?)); }

    for key in [
        "tags", "notes", "notesColor", "notesStyle", "customExe", "homepage", "userAgent", "timezone",
        "language", "cpu", "memory", "webglVendor", "webglRenderer", "mac", "deviceName", "latitude",
        "longitude",
    ] {
        if let Some(s) = str_field(profile, key, "profile", 400)? {
            clean.insert(key.into(), Value::String(s));
        }
    }
    for (key, max) in [("ramCapMb", i32::MAX), ("cpuCapPct", i32::MAX), ("netKbps", i32::MAX)] {
        if let Some(n) = int_field(profile, key, "profile")? {
            if !(0..=max as i64).contains(&n) { return Err(format!("profile: {key} is out of range")); }
            clean.insert(key.into(), Value::Number(n.into()));
        }
    }
    for key in ["screenW", "screenH"] {
        if let Some(n) = int_field(profile, key, "profile")? {
            if !(320..=10000).contains(&n) { return Err(format!("profile: {key} must be 320-10000")); }
            clean.insert(key.into(), Value::Number(n.into()));
        }
    }
    for key in ["dnt", "persistCookies"] {
        if profile.contains_key(key) {
            clean.insert(key.into(), Value::Bool(bool_field(profile, key, "profile")?));
        }
    }
    for key in ["statusId", "folderId"] {
        if let Some(s) = str_field(profile, key, "profile", 24)? {
            if !s.is_empty() && !valid_id(&s) { return Err(format!("profile: {key} is not an id")); }
            clean.insert(key.into(), Value::String(s));
        }
    }
    if let Some(s) = str_field(profile, "proxyId", "profile", 64)? {
        clean.insert("proxyId".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "platform", "profile", 20)? {
        if !platform_ok(&s) { return Err(format!("profile: platform must be one of {}", PLATFORM_IDS.join(", "))); }
        clean.insert("platform".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "mainWebsite", "profile", 30)? {
        if !main_website_ok(&s) { return Err("profile: mainWebsite is not a known site id".into()); }
        clean.insert("mainWebsite".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "launchMode", "profile", 20)? {
        if !mode_ok(&s) { return Err("profile: launchMode must be direct or playwright".into()); }
        clean.insert("launchMode".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "webrtc", "profile", 20)? {
        if !webrtc_ok(&s) { return Err("profile: webrtc must be auto, disable or disable_udp".into()); }
        clean.insert("webrtc".into(), Value::String(s));
    }
    for key in ["canvasMode", "webglMode", "clientRectsMode", "audioMode"] {
        if let Some(s) = str_field(profile, key, "profile", 10)? {
            if !spoof_mode_ok(&s) { return Err(format!("profile: {key} must be noise, real or off")); }
            clean.insert(key.into(), Value::String(s));
        }
    }
    if let Some(s) = str_field(profile, "webgpuMode", "profile", 10)? {
        if !webgpu_mode_ok(&s) { return Err("profile: webgpuMode must be real or off".into()); }
        clean.insert("webgpuMode".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "geolocation", "profile", 10)? {
        if !geolocation_ok(&s) { return Err("profile: geolocation must be auto or manual".into()); }
        clean.insert("geolocation".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "cpuArch", "profile", 10)? {
        if !cpu_arch_ok(&s) { return Err("profile: cpuArch must be x86_64, x86 or arm64".into()); }
        clean.insert("cpuArch".into(), Value::String(s));
    }
    if let Some(s) = str_field(profile, "mediaDevices", "profile", 20)? {
        if crate::validate::media_devices(&s).is_none() { return Err("profile: mediaDevices must look like 2/2/1".into()); }
        clean.insert("mediaDevices".into(), Value::String(s));
    }
    if let Some(s) = clean.get("homepage").and_then(Value::as_str) {
        if !s.is_empty() && !valid_url(s) { return Err("profile: homepage must be an http(s) URL".into()); }
    }
    if let Some(s) = clean.get("timezone").and_then(Value::as_str) {
        if !import::timezone_ok(s) { return Err(format!("profile: timezone “{s}” is not an IANA name")); }
    }
    if let Some(s) = clean.get("language").and_then(Value::as_str) {
        if !import::language_ok(s) { return Err(format!("profile: language “{s}” is invalid")); }
    }

    let mut proxies = Vec::new();
    let mut ids = HashSet::new();
    match root.get("proxies") {
        None => {}
        Some(Value::Array(a)) => {
            if a.len() > MAX_PROXIES { return Err(format!("too many proxies (max {MAX_PROXIES})")); }
            for (i, p) in a.iter().enumerate() { proxies.push(parse_proxy(p, i, &mut ids)?); }
        }
        Some(_) => return Err("proxies must be an array".into()),
    }
    if let Some(pid) = clean.get("proxyId").and_then(Value::as_str) {
        if !pid.is_empty() {
            if !ids.contains(pid) { return Err(format!("profile: proxyId “{pid}” is not defined in proxies")); }
        } else {
            clean.remove("proxyId");
        }
    }

    let mut cookies = Vec::new();
    match root.get("cookies") {
        None => {}
        Some(Value::Array(a)) => {
            if a.len() > MAX_COOKIES { return Err(format!("too many cookies (max {MAX_COOKIES})")); }
            for (i, c) in a.iter().enumerate() { cookies.push(parse_cookie(c, i)?); }
        }
        Some(_) => return Err("cookies must be an array".into()),
    }
    let mut storage = Vec::new();
    match root.get("localStorage") {
        None => {}
        Some(Value::Array(a)) => {
            if a.len() > MAX_STORAGE { return Err(format!("too many localStorage entries (max {MAX_STORAGE})")); }
            for (i, s) in a.iter().enumerate() { storage.push(parse_storage(s, i)?); }
        }
        Some(_) => return Err("localStorage must be an array".into()),
    }
    Ok(Doc { profile: clean, proxies, cookies, storage })
}

/// Validate the semantic profile patch with the store's own profile validation.
fn validate_profile(doc: &mut Doc, name_hint: Option<&str>, engine_hint: Option<&str>) -> Result<(), String> {
    if doc.profile.get("name").and_then(Value::as_str).map_or(true, |n| n.trim().is_empty()) {
        let hint = name_hint.map(str::trim).filter(|n| !n.is_empty()).ok_or("profile: name is required")?;
        doc.profile.insert("name".into(), Value::String(trim_name(hint)?));
    }
    if doc.profile.get("engine").is_none() {
        let hint = engine_hint.ok_or("profile: engine is required")?;
        if !engine_ok(hint) { return Err(format!("engine hint “{hint}” is not a supported engine")); }
        doc.profile.insert("engine".into(), Value::String(hint.into()));
    }
    crate::commands::import_validate(&doc.profile)
}

pub fn parse_document(v: &Value, name_hint: Option<&str>, engine_hint: Option<&str>) -> Result<Doc, String> {
    let engine = engine_hint.map(|e| e.trim().to_ascii_lowercase());
    if let Some(e) = &engine {
        if !e.is_empty() && !engine_ok(e) { return Err(format!("engine hint “{e}” is not a supported engine")); }
    }
    let mut doc = parse_doc(v, engine.as_deref(), name_hint.is_none())?;
    validate_profile(&mut doc, name_hint, engine.as_deref())?;
    Ok(doc)
}

fn inline_doc(data: &str) -> Result<(Doc, usize), String> {
    let bytes = base64_decode(data)?;
    let text = String::from_utf8(bytes.clone()).map_err(|_| "data is not UTF-8 JSON".to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("data is not valid JSON: {e}"))?;
    let doc = parse_document(&value, None, None)?;
    Ok((doc, bytes.len()))
}

/// Parse the link grammar and fully validate inline documents. Remote bundles are downloaded by
/// [`download`] and their manifest parsed by [`read_bundle`], since it lives inside the zip.
pub fn parse_url(raw: &str) -> Result<(Kind, Option<Doc>), String> {
    let raw = raw.trim();
    if raw.is_empty() { return Err("empty link".into()); }
    if raw.len() > MAX_URL_LEN { return Err("link is too long".into()); }
    let url = url::Url::parse(raw).map_err(|_| "link is not a valid URL".to_string())?;
    if url.scheme() != SCHEME { return Err(format!("link must use {SCHEME}://")); }
    if url.host_str() != Some(HOST) { return Err(format!("link must use {SCHEME}://{HOST}")); }
    if !matches!(url.path(), "" | "/") || url.fragment().is_some() {
        return Err("link must be antysnake://import?… with no path or fragment".into());
    }
    let mut params: Vec<(String, String)> = Vec::new();
    let mut seen = HashSet::new();
    for (k, v) in url.query_pairs() {
        if !seen.insert(k.to_string()) { return Err(format!("duplicate query parameter “{k}”")); }
        params.push((k.into_owned(), v.into_owned()));
    }
    if params.is_empty() { return Err("link has no parameters".into()); }
    let get = |key: &str| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let has = |key: &str| params.iter().any(|(k, _)| k == key);
    let kind = (has("data"), has("url"), has("sha256"));
    match kind {
        (true, false, false) => {
            for (k, _) in &params {
                if k != "data" { return Err(format!("unknown query parameter “{k}”")); }
            }
            let (doc, bytes) = inline_doc(&get("data").unwrap_or_default())?;
            Ok((Kind::Inline { bytes }, Some(doc)))
        }
        (false, true, true) => {
            for (k, _) in &params {
                if !matches!(k.as_str(), "url" | "sha256" | "name" | "engine") {
                    return Err(format!("unknown query parameter “{k}”"));
                }
            }
            let remote = get("url").unwrap_or_default();
            let parsed = url::Url::parse(&remote).map_err(|_| "url parameter is not a valid URL".to_string())?;
            if parsed.scheme() != "https" { return Err("remote bundle must use https://".into()); }
            if parsed.host_str().is_none() { return Err("remote bundle URL has no host".into()); }
            let sha = get("sha256").unwrap_or_default();
            if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("sha256 must be exactly 64 hex characters".into());
            }
            let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
            let filename = parsed.path_segments().and_then(|s| s.last()).filter(|s| !s.is_empty())
                .unwrap_or("bundle.zip").chars().take(120).collect::<String>();
            if let Some(n) = get("name") { if n.trim().chars().count() > 60 { return Err("name hint is longer than 60 characters".into()); } }
            if let Some(e) = get("engine") {
                if !e.is_empty() && !engine_ok(&e.to_ascii_lowercase()) { return Err(format!("engine hint “{e}” is not a supported engine")); }
            }
            Ok((Kind::Remote {
                url: remote, sha256: sha.to_ascii_lowercase(), host, filename, bytes: 0,
                name_hint: get("name").map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
                engine_hint: get("engine").map(|e| e.trim().to_ascii_lowercase()).filter(|e| !e.is_empty()),
            }, None))
        }
        (true, false, true) => Err("data links do not take sha256".into()),
        (true, true, false) => Err("use either data or url + sha256".into()),
        (false, true, false) => Err("remote bundle needs sha256 (64 hex characters)".into()),
        (false, false, true) => Err("sha256 needs a url".into()),
        (true, true, true) => Err("use either data or url + sha256, not both".into()),
        (false, false, false) => Err("link needs data or url + sha256".into()),
    }
}

/* ---------------- remote bundle ---------------- */

pub fn download(url: &str, sha256: &str, dest: &Path) -> Result<u64, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .map_err(|e| format!("download client: {e}"))?;
    let mut response = client.get(url).send().map_err(|e| format!("download failed: {e}"))?;
    if !response.status().is_success() { return Err(format!("download failed: HTTP {}", response.status())); }
    if response.url().scheme() != "https" { return Err("download redirected away from https".into()); }
    if response.content_length().is_some_and(|n| n > MAX_BUNDLE_BYTES) { return Err("bundle is larger than 512 MiB".into()); }
    let mut file = fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = response.read(&mut buf).map_err(|e| format!("download failed: {e}"))?;
        if n == 0 { break; }
        total += n as u64;
        if total > MAX_BUNDLE_BYTES {
            let _ = fs::remove_file(dest);
            return Err("bundle is larger than 512 MiB".into());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    file.flush().map_err(|e| e.to_string())?;
    let got = hex::encode(hasher.finalize());
    if !got.eq_ignore_ascii_case(sha256) {
        let _ = fs::remove_file(dest);
        return Err(format!("sha256 mismatch (got {})", &got[..12]));
    }
    Ok(total)
}

pub struct Bundle {
    pub doc: Doc,
    pub members: Vec<(usize, String, u64)>,
}

/// Read the manifest and collect `profiledata/` members from an already hash-verified zip.
pub fn read_bundle(path: &Path, name_hint: Option<&str>, engine_hint: Option<&str>) -> Result<Bundle, String> {
    let mut za = zip::ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("not a zip bundle: {e}"))?;
    if za.len() > MAX_ZIP_ENTRIES { return Err("too many entries in bundle".into()); }
    let mut manifest: Option<(usize, u64)> = None;
    let mut members = Vec::new();
    let mut seen = HashSet::new();
    let mut unpacked = 0u64;
    for i in 0..za.len() {
        let entry = za.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| "bundle path is not UTF-8".to_string())?.to_string();
        if !safe_member(&name) || entry.enclosed_name().is_none() {
            return Err(format!("unsafe path in bundle: {}", name.chars().take(80).collect::<String>()));
        }
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) { return Err("symlinks are not allowed".into()); }
        if !seen.insert(name.to_ascii_lowercase()) { return Err("duplicate entry in bundle".into()); }
        unpacked = unpacked.saturating_add(entry.size());
        if name == "manifest.json" {
            manifest = Some((i, entry.size()));
        } else if let Some(rel) = name.strip_prefix("profiledata/") {
            if !entry.is_dir() && !rel.is_empty() { members.push((i, rel.to_string(), entry.size())); }
        } else if !entry.is_dir() {
            return Err(format!("unexpected bundle entry “{}”", name.chars().take(80).collect::<String>()));
        }
    }
    if unpacked > MAX_UNPACKED { return Err("bundle is too large unpacked".into()); }
    let (mi, size) = manifest.ok_or("bundle has no manifest.json")?;
    if size > MAX_MANIFEST_BYTES { return Err("manifest.json is larger than 512 KiB".into()); }
    let mut raw = String::new();
    za.by_index(mi).map_err(|e| e.to_string())?.take(MAX_MANIFEST_BYTES + 1).read_to_string(&mut raw)
        .map_err(|e| format!("manifest.json: {e}"))?;
    if raw.len() as u64 > MAX_MANIFEST_BYTES { return Err("manifest.json is larger than 512 KiB".into()); }
    let value: Value = serde_json::from_str(&raw).map_err(|e| format!("manifest.json: {e}"))?;
    let doc = parse_document(&value, name_hint, engine_hint)?;
    let _ = unpacked;
    Ok(Bundle { doc, members })
}

pub fn extract_members(path: &Path, members: &[(usize, String, u64)], dest: &Path) -> Result<usize, String> {
    let mut za = zip::ZipArchive::new(fs::File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("not a zip bundle: {e}"))?;
    let mut written = 0u64;
    for (i, rel, size) in members {
        let target = rel.split('/').fold(dest.to_path_buf(), |p, part| p.join(part));
        if !target.starts_with(dest) { return Err("unsafe path in bundle".into()); }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut entry = za.by_index(*i).map_err(|e| e.to_string())?;
        let mut out = fs::File::create(&target).map_err(|e| format!("{rel}: {e}"))?;
        let n = std::io::copy(&mut (&mut entry).take(size + 1), &mut out).map_err(|e| format!("{rel}: {e}"))?;
        if n > *size { return Err(format!("{rel}: entry is larger than declared")); }
        written += n;
        if written > MAX_UNPACKED { return Err("bundle is too large unpacked".into()); }
    }
    Ok(members.len())
}

/* ---------------- profile data helpers ---------------- */

pub fn summarize(kind: &Kind, doc: &Doc) -> LinkSummary {
    let (source, host, link_bytes, filename) = match kind {
        Kind::Inline { bytes } => ("inline".to_string(), "inline link".to_string(), Some(*bytes as u64), None),
        Kind::Remote { host, filename, bytes, .. } => ("remote".to_string(), host.clone(), Some(*bytes), Some(filename.clone())),
    };
    let mut hosts: Vec<String> = Vec::new();
    for p in &doc.proxies {
        if !hosts.iter().any(|h| h.eq_ignore_ascii_case(&p.host)) { hosts.push(p.host.clone()); }
    }
    hosts.truncate(8);
    LinkSummary {
        source,
        source_host: host,
        name: doc.profile.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
        engine: doc.profile.get("engine").and_then(Value::as_str).unwrap_or_default().to_string(),
        platform: doc.profile.get("platform").and_then(Value::as_str).unwrap_or("windows").to_string(),
        proxy_count: doc.proxies.len(),
        proxy_hosts: hosts,
        cookie_count: doc.cookies.len(),
        storage_count: doc.storage.len(),
        download_bytes: link_bytes,
        filename,
    }
}

/// First free variant of `desired`, lower-case compared, suffixed " (2)", " (3)"…
pub fn unique_name(existing: &HashSet<String>, desired: &str) -> String {
    let base: String = desired.trim().chars().take(60).collect();
    let base = if base.is_empty() { "profile".to_string() } else { base };
    if !existing.contains(&base.to_lowercase()) { return base; }
    for n in 2..=9999usize {
        let suffix = format!(" ({n})");
        let room = 60usize.saturating_sub(suffix.chars().count());
        let stem: String = base.chars().take(room).collect();
        let candidate = format!("{stem}{suffix}");
        if !existing.contains(&candidate.to_lowercase()) { return candidate; }
    }
    format!("{}{}", base.chars().take(54).collect::<String>(), " (copy)")
}

fn base_domain(host: &str) -> String {
    let host = host.trim_start_matches('.').to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() || !host.contains('.') { return host; }
    const TWO: [&str; 12] = [
        "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "co.nz", "co.jp", "co.kr",
        "com.br", "com.tr", "co.za",
    ];
    let labels: Vec<&str> = host.split('.').collect();
    let n = if TWO.iter().any(|s| host == *s || host.ends_with(&format!(".{s}"))) { 3 } else { 2 };
    labels[labels.len().saturating_sub(n)..].join(".")
}

fn origin_suffix(engine: &str, host: &str) -> String {
    if engine == "mullvad" { format!("^firstPartyDomain={}", base_domain(host)) } else { String::new() }
}

const COOKIE_SCHEMA: &str = "CREATE TABLE moz_cookies (id INTEGER PRIMARY KEY, originAttributes TEXT NOT NULL DEFAULT '', name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, lastAccessed INTEGER, creationTime INTEGER, isSecure INTEGER, isHttpOnly INTEGER, inBrowserElement INTEGER DEFAULT 0, sameSite INTEGER DEFAULT 0, schemeMap INTEGER DEFAULT 0, isPartitionedAttributeSet INTEGER DEFAULT 0, updateTime INTEGER, CONSTRAINT moz_uniqueid UNIQUE (name, host, path, originAttributes))";
const STORAGE_SCHEMA: &str = "CREATE TABLE database( origin TEXT NOT NULL, usage INTEGER NOT NULL DEFAULT 0, last_vacuum_time INTEGER NOT NULL DEFAULT 0, last_analyze_time INTEGER NOT NULL DEFAULT 0, last_vacuum_size INTEGER NOT NULL DEFAULT 0);\
CREATE TABLE data( key TEXT PRIMARY KEY, utf16_length INTEGER NOT NULL, conversion_type INTEGER NOT NULL, compression_type INTEGER NOT NULL, last_access_time INTEGER NOT NULL DEFAULT 0, value BLOB NOT NULL)";

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn apply_cookies(dir: &Path, engine: &str, cookies: &[CookieSeed]) -> Result<usize, String> {
    if cookies.is_empty() { return Ok(0); }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("cookies.sqlite");
    let fresh = !path.exists();
    let conn = rusqlite::Connection::open(&path).map_err(|e| format!("cookies.sqlite: {e}"))?;
    if fresh {
        conn.execute_batch(&format!("PRAGMA user_version=17;{COOKIE_SCHEMA};"))
            .map_err(|e| format!("cookies.sqlite: {e}"))?;
    }
    let now = now_ms() * 1000;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO moz_cookies(originAttributes,name,value,host,path,expiry,lastAccessed,creationTime,isSecure,isHttpOnly,sameSite,updateTime) \
             VALUES(?1,?2,?3,?4,?5,?6,?7,?7,1,0,1,?7) \
             ON CONFLICT(name,host,path,originAttributes) DO UPDATE SET value=excluded.value, expiry=excluded.expiry, lastAccessed=excluded.lastAccessed, updateTime=excluded.updateTime",
        ).map_err(|e| e.to_string())?;
        for c in cookies {
            let expiry = c.expiry.map(|s| s.saturating_mul(1000));
            stmt.execute(rusqlite::params![origin_suffix(engine, &c.host), c.name, c.value, c.host, c.path, expiry, now])
                .map_err(|e| format!("cookie {}: {e}", c.name))?;
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    drop(conn);
    for side in ["cookies.sqlite-wal", "cookies.sqlite-shm"] { let _ = fs::remove_file(dir.join(side)); }
    Ok(cookies.len())
}

fn storage_dir(origin: &url::Url, engine: &str) -> String {
    let host = origin.host_str().unwrap_or_default();
    let mut encoded = host.replace(':', "+");
    if let Some(port) = origin.port() { encoded.push('+'); encoded.push_str(&port.to_string()); }
    format!("{}+++{}{}", origin.scheme(), encoded, origin_suffix(engine, host))
}

pub fn apply_storage(dir: &Path, engine: &str, entries: &[StorageSeed]) -> Result<usize, String> {
    if entries.is_empty() { return Ok(0); }
    let mut by_origin: Vec<(url::Url, Vec<&StorageSeed>)> = Vec::new();
    for e in entries {
        let origin = url::Url::parse(&e.origin).map_err(|_| format!("origin {}", e.origin))?;
        match by_origin.iter_mut().find(|(o, _)| o.origin() == origin.origin()) {
            Some((_, list)) => list.push(e),
            None => by_origin.push((origin, vec![e])),
        }
    }
    let now = now_ms();
    for (origin, list) in by_origin {
        let dir = dir.join("storage/default").join(storage_dir(&origin, engine));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let db = dir.join("ls").tap_mkdir()?;
        let path = db.join("data.sqlite");
        let fresh = !path.exists();
        let conn = rusqlite::Connection::open(&path).map_err(|e| format!("localStorage: {e}"))?;
        if fresh {
            conn.execute_batch(&format!("PRAGMA user_version=80;{STORAGE_SCHEMA};"))
                .map_err(|e| format!("localStorage: {e}"))?;
        }
        let oa = format!("{}{}", origin.as_str(), origin_suffix(engine, origin.host_str().unwrap_or_default()));
        conn.execute("INSERT OR IGNORE INTO database(origin) VALUES(?1)", [&oa]).map_err(|e| e.to_string())?;
        let usage: i64 = conn.query_row("SELECT COALESCE(SUM(utf16_length),0) FROM data", [], |r| r.get(0)).unwrap_or(0);
        conn.execute("UPDATE database SET usage=?1 WHERE origin=?2 AND last_vacuum_time=0", rusqlite::params![usage, oa]).map_err(|e| e.to_string())?;
        {
            let mut stmt = conn.prepare_cached(
                "INSERT INTO data(key,utf16_length,conversion_type,compression_type,last_access_time,value) VALUES(?1,?2,?3,0,?4,?5) \
                 ON CONFLICT(key) DO UPDATE SET utf16_length=excluded.utf16_length, conversion_type=excluded.conversion_type, last_access_time=excluded.last_access_time, value=excluded.value",
            ).map_err(|e| e.to_string())?;
            for entry in list {
                let utf16 = entry.value.chars().count() as i64;
                let (conversion, bytes) = if entry.value.bytes().all(|b| b.is_ascii()) {
                    (1i64, entry.value.as_bytes().to_vec())
                } else {
                    (0i64, entry.value.encode_utf16().flat_map(|u| u.to_le_bytes()).collect())
                };
                stmt.execute(rusqlite::params![entry.key, utf16, conversion, now, bytes])
                    .map_err(|e| format!("localStorage {}: {e}", entry.key))?;
            }
        }
        let usage: i64 = conn.query_row("SELECT COALESCE(SUM(utf16_length),0) FROM data", [], |r| r.get(0)).unwrap_or(0);
        conn.execute("UPDATE database SET usage=?1 WHERE origin=?2", rusqlite::params![usage, oa]).map_err(|e| e.to_string())?;
        drop(conn);
        let mut usage_file = fs::File::create(db.join("usage")).map_err(|e| e.to_string())?;
        usage_file.write_all(b"B\nB\n").map_err(|e| e.to_string())?;
        usage_file.write_all(&[0u8; 6]).map_err(|e| e.to_string())?;
        usage_file.write_all(&(usage.max(0) as u64).to_be_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(entries.len())
}

trait TapMkdir { fn tap_mkdir(&self) -> Result<PathBuf, String>; }
impl TapMkdir for PathBuf {
    fn tap_mkdir(&self) -> Result<PathBuf, String> {
        fs::create_dir_all(self).map_err(|e| e.to_string())?;
        Ok(self.clone())
    }
}

static PENDING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Hold a link until the webview asks for it (cold start).
pub fn set_pending(url: String) { *PENDING.lock().unwrap() = Some(url); }

/// Take the held link, if any.
pub fn take_pending() -> Option<String> { PENDING.lock().unwrap().take() }

/// Pull the first `antysnake://` argument out of a process command line.
pub fn extract_url<I, S>(args: I) -> Option<String>
where I: IntoIterator<Item = S>, S: AsRef<str> {
    args.into_iter().map(|a| a.as_ref().trim_matches('"').to_string())
        .find(|a| a.to_ascii_lowercase().starts_with("antysnake://"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use serde_json::json;

    fn enc(v: Value) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&v).unwrap())
    }

    fn doc_json() -> Value {
        json!({
            "v": 1,
            "profile": {"name": "Linked", "engine": "firefox", "platform": "windows",
                        "tags": "a,b", "timezone": "Europe/Berlin", "language": "de-DE",
                        "screenW": 1920, "screenH": 1080, "canvasMode": "off", "webglMode": "noise",
                        "webrtc": "disable", "proxyId": "px1"},
            "proxies": [{"id": "px1", "name": "NY", "type": "socks5", "host": "1.2.3.4", "port": 1080,
                         "login": "u", "password": "p"}],
            "cookies": [{"host": ".example.com", "name": "sid", "value": "v", "path": "/"}],
            "localStorage": [{"origin": "https://example.com", "key": "k", "value": "v"}]
        })
    }

    #[test]
    fn inline_roundtrip() {
        let url = format!("antysnake://import?data={}", enc(doc_json()));
        let (kind, doc) = parse_url(&url).unwrap();
        assert!(matches!(kind, Kind::Inline { bytes } if bytes > 0));
        let doc = doc.unwrap();
        assert_eq!(doc.profile["name"], "Linked");
        assert_eq!(doc.profile["proxyId"], "px1");
        assert_eq!(doc.proxies[0].r#type, "socks5");
        assert_eq!(doc.cookies.len(), 1);
        assert_eq!(doc.storage[0].origin, "https://example.com");
        let mut existing = HashSet::new();
        existing.insert("linked".into());
        assert_eq!(unique_name(&existing, "Linked"), "Linked (2)");
        existing.insert("linked (2)".into());
        assert_eq!(unique_name(&existing, "Linked"), "Linked (3)");
    }

    #[test]
    fn padded_base64_is_accepted() {
        let raw = enc(doc_json());
        let no_pad = raw.trim_end_matches('=');
        let padded = if no_pad.len() % 4 == 0 { no_pad.to_string() } else { format!("{no_pad}{}", "=".repeat(4 - no_pad.len() % 4)) };
        let url = format!("antysnake://import?data={padded}");
        assert!(parse_url(&url).is_ok());
    }

    #[test]
    fn bad_base64_and_bad_scheme() {
        assert!(parse_url("antysnake://import?data=!!!!").unwrap_err().contains("base64url"));
        assert!(parse_url("antysnake://import?data=a").unwrap_err().contains("base64url"));
        assert!(parse_url("https://import?data=abc").unwrap_err().contains("antysnake://"));
        assert!(parse_url("antysnake://other?data=abc").unwrap_err().contains("antysnake://import"));
        assert!(parse_url("antysnake://import?bogus=1").unwrap_err().contains("needs data"));
        assert!(parse_url("antysnake://import?data=abc&extra=1").unwrap_err().contains("unknown"));
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let mut v = doc_json();
        v["profile"]["bogus"] = json!(1);
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("unknown field"));
        let mut v = doc_json();
        v["proxies"][0]["type"] = json!("ssh");
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("unsupported proxy type"));
        let mut v = doc_json();
        v["profile"]["canvasMode"] = json!("sparkle");
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("canvasMode"));
        let mut v = doc_json();
        v["profile"]["engine"] = json!("opera");
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("unsupported engine"));
        let mut v = doc_json();
        v["profile"]["screenW"] = json!("1920");
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("integer"));
        let mut v = doc_json();
        v["profile"]["proxyId"] = json!("missing");
        let url = format!("antysnake://import?data={}", enc(v));
        assert!(parse_url(&url).unwrap_err().contains("not defined"));
    }

    #[test]
    fn oversized_payload() {
        let big = "x".repeat(MAX_INLINE_BYTES);
        let data = enc(json!({"v": 1, "profile": {"name": "x", "engine": "firefox", "notes": big}}));
        assert!(base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(&data).unwrap().len() > MAX_INLINE_BYTES);
        let err = parse_url(&format!("antysnake://import?data={data}")).unwrap_err();
        assert!(err.contains("512 KiB"), "{err}");
    }

    #[test]
    fn remote_grammar() {
        let sha = "a".repeat(64);
        let ok = format!("antysnake://import?url=https%3A%2F%2Fexample.com%2Fb.zip&sha256={sha}&name=Hint&engine=camoufox");
        let (kind, _) = parse_url(&ok).unwrap();
        assert!(matches!(kind, Kind::Remote { ref host, ref filename, .. } if host == "example.com" && filename == "b.zip"));
        assert!(parse_url(&format!("antysnake://import?url=http%3A%2F%2Fx.com%2Fa.zip&sha256={sha}")).unwrap_err().contains("https"));
        assert!(parse_url(&format!("antysnake://import?url=https%3A%2F%2Fexample.com%2Fa.zip&sha256=abc")).unwrap_err().contains("64 hex"));
        assert!(parse_url("antysnake://import?url=https%3A%2F%2Fexample.com%2Fa.zip").unwrap_err().contains("sha256"));
        assert!(parse_url(&format!("antysnake://import?url=file%3A%2F%2Fx%2Fa.zip&sha256={sha}")).unwrap_err().contains("https"));
        assert!(parse_url(&format!("antysnake://import?url=https%3A%2F%2Fx.com%2Fa.zip&sha256={sha}&engine=opera")).unwrap_err().contains("engine"));
    }

    #[test]
    fn manifest_hints_fill_identity() {
        let v = json!({"v": 1, "profile": {"platform": "windows"}});
        let doc = parse_document(&v, Some("Hinted"), Some("brave")).unwrap();
        assert_eq!(doc.profile["name"], "Hinted");
        assert_eq!(doc.profile["engine"], "brave");
        assert!(parse_document(&json!({"v": 1, "profile": {"name": "x"}}), None, None).unwrap_err().contains("engine"));
    }

    #[test]
    fn name_suffix_fits_cap() {
        let mut existing = HashSet::new();
        let base = "n".repeat(60);
        existing.insert(base.to_lowercase());
        let next = unique_name(&existing, &base);
        assert!(next.chars().count() <= 60, "{next}");
        assert!(next.ends_with(" (2)"));
    }

    #[test]
    fn url_extraction() {
        assert_eq!(extract_url(["app.exe", "antysnake://import?data=x"]), Some("antysnake://import?data=x".into()));
        assert_eq!(extract_url(["app.exe"]), None);
    }

    #[test]
    fn base_domains() {
        assert_eq!(base_domain(".crypto.com"), "crypto.com");
        assert_eq!(base_domain("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(base_domain("127.0.0.1"), "127.0.0.1");
        assert_eq!(origin_suffix("mullvad", "a.example.com"), "^firstPartyDomain=example.com");
        assert_eq!(origin_suffix("firefox", "a.example.com"), "");
    }
}
