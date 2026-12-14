//! App-owned browser builds.
//!
//! Every non-custom engine is downloaded once per pinned version into
//! `<app data>/engines/<engine>/<version>`, checked against a pinned SHA-256, and only then
//! extracted. Profiles stay separate; the app-owned tree lets managed defaults (WebAuthn,
//! taskbar grouping) ship with the browser instead of fighting a system install.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind { Zip, Exe, #[allow(dead_code)] TarXz }

pub struct Recipe {
    pub engine: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    pub kind: ArchiveKind,
    pub exe_rel: &'static str,
    /// Where the browser tree carries its `defaults/pref` (empty = archive root).
    pub defaults_dir: &'static str,
    /// Duplicate top-level tree inside some NSIS payloads (Mullvad).
    pub duplicate: Option<&'static str>,
}

/// Pinned recipes. Checksums came from:
/// - Chrome: Chrome for Testing Stable JSON (asset bytes hashed locally; the JSON carries URLs only)
/// - Chromium: Chromium snapshot build (hashed locally; revision differs per platform)
/// - Firefox: https://archive.mozilla.org/pub/firefox/releases/161.0/SHA256SUMS
/// - Brave: official GitHub release asset (`.sha256` published on Linux, hashed locally on Windows)
/// - Camoufox: official GitHub release asset (hashed locally)
/// - Mullvad: signed https://cdn.mullvad.net/browser/16.0.3/sha256sums-signed-build.txt
#[cfg(windows)]
pub const RECIPES: &[Recipe] = &[
    Recipe {
        engine: "mullvad", version: "16.0.3",
        url: "https://cdn.mullvad.net/browser/16.0.3/mullvad-browser-windows-x86_64-16.0.3.exe",
        sha256: "22d99048713e00ca8d5094feade7363f7c7653b131424df7149f419dc87ca530",
        bytes: 110_171_352, kind: ArchiveKind::Exe, exe_rel: "mullvadbrowser.exe", defaults_dir: "", duplicate: Some("Browser"),
    },
    Recipe {
        engine: "chrome", version: "158.0.8127.88",
        url: "https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.88/win64/chrome-win64.zip",
        sha256: "fda73ca9ffc7f02c5c85165cb472152540a76a7cecd8ec11314ea781e4454109",
        bytes: 214_931_627, kind: ArchiveKind::Zip, exe_rel: "chrome-win64/chrome.exe", defaults_dir: "chrome-win64", duplicate: None,
    },
    Recipe {
        engine: "chromium", version: "r1758218",
        url: "https://storage.googleapis.com/chromium-browser-snapshots/Win_x64/1758218/chrome-win.zip",
        sha256: "4b859c93c2cc3a060afd2f6772a5cd67f820b2d33f88b1e1ea576874d52d1815",
        bytes: 491_400_316, kind: ArchiveKind::Zip, exe_rel: "chrome-win/chrome.exe", defaults_dir: "chrome-win", duplicate: None,
    },
    Recipe {
        engine: "brave", version: "1.100.59",
        url: "https://github.com/brave/brave-browser/releases/download/v1.100.59/brave-v1.100.59-win32-x64.zip",
        sha256: "902781a8defb5331a15fdc2bdc062af00302bd90047171e7377d07208830d44e",
        bytes: 259_444_090, kind: ArchiveKind::Zip, exe_rel: "brave.exe", defaults_dir: "", duplicate: None,
    },
    Recipe {
        engine: "firefox", version: "161.0",
        url: "https://archive.mozilla.org/pub/firefox/releases/161.0/win64/en-US/Firefox%20Setup%20161.0.exe",
        sha256: "8368757b8e39ffe0441b2489e051d0d5ffc016c246ed5634495104da0e66fa83",
        bytes: 96_488_024, kind: ArchiveKind::Exe, exe_rel: "core/firefox.exe", defaults_dir: "core", duplicate: None,
    },
    Recipe {
        engine: "camoufox", version: "159.0-beta.43",
        url: "https://github.com/daijro/camoufox/releases/download/v159.0-beta.43/camoufox-159.0-beta.43-win.x86_64.zip",
        sha256: "e9bba4a1057dec1ecb84c40d860529b67ecd18a70a3ad47ad4055522f3b092b4",
        bytes: 1_327_924_520, kind: ArchiveKind::Zip, exe_rel: "camoufox.exe", defaults_dir: "", duplicate: None,
    },
];

#[cfg(target_os = "linux")]
pub const RECIPES: &[Recipe] = &[
    Recipe {
        engine: "mullvad", version: "16.0.3",
        url: "https://cdn.mullvad.net/browser/16.0.3/mullvad-browser-linux-x86_64-16.0.3.tar.xz",
        sha256: "73deadb98edae3ca88d6607681bd904e9cba61efd429386970e2ee5749f86bed",
        bytes: 0, kind: ArchiveKind::TarXz, exe_rel: "mullvad-browser/Browser/mullvadbrowser", defaults_dir: "mullvad-browser/Browser", duplicate: None,
    },
    Recipe {
        engine: "chrome", version: "158.0.8127.88",
        url: "https://storage.googleapis.com/chrome-for-testing-public/158.0.8127.88/linux64/chrome-linux64.zip",
        sha256: "59e3b43f8b3aaa292238fbdcfb36a93127debd53e212510dcdc2cc8812b4b57e",
        bytes: 208_082_347, kind: ArchiveKind::Zip, exe_rel: "chrome-linux64/chrome", defaults_dir: "chrome-linux64", duplicate: None,
    },
    Recipe {
        engine: "chromium", version: "r1759126",
        url: "https://storage.googleapis.com/chromium-browser-snapshots/Linux_x64/1759126/chrome-linux.zip",
        sha256: "171f8ed19b57006d6bc203b8e55eb4e5c3e3f9743b7879c013582803f604b557",
        bytes: 263_553_934, kind: ArchiveKind::Zip, exe_rel: "chrome-linux/chrome", defaults_dir: "chrome-linux", duplicate: None,
    },
    Recipe {
        engine: "brave", version: "1.100.59",
        url: "https://github.com/brave/brave-browser/releases/download/v1.100.59/brave-browser-1.100.59-linux-amd64.zip",
        sha256: "54ef4f65ba3b6fa6ed767820e005d606196fc9b78b65cc6da68cfea2eb7c0a75",
        bytes: 221_883_688, kind: ArchiveKind::Zip, exe_rel: "brave", defaults_dir: "", duplicate: None,
    },
    Recipe {
        engine: "firefox", version: "161.0",
        url: "https://archive.mozilla.org/pub/firefox/releases/161.0/linux-x86_64/en-US/firefox-161.0.tar.xz",
        sha256: "3e9b1e5132d7b53b1ad968c7300281e90e6a0ef57d0656b1516202d686d25733",
        bytes: 0, kind: ArchiveKind::TarXz, exe_rel: "firefox/firefox", defaults_dir: "firefox", duplicate: None,
    },
    Recipe {
        engine: "camoufox", version: "159.0-beta.43",
        url: "https://github.com/daijro/camoufox/releases/download/v159.0-beta.43/camoufox-159.0-beta.43-lin.x86_64.zip",
        sha256: "9315ff337b730b697a17298b37575945036a2607b888759e900bc31f7f910cb2",
        bytes: 1_313_063_487, kind: ArchiveKind::Zip, exe_rel: "camoufox-bin", defaults_dir: "", duplicate: None,
    },
];

/// macOS still falls back to system browsers until its archives are pinned.
#[cfg(target_os = "macos")]
pub const RECIPES: &[Recipe] = &[];

pub const MANAGED_ENGINES: [&str; 6] = ["mullvad", "chrome", "chromium", "brave", "firefox", "camoufox"];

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

pub fn recipe(engine: &str) -> Option<&'static Recipe> {
    RECIPES.iter().find(|r| r.engine == engine)
}

pub fn version(engine: &str) -> Option<&'static str> { recipe(engine).map(|r| r.version) }

fn engine_dir(root: &Path, engine: &str) -> PathBuf { root.join("engines").join(engine) }

pub fn version_dir(root: &Path, engine: &str) -> Option<PathBuf> {
    recipe(engine).map(|r| engine_dir(root, engine).join(r.version))
}

pub fn installed_exe(root: &Path, engine: &str) -> Option<PathBuf> {
    let exe = version_dir(root, engine)?.join(recipe(engine)?.exe_rel);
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
    if !matches!(recipe.engine, "mullvad" | "firefox" | "camoufox") { return Ok(()); }
    let root = if recipe.defaults_dir.is_empty() { staging.to_path_buf() } else { staging.join(recipe.defaults_dir) };
    let prefs = root.join("defaults").join("pref");
    fs::create_dir_all(&prefs).map_err(|e| e.to_string())?;
    fs::write(root.join("antysnake.cfg"), MANAGED_CFG).map_err(|e| e.to_string())?;
    fs::write(prefs.join("zz-antysnake-autoconfig.js"), AUTOCONFIG_PREF).map_err(|e| e.to_string())
}

fn download(root: &Path, recipe: &Recipe, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String> {
    let base = engine_dir(root, recipe.engine);
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let ext = match recipe.kind { ArchiveKind::Zip => "zip", ArchiveKind::Exe => "exe", ArchiveKind::TarXz => "tar.xz" };
    let part = base.join(format!(".{}.part", recipe.version));
    let _ = fs::remove_file(&part);
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(900))
        .user_agent(concat!("AntySnake/", env!("CARGO_PKG_VERSION")))
        .build().map_err(|e| format!("could not create download client: {e}"))?;
    let mut response = client.get(recipe.url).send().map_err(|e| format!("download failed: {e}"))?;
    if !response.status().is_success() { return Err(format!("download failed: HTTP {}", response.status())); }
    let total = response.content_length().unwrap_or(recipe.bytes);
    let mut file = fs::File::create(&part).map_err(|e| format!("could not write download: {e}"))?;
    let mut hasher = Sha256::new();
    let (mut got, mut last) = (0u64, Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now));
    let mut buf = [0u8; 128 * 1024];
    loop {
        let read = response.read(&mut buf).map_err(|e| format!("download failed: {e}"))?;
        if read == 0 { break; }
        file.write_all(&buf[..read]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..read]);
        got += read as u64;
        if last.elapsed() >= Duration::from_millis(500) { progress(got, total); last = Instant::now(); }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    progress(got, total);
    let digest = hex::encode(hasher.finalize());
    if digest != recipe.sha256 {
        let _ = fs::remove_file(&part);
        return Err(format!("checksum mismatch: expected {}, got {digest}", recipe.sha256));
    }
    let named = base.join(format!("{}-{}.{ext}", recipe.engine, recipe.version));
    let _ = fs::remove_file(&named);
    fs::rename(&part, &named).map_err(|e| e.to_string())?;
    Ok(named)
}

/// Return the managed executable, provisioning it first when needed. Concurrent callers wait for
/// the same extraction; a complete version directory is never downloaded again.
pub fn provision(root: &Path, engine: &str, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let recipe = recipe(engine).ok_or_else(|| format!("{engine} is not a managed engine"))?;
    let provision_lock = &PROVISION_LOCK;
    let _guard = provision_lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(exe) = installed_exe(root, engine) { return Ok(exe); }

    let dest = version_dir(root, engine).ok_or("no managed version dir")?;
    let base = dest.parent().unwrap_or(root).to_path_buf();
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    if dest.exists() { let _ = fs::remove_dir_all(&dest); }
    let archive = download(root, recipe, &mut progress)?;
    let staging = base.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        match recipe.kind {
            ArchiveKind::Zip => extract_zip(&archive, &staging)?,
            ArchiveKind::Exe => extract_exe(seven_zip().as_deref(), &archive, &staging)?,
            ArchiveKind::TarXz => extract_tarxz(&archive, &staging)?,
        }
        merge_duplicate(&staging, recipe.duplicate)?;
        if !staging.join(recipe.exe_rel).is_file() {
            return Err(format!("archive did not contain {}", recipe.exe_rel));
        }
        install_defaults(&staging, recipe)?;
        fs::write(staging.join("antysnake-build.json"), serde_json::to_string_pretty(&json!({
            "engine": engine, "version": recipe.version, "sha256": recipe.sha256, "source": recipe.url,
        })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&archive);
        return Err(e);
    }
    if let Err(e) = fs::rename(&staging, &dest) {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&archive);
        return Err(format!("could not install managed browser: {e}"));
    }
    let _ = fs::remove_file(&archive);
    installed_exe(root, engine).ok_or_else(|| "managed install is incomplete".to_string())
}

/// Keep the current version plus at most one old version per engine. Only runs for engines with no
/// live profile process. Staging/partial downloads from crashed attempts are removed too.
pub fn cleanup(root: &Path, running: &HashSet<String>) -> Vec<String> {
    let mut removed = Vec::new();
    for recipe in RECIPES {
        if running.contains(recipe.engine) { continue; }
        let base = engine_dir(root, recipe.engine);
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

    #[test]
    fn recipes_cover_every_managed_engine() {
        for engine in MANAGED_ENGINES {
            let recipe = recipe(engine).unwrap_or_else(|| panic!("missing {engine}"));
            assert!(recipe.sha256.len() == 64 && recipe.url.starts_with("https://"), "{engine}");
            assert!(!recipe.exe_rel.is_empty());
        }
        assert!(recipe("custom").is_none());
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
            let exe = provision(&root, engine, |_, _| {}).unwrap();
            let rel = pathdiff(&exe, &root);
            println!("{engine}: {} ({})", exe.display(), json!({ "rel": rel }).to_string());
            assert!(exe.starts_with(root.join("engines").join(engine)));
            let again = provision(&root, engine, |_, _| panic!("re-downloaded {engine}")).unwrap();
            assert_eq!(exe, again);
        }
    }

    fn pathdiff(path: &Path, base: &Path) -> String {
        path.strip_prefix(base).unwrap_or(path).display().to_string()
    }

    #[test]
    fn managed_defaults_only_ship_with_gecko() {
        let base = std::env::temp_dir().join(format!("as-prefs-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();
        let fx = recipe("firefox").unwrap();
        install_defaults(&base, fx).unwrap();
        let root = base.join(fx.defaults_dir);
        let auto = fs::read_to_string(root.join("defaults/pref/zz-antysnake-autoconfig.js")).unwrap();
        assert!(auto.contains("general.config.filename"));
        assert!(root.join("antysnake.cfg").is_file());
        fs::remove_dir_all(&base).unwrap();
        fs::create_dir_all(&base).unwrap();
        install_defaults(&base, recipe("chrome").unwrap()).unwrap();
        assert!(!base.join(fx.defaults_dir).exists());
        fs::remove_dir_all(base).unwrap();
    }
}
