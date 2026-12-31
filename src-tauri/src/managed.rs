//! App-owned browser builds.
//!
//! Every non-custom engine is downloaded once per pinned version into
//! `<app data>/engines/<engine>/<version>`, checked against a pinned SHA-256, and only then
//! extracted. Profiles stay separate; the app-owned tree lets managed defaults (WebAuthn,
//! taskbar grouping) ship with the browser instead of fighting a system install.
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveKind { Zip, Exe, TarXz }

#[derive(Clone, Deserialize)]
pub struct Recipe {
    #[serde(skip)]
    pub engine: String,
    pub version: String,
    pub urls: Vec<String>,
    pub sha256: String,
    pub bytes: u64,
    pub kind: ArchiveKind,
    pub archive: String,
    pub exe_rel: String,
    #[serde(default)]
    pub defaults_dir: String,
    #[serde(default)]
    pub duplicate: Option<String>,
}

struct EngineEntry {
    platforms: HashMap<String, Option<Recipe>>,
}

impl<'de> Deserialize<'de> for EngineEntry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw { platforms: HashMap<String, Option<Recipe>> }
        Ok(Self { platforms: Raw::deserialize(deserializer)?.platforms })
    }
}

struct Manifest {
    schema: u32,
    engines: BTreeMap<String, EngineEntry>,
    active: Vec<Recipe>,
}

impl<'de> Deserialize<'de> for Manifest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw { schema: u32, engines: BTreeMap<String, EngineEntry> }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self { schema: raw.schema, engines: raw.engines, active: Vec::new() })
    }
}

const MANIFEST_JSON: &str = include_str!("../engines.json");
pub const MANAGED_ENGINES: [&str; 6] = ["mullvad", "chrome", "chromium", "brave", "firefox", "camoufox"];

static MANIFEST: OnceLock<Manifest> = OnceLock::new();

fn platform() -> &'static str {
    if cfg!(windows) { "windows" } else if cfg!(target_os = "linux") { "linux" } else { "macos" }
}

pub fn validate_manifest() -> Result<(), String> {
    let mut manifest: Manifest = serde_json::from_str(MANIFEST_JSON).map_err(|e| format!("engines.json: {e}"))?;
    if manifest.schema != 1 { return Err(format!("unsupported engines.json schema {}", manifest.schema)); }
    for engine in MANAGED_ENGINES {
        if !manifest.engines.contains_key(engine) { return Err(format!("engines.json: missing engine {engine}")); }
    }
    for (engine, entry) in manifest.engines.iter_mut() {
        if !MANAGED_ENGINES.contains(&engine.as_str()) { return Err(format!("engines.json: unknown engine {engine}")); }
        if cfg!(any(windows, target_os = "linux")) && entry.platforms.get(platform()).and_then(Option::as_ref).is_none() {
            return Err(format!("engines.json: no {} recipe for {engine}", platform()));
        }
        for (name, slot) in entry.platforms.iter_mut() {
            if !matches!(name.as_str(), "windows" | "linux" | "macos") { return Err(format!("engines.json: unknown platform {name}")); }
            let Some(recipe) = slot.as_mut() else { continue };
            recipe.engine = engine.clone();
            validate_recipe(recipe).map_err(|e| format!("{engine}/{name}: {e}"))?;
            manifest.active.push(recipe.clone());
        }
    }
    Ok(())
}

fn validate_recipe(recipe: &Recipe) -> Result<(), String> {
    if recipe.version.trim().is_empty() { return Err("empty version".into()); }
    if recipe.urls.is_empty() { return Err("empty urls".into()); }
    for url in &recipe.urls {
        if !url.starts_with("https://") { return Err(format!("not https: {url}")); }
        if archive_name(url) != recipe.archive { return Err(format!("url archive does not match {}", recipe.archive)); }
    }
    if recipe.sha256.len() != 64 || !recipe.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("bad sha256 {}", recipe.sha256));
    }
    if recipe.archive.trim().is_empty() || recipe.archive.contains('/') || recipe.archive.contains('\\') {
        return Err(format!("bad archive name {}", recipe.archive));
    }
    if recipe.exe_rel.trim().is_empty() || safe_relative(&recipe.exe_rel).is_err() { return Err("bad exe_rel".into()); }
    Ok(())
}

fn archive_name(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    urlencoding_decode(last)
}

fn urlencoding_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = u8::from_str_radix(&value[i + 1..i + 3], 16) { out.push(hex); i += 3; continue; }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn manifest() -> &'static Manifest {
    MANIFEST.get_or_init(|| {
        validate_manifest().expect("invalid engines.json");
        let mut manifest: Manifest = serde_json::from_str(MANIFEST_JSON).expect("engines.json");
        for (engine, entry) in manifest.engines.iter_mut() {
            for recipe in entry.platforms.values_mut().flatten() { recipe.engine = engine.clone(); }
            for recipe in entry.platforms.values().flatten() { manifest.active.push(recipe.clone()); }
        }
        manifest
    })
}

pub fn recipe(engine: &str) -> Option<&'static Recipe> {
    manifest().engines.get(engine)?.platforms.get(platform())?.as_ref()
}

pub fn recipes() -> &'static [Recipe] { &manifest().active }

pub fn version(engine: &str) -> Option<&'static str> { recipe(engine).map(|r| r.version.as_str()) }

fn engine_dir(root: &Path, engine: &str) -> PathBuf { root.join("engines").join(engine) }

pub fn version_dir(root: &Path, engine: &str) -> Option<PathBuf> {
    recipe(engine).map(|r| engine_dir(root, engine).join(&r.version))
}

pub fn installed_exe(root: &Path, engine: &str) -> Option<PathBuf> {
    let exe = version_dir(root, engine)?.join(&recipe(engine)?.exe_rel);
    exe.is_file().then_some(exe)
}

pub fn installed_size(root: &Path, engine: &str) -> u64 {
    version_dir(root, engine).map(|dir| dir_size(&dir)).unwrap_or(0)
}

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else { return 0 };
    entries.flatten().map(|entry| {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_dir() => dir_size(&path),
            Ok(t) if t.is_file() => entry.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        }
    }).sum()
}

/// Relative archive paths must stay inside the staging directory.
pub fn safe_relative(path: &str) -> Result<PathBuf, String> {
    let normalized = path.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains(':') {
        return Err(format!("unsafe archive path: {path}"));
    }
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(format!("unsafe archive path: {path}")),
            _ => out.push(part),
        }
    }
    if out.as_os_str().is_empty() || out.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!("unsafe archive path: {path}"));
    }
    Ok(out)
}

const PROVISION_LOCK: Mutex<()> = Mutex::new(());

const MANAGED_CFG: &str = r#"// AntySnake managed browser defaults.
// Stock Mullvad/Tor builds disable WebAuthn and the built-in soft token makes
// isUserVerifyingPlatformAuthenticatorAvailable() report false in ESR 153.
pref("security.webauth.webauthn", true);
pref("security.webauth.webauthn_enable_softtoken", false);
pref("security.webauth.webauthn_enable_usbtoken", true);
pref("taskbar.grouping.useprofile", true);
"#;

const AUTOCONFIG_PREF: &str = r#"pref("general.config.filename", "antysnake.cfg");
pref("general.config.obscure_value", 0);
"#;

fn seven_zip() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(key) {
            candidates.push(PathBuf::from(base).join("7-Zip").join("7z.exe"));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path).map(|dir| dir.join("7z.exe")));
    }
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(windows)]
trait Hidden {
    fn hidden(&mut self) -> &mut Self;
}
#[cfg(windows)]
impl Hidden for Command {
    fn hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(crate::engines::CREATE_NO_WINDOW)
    }
}
#[cfg(not(windows))]
trait Hidden {
    fn hidden(&mut self) -> &mut Self;
}
#[cfg(not(windows))]
impl Hidden for Command {
    fn hidden(&mut self) -> &mut Self { self }
}

fn validate_7z_paths(seven: &Path, archive: &Path) -> Result<(), String> {
    let out = Command::new(seven)
        .args(["l", "-slt", "-sccUTF-8"]).arg(archive).hidden()
        .output().map_err(|e| format!("could not inspect archive: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not inspect archive: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(raw) = line.strip_prefix("Path = ") else { continue };
        if raw == "[0]" || raw.contains(":\\") { continue; }
        safe_relative(raw)?;
    }
    Ok(())
}

fn merge_dir(src: &Path, dst: &Path) -> Result<(), String> {
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            merge_dir(&from, &to)?;
        } else if !to.exists() {
            fs::rename(&from, &to).or_else(|_| {
                fs::copy(&from, &to).map(|_| ()).and_then(|_| fs::remove_file(&from))
            }).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn extract_zip(archive: &Path, staging: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let rel = safe_relative(entry.name())?;
        let out = staging.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut target = fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut target).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&out, fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn extract_exe(seven: Option<&Path>, archive: &Path, staging: &Path) -> Result<(), String> {
    if let Some(seven) = seven {
        validate_7z_paths(seven, archive)?;
        let out = Command::new(seven)
            .args(["x", "-y", "-sccUTF-8"]).arg(format!("-o{}", staging.display())).arg(archive).hidden()
            .output().map_err(|e| format!("could not extract installer: {e}"))?;
        if !out.status.success() {
            return Err(format!("could not extract installer: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        return Ok(());
    }
    let status = Command::new(archive)
        .arg("/S").arg(format!("/D={}", staging.display())).hidden()
        .status().map_err(|e| format!("could not run installer: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("installer failed ({status})")) }
}

fn merge_duplicate(staging: &Path, duplicate: Option<&str>) -> Result<(), String> {
    let Some(name) = duplicate else { return Ok(()) };
    let path = staging.join(name);
    if !path.is_dir() { return Ok(()) }
    // Windows is case-insensitive: move the duplicate aside before merging its lowercase twin.
    let copy = staging.join(".anty-duplicate");
    fs::rename(&path, &copy).map_err(|e| e.to_string())?;
    merge_dir(&copy, staging)?;
    fs::remove_dir_all(&copy).map_err(|e| e.to_string())
}

fn extract_tarxz(archive: &Path, staging: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .arg("-xJf").arg(archive)
        .arg("-C").arg(staging)
        .arg("--no-same-owner")
        .hidden()
        .status()
        .map_err(|e| format!("could not run tar: {e}"))?;
    if !status.success() { return Err(format!("tar failed ({status})")); }
    Ok(())
}

fn install_defaults(staging: &Path, recipe: &Recipe) -> Result<(), String> {
    if !matches!(recipe.engine.as_str(), "mullvad" | "firefox" | "camoufox") { return Ok(()); }
    let root = if recipe.defaults_dir.is_empty() { staging.to_path_buf() } else { staging.join(&recipe.defaults_dir) };
    let prefs = root.join("defaults").join("pref");
    fs::create_dir_all(&prefs).map_err(|e| e.to_string())?;
    fs::write(root.join("antysnake.cfg"), MANAGED_CFG).map_err(|e| e.to_string())?;
    fs::write(prefs.join("zz-antysnake-autoconfig.js"), AUTOCONFIG_PREF).map_err(|e| e.to_string())
}

fn cache_path(root: &Path, recipe: &Recipe) -> PathBuf {
    root.join("engines-cache").join(&recipe.engine).join(&recipe.version).join(&recipe.archive)
}

fn bundled_path(resources: &Path, recipe: &Recipe) -> PathBuf {
    resources.join("engines").join(&recipe.engine).join(&recipe.version).join(&recipe.archive)
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 128 * 1024];
    loop {
        let read = file.read(&mut buf).map_err(|e| e.to_string())?;
        if read == 0 { break; }
        hasher.update(&buf[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let value = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse::<u64>() { return Some(Duration::from_secs(seconds.min(30))); }
    parse_http_date(value).and_then(|at| at.duration_since(std::time::SystemTime::now()).ok()).map(|d| d.min(Duration::from_secs(30)))
}

fn parse_http_date(value: &str) -> Option<std::time::SystemTime> {
    // IMF-fixdate: Sun, 06 Nov 1994 08:49:37 GMT
    let rest = value.split_once(", ")?.1;
    let mut parts = rest.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month = match parts.next()? { "Jan" => 1, "Feb" => 2, "Mar" => 3, "Apr" => 4, "May" => 5, "Jun" => 6,
        "Jul" => 7, "Aug" => 8, "Sep" => 9, "Oct" => 10, "Nov" => 11, "Dec" => 12, _ => return None };
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':');
    let (hour, minute, second): (i64, i64, i64) = (clock.next()?.parse().ok()?, clock.next()?.parse().ok()?, clock.next()?.parse().ok()?);
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour * 3600 + minute * 60 + second;
    if secs < 0 { None } else { Some(std::time::UNIX_EPOCH + Duration::from_secs(secs as u64)) }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn backoff(attempt: usize, retry_after: Option<Duration>) -> Duration {
    if let Some(wait) = retry_after { return wait; }
    let base = [1u64, 3, 7].get(attempt).copied().unwrap_or(7);
    let jitter = uuid::Uuid::new_v4().as_u128() as u64 % 250;
    Duration::from_millis(base * 1000 + jitter)
}

fn download_url(client: &reqwest::blocking::Client, url: &str, part: &Path, sha: &str, bytes: u64, progress: &mut dyn FnMut(u64, u64)) -> Result<(), (String, bool, Option<Duration>)> {
    let mut response = client.get(url).send().map_err(|e| (format!("request failed: {e}"), true, None))?;
    let status = response.status();
    if !status.is_success() {
        let retry = status.as_u16() == 403 || status.as_u16() == 408 || status.as_u16() == 429 || status.is_server_error();
        let wait = retry_after(response.headers());
        return Err((format!("HTTP {status}"), retry, wait));
    }
    let total = response.content_length().unwrap_or(bytes);
    let mut file = fs::File::create(part).map_err(|e| (format!("could not write download: {e}"), true, None))?;
    let mut hasher = Sha256::new();
    let (mut got, mut last) = (0u64, Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now));
    let mut buf = [0u8; 128 * 1024];
    loop {
        match response.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => {
                file.write_all(&buf[..read]).map_err(|e| (e.to_string(), true, None))?;
                hasher.update(&buf[..read]);
                got += read as u64;
                if last.elapsed() >= Duration::from_millis(500) { progress(got, total); last = Instant::now(); }
            }
            Err(e) => return Err((format!("read failed: {e}"), true, None)),
        }
    }
    file.sync_all().map_err(|e| (e.to_string(), true, None))?;
    progress(got, total);
    let digest = hex::encode(hasher.finalize());
    if digest != sha { return Err((format!("checksum mismatch (got {digest})"), false, None)); }
    Ok(())
}

fn download_from_urls(part: &Path, urls: &[String], sha: &str, bytes: u64, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .user_agent(concat!("AntySnake/", env!("CARGO_PKG_VERSION")))
        .build().map_err(|e| format!("could not create download client: {e}"))?;
    let mut failures = Vec::new();
    for url in urls {
        let mut attempts = 0usize;
        loop {
            let _ = fs::remove_file(part);
            match download_url(&client, url, part, sha, bytes, progress) {
                Ok(()) => return Ok(()),
                Err((reason, false, _)) => { failures.push(format!("{url} → {reason}")); break; }
                Err((reason, true, wait)) => {
                    attempts += 1;
                    if attempts >= 3 { failures.push(format!("{url} → {reason} (3 attempts)")); break; }
                    std::thread::sleep(backoff(attempts - 1, wait));
                }
            }
        }
    }
    let _ = fs::remove_file(part);
    Err(format!("all mirrors failed:\n{}", failures.join("\n")))
}

fn obtain_archive(resources: &Path, root: &Path, recipe: &Recipe, progress: &mut dyn FnMut(u64, u64)) -> Result<(PathBuf, &'static str), String> {
    let mut notes = Vec::new();
    let installed = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("engines")));
    let mut candidates: Vec<(&str, PathBuf)> = Vec::new();
    if let Some(dir) = installed { candidates.push(("installed", dir.join(&recipe.engine).join(&recipe.version).join(&recipe.archive))); }
    candidates.push(("bundled", bundled_path(resources, recipe)));
    candidates.push(("cache", cache_path(root, recipe)));
    for (kind, path) in candidates {
        if !path.is_file() { continue; }
        match hash_file(&path) {
            Ok(digest) if digest == recipe.sha256 => return Ok((path, kind)),
            Ok(digest) => notes.push(format!("{kind} {} checksum mismatch (got {digest})", path.display())),
            Err(error) => notes.push(format!("{kind} {} unreadable: {error}", path.display())),
        }
    }
    let cache = cache_path(root, recipe);
    let cache_dir = cache.parent().ok_or("bad cache path")?;
    fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let part = cache_dir.join(format!(".{}.part", recipe.version));
    let _ = fs::remove_file(&part);
    match download_from_urls(&part, &recipe.urls, &recipe.sha256, recipe.bytes, progress) {
        Ok(()) => {
            let _ = fs::remove_file(&cache);
            fs::rename(&part, &cache).map_err(|e| e.to_string())?;
            Ok((cache, "network"))
        }
        Err(error) => {
            let _ = fs::remove_file(&part);
            Err(if notes.is_empty() { error } else { format!("{}; then {error}", notes.join("; ")) })
        }
    }
}

/// Return the managed executable, provisioning it first when needed. Concurrent callers wait for
/// the same extraction; a complete version directory is never downloaded again.
pub fn provision(root: &Path, resources: &Path, engine: &str, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let recipe = recipe(engine).ok_or_else(|| format!("{engine} is not a managed engine"))?;
    let provision_lock = &PROVISION_LOCK;
    let _guard = provision_lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(exe) = installed_exe(root, engine) { return Ok(exe); }

    let dest = version_dir(root, engine).ok_or("no managed version dir")?;
    let base = dest.parent().unwrap_or(root).to_path_buf();
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    if dest.exists() { let _ = fs::remove_dir_all(&dest); }
    let (archive, source) = obtain_archive(resources, root, recipe, &mut progress)?;
    let staging = base.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        match recipe.kind {
            ArchiveKind::Zip => extract_zip(&archive, &staging)?,
            ArchiveKind::Exe => extract_exe(seven_zip().as_deref(), &archive, &staging)?,
            ArchiveKind::TarXz => extract_tarxz(&archive, &staging)?,
        }
        merge_duplicate(&staging, recipe.duplicate.as_deref())?;
        if !staging.join(&recipe.exe_rel).is_file() {
            return Err(format!("archive did not contain {}", recipe.exe_rel));
        }
        install_defaults(&staging, recipe)?;
        fs::write(staging.join("antysnake-build.json"), serde_json::to_string_pretty(&json!({
            "engine": engine, "version": recipe.version, "sha256": recipe.sha256, "source": recipe.urls, "sourceKind": source,
        })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    if let Err(e) = fs::rename(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("could not install managed browser: {e}"));
    }
    installed_exe(root, engine).ok_or_else(|| "managed install is incomplete".to_string())
}

/// Import `engine/version/archive` entries from an offline pack zip into the verified cache.
pub fn import_pack(root: &Path, path: &Path) -> Result<Value, String> {
    let file = fs::File::open(path).map_err(|e| format!("could not open pack: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid pack zip: {e}"))?;
    let (mut imported, mut skipped) = (0u64, 0u64);
    let mut errors: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() { continue; }
        let name = entry.name().to_string();
        let rel = match safe_relative(&name) { Ok(v) => v, Err(e) => { skipped += 1; errors.push(format!("{name}: {e}")); continue; } };
        let parts: Vec<String> = rel.components().filter_map(|c| c.as_os_str().to_str().map(str::to_string)).collect();
        if parts.len() != 3 {
            skipped += 1;
            errors.push(format!("{name}: expected <engine>/<version>/<archive>"));
            continue;
        }
        let (engine, version, archive) = (&parts[0], &parts[1], &parts[2]);
        let Some(recipe) = recipe(engine) else { skipped += 1; errors.push(format!("{name}: unknown engine")); continue };
        if version != &recipe.version || archive != &recipe.archive {
            skipped += 1;
            errors.push(format!("{name}: not the pinned {} {} ({})", engine, recipe.version, recipe.archive));
            continue;
        }
        if !seen.insert(name.clone()) { skipped += 1; errors.push(format!("{name}: duplicate entry")); continue; }
        let dest = cache_path(root, recipe);
        let dir = dest.parent().ok_or("bad cache path")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let temp = dir.join(format!(".import-{}", uuid::Uuid::new_v4().simple()));
        let mut out = fs::File::create(&temp).map_err(|e| e.to_string())?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 128 * 1024];
        let copy = (|| -> Result<(), String> {
            loop {
                let read = entry.read(&mut buf).map_err(|e| e.to_string())?;
                if read == 0 { break; }
                out.write_all(&buf[..read]).map_err(|e| e.to_string())?;
                hasher.update(&buf[..read]);
            }
            out.sync_all().map_err(|e| e.to_string())
        })();
        drop(out);
        if let Err(e) = copy { let _ = fs::remove_file(&temp); skipped += 1; errors.push(format!("{name}: {e}")); continue; }
        let digest = hex::encode(hasher.finalize());
        if digest != recipe.sha256 {
            let _ = fs::remove_file(&temp);
            skipped += 1;
            errors.push(format!("{name}: checksum mismatch (got {digest})"));
            continue;
        }
        let _ = fs::remove_file(&dest);
        fs::rename(&temp, &dest).map_err(|e| e.to_string())?;
        imported += 1;
    }
    Ok(json!({"imported": imported, "skipped": skipped, "errors": errors}))
}

/// Keep the current version plus at most one old version per engine. Only runs for engines with no
/// live profile process. Staging/partial downloads from crashed attempts are removed too.
pub fn cleanup(root: &Path, running: &HashSet<String>) -> Vec<String> {
    let mut removed = Vec::new();
    for recipe in recipes() {
        if running.contains(&recipe.engine) { continue; }
        let base = engine_dir(root, &recipe.engine);
        let Ok(entries) = fs::read_dir(&base) else { continue };
        let mut versions: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
                continue;
            }
            if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) || name == recipe.version { continue; }
            let mtime = entry.metadata().and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            versions.push((path, mtime));
        }
        versions.sort_by(|a, b| b.1.cmp(&a.1));
        for (path, _) in versions.into_iter().skip(1) {
            if fs::remove_dir_all(&path).is_ok() { removed.push(path.display().to_string()); }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_recipe(engine: &str, payload: &[u8], urls: Vec<String>) -> Recipe {
        Recipe {
            engine: engine.into(), version: "1.0".into(), urls,
            sha256: hex::encode(Sha256::digest(payload)), bytes: payload.len() as u64,
            kind: ArchiveKind::Zip, archive: "a.zip".into(), exe_rel: "a.exe".into(),
            defaults_dir: String::new(), duplicate: None,
        }
    }

    #[test]
    fn manifest_is_valid_and_url_order_is_kept() {
        validate_manifest().unwrap();
        for engine in MANAGED_ENGINES {
            let recipe = recipe(engine).unwrap_or_else(|| panic!("missing {engine}"));
            assert_eq!(recipe.sha256.len(), 64);
            assert!(!recipe.urls.is_empty());
            assert!(recipe.urls.iter().all(|u| u.starts_with("https://")));
        }
        assert!(recipe("custom").is_none());
        let chrome = recipe("chrome").unwrap();
        assert!(chrome.urls[0].contains("storage.googleapis.com"));
        assert!(chrome.urls[1].contains("edgedl.me.gvt1.com"));
        assert!(chrome.urls[2].starts_with("https://dl.google.com/"));
        let firefox = recipe("firefox").unwrap();
        assert!(firefox.urls[0].contains("archive.mozilla.org"));
        assert!(firefox.urls[1].contains("download-installer.cdn.mozilla.net"));
        assert!(firefox.urls[2].contains("ftp.mozilla.org"));
        assert_eq!(archive_name(firefox.urls[0].as_str()), firefox.archive);
    }

    #[test]
    fn retry_after_403_then_success() {
        let payload = b"retry payload";
        let sha = hex::encode(Sha256::digest(payload));
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        let handle = std::thread::spawn(move || {
            for i in 0..2 {
                let request = server.recv().unwrap();
                let mut response = tiny_http::Response::from_string(if i == 0 { "" } else { "retry payload" });
                if i == 0 {
                    response = response.with_status_code(403);
                    response.add_header(tiny_http::Header::from_bytes(&b"Retry-After"[..], &b"1"[..]).unwrap());
                }
                request.respond(response).unwrap();
                println!("request {} -> {}", i + 1, if i == 0 { 403 } else { 200 });
            }
        });
        let root = std::env::temp_dir().join(format!("as-retry-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&root).unwrap();
        let part = root.join("a.zip");
        let started = Instant::now();
        download_from_urls(&part, &[format!("http://{addr}/a.zip")], &sha, payload.len() as u64, &mut |_, _| {}).unwrap();
        assert!(started.elapsed() >= Duration::from_secs(1));
        assert_eq!(fs::read(&part).unwrap(), payload);
        handle.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cache_hit_skips_network_and_bad_hash_is_rejected() {
        let root = std::env::temp_dir().join(format!("as-cache-{}", uuid::Uuid::new_v4().simple()));
        let payload = b"cached archive";
        let recipe = test_recipe("chrome", payload, vec!["http://127.0.0.1:9/nope.zip".into()]);
        let cache = cache_path(&root, &recipe);
        fs::create_dir_all(cache.parent().unwrap()).unwrap();
        fs::write(&cache, payload).unwrap();
        let resources = root.join("resources");
        let (found, source) = obtain_archive(&resources, &root, &recipe, &mut |_, _| {}).unwrap();
        assert_eq!(found, cache);
        assert_eq!(source, "cache");
        fs::write(&cache, b"wrong").unwrap();
        let error = obtain_archive(&resources, &root, &recipe, &mut |_, _| {}).unwrap_err();
        assert!(error.contains("checksum mismatch") || error.contains("all mirrors failed"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn pack_validation_and_import_summary() {
        let root = std::env::temp_dir().join(format!("as-pack-{}", uuid::Uuid::new_v4().simple()));
        let zip_path = root.join("pack.zip");
        fs::create_dir_all(&root).unwrap();
        let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        zip.start_file("chrome/158.0.8127.88/chrome-win64.zip", opt).unwrap();
        zip.write_all(b"wrong bytes").unwrap();
        zip.start_file("chrome/1.2.3/chrome-win64.zip", opt).unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("chrome/158.0.8127.88/other.zip", opt).unwrap();
        zip.write_all(b"x").unwrap();
        zip.start_file("../escape.zip", opt).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        let report = import_pack(&root, &zip_path).unwrap();
        assert_eq!(report["imported"], 0);
        assert_eq!(report["skipped"], 4);
        let errors = report["errors"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ");
        assert!(errors.contains("checksum mismatch"));
        assert!(errors.contains("not the pinned"));
        assert!(errors.contains("unsafe archive path"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn archive_paths_stay_inside() {
        assert_eq!(safe_relative(r"Browser\browser\omni.ja").unwrap(), Path::new("Browser/browser/omni.ja"));
        assert_eq!(safe_relative("./a//b.txt").unwrap(), Path::new("a/b.txt"));
        for bad in ["../x", r"..\x", "/abs", r"C:\abs", ""] {
            assert!(safe_relative(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn zip_extraction_rejects_traversal() {
        let base = std::env::temp_dir().join(format!("as-zip-{}", uuid::Uuid::new_v4().simple()));
        let zip_path = base.with_extension("zip");
        let out = base.join("out");
        let mut zw = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        zw.start_file("root/chrome.exe", zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(b"exe").unwrap();
        zw.finish().unwrap();
        fs::create_dir_all(&out).unwrap();
        extract_zip(&zip_path, &out).unwrap();
        assert!(out.join("root/chrome.exe").is_file());
        fs::remove_dir_all(&out).unwrap();
        let mut broken = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        broken.start_file("../escape.exe", zip::write::SimpleFileOptions::default()).unwrap();
        broken.write_all(b"x").unwrap();
        broken.finish().unwrap();
        fs::create_dir_all(&out).unwrap();
        assert!(extract_zip(&zip_path, &out).is_err());
        fs::remove_dir_all(&base).ok();
        fs::remove_file(&zip_path).ok();
    }

    #[test]
    fn cleanup_keeps_current_and_one_old_and_skips_running() {
        let root = std::env::temp_dir().join(format!("as-clean-{}", uuid::Uuid::new_v4().simple()));
        let base = root.join("engines/chrome");
        fs::create_dir_all(base.join("158.0.8127.88")).unwrap();
        fs::create_dir_all(base.join("150.0")).unwrap();
        fs::create_dir_all(base.join("151.0")).unwrap();
        fs::create_dir_all(base.join("152.0")).unwrap();
        fs::create_dir_all(base.join(".staging-old")).unwrap();
        fs::create_dir_all(root.join("engines/firefox/160.0")).unwrap();
        let removed = cleanup(&root, &HashSet::from(["firefox".to_string()]));
        assert!(base.join("158.0.8127.88").exists());
        assert_eq!(fs::read_dir(&base).unwrap().filter(|e| e.as_ref().map(|x| x.file_type().map(|t| t.is_dir()).unwrap_or(false)).unwrap_or(false)).count(), 2);
        assert!(!base.join(".staging-old").exists());
        assert!(root.join("engines/firefox/160.0").exists());
        assert!(!removed.is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore]
    fn real_provision_named() {
        let root = PathBuf::from(std::env::var("ANTYSNAKE_ENGINE_ROOT").expect("root"));
        for engine in std::env::var("ANTYSNAKE_ENGINES").unwrap_or_default().split(',') {
            if engine.is_empty() { continue; }
            let exe = provision(&root, &root.join("resources"), engine, |_, _| {}).unwrap();
            let rel = pathdiff(&exe, &root);
            println!("{engine}: {} ({})", exe.display(), json!({ "rel": rel }).to_string());
            assert!(exe.starts_with(root.join("engines").join(engine)));
            let again = provision(&root, &root.join("resources"), engine, |_, _| panic!("re-downloaded {engine}")).unwrap();
            assert_eq!(exe, again);
        }
    }

    fn pathdiff(path: &Path, base: &Path) -> String {
        path.strip_prefix(base).unwrap_or(path).display().to_string()
    }

    #[test]
    #[ignore]
    fn real_import_pack_and_offline_provision() {
        let pack = PathBuf::from(std::env::var("ANTYSNAKE_TEST_PACK").expect("pack path"));
        let root = std::env::temp_dir().join(format!("as-offline-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&root).unwrap();
        let report = import_pack(&root, &pack).unwrap();
        println!("{}", report);
        assert_eq!(report["imported"], 1);
        let exe = provision(&root, &root.join("missing-resources"), "mullvad", |_, _| {}).unwrap();
        println!("{}", exe.display());
        assert!(exe.is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn managed_defaults_only_ship_with_gecko() {
        let base = std::env::temp_dir().join(format!("as-prefs-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();
        let fx = recipe("firefox").unwrap();
        install_defaults(&base, fx).unwrap();
        let root = base.join(&fx.defaults_dir);
        let auto = fs::read_to_string(root.join("defaults/pref/zz-antysnake-autoconfig.js")).unwrap();
        assert!(auto.contains("general.config.filename"));
        assert!(root.join("antysnake.cfg").is_file());
        fs::remove_dir_all(&base).unwrap();
        fs::create_dir_all(&base).unwrap();
        install_defaults(&base, recipe("chrome").unwrap()).unwrap();
        assert!(!base.join(&fx.defaults_dir).exists());
        fs::remove_dir_all(base).unwrap();
    }
}
