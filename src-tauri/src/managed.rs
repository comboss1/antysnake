//! App-owned Mullvad Browser build.
//!
//! The browser is downloaded once per pinned version into `<app data>/engines/mullvad/<version>`,
//! checked against the SHA-256 published in the signed `sha256sums-signed-build.txt`, and only
//! then extracted. The extracted tree gets an autoconfig file with the prefs the stock build
//! cannot provide (WebAuthn, per-profile taskbar grouping); profiles themselves remain separate.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const VERSION: &str = "16.0.3";
/// Official Windows build, signed archive checksum from
/// https://cdn.mullvad.net/browser/16.0.3/sha256sums-signed-build.txt
pub const ARCHIVE_SHA256: &str = "22d99048713e00ca8d5094feade7363f7c7653b131424df7149f419dc87ca530";
pub const ARCHIVE_URL: &str = "https://cdn.mullvad.net/browser/16.0.3/mullvad-browser-windows-x86_64-16.0.3.exe";
pub const ARCHIVE_BYTES: u64 = 110_171_352;
const ARCHIVE_NAME: &str = "mullvad-browser-windows-x86_64-16.0.3.exe";
const PROVISION_LOCK: Mutex<()> = Mutex::new(());

const MANAGED_CFG: &str = r#"// AntySnake managed Mullvad Browser defaults.
// The stock build disables WebAuthn (browser/app/profile/001-base-profile.js) and the built-in
// soft token makes isUserVerifyingPlatformAuthenticatorAvailable() report false in ESR 153.
pref("security.webauth.webauthn", true);
pref("security.webauth.webauthn_enable_softtoken", false);
pref("security.webauth.webauthn_enable_usbtoken", true);
pref("taskbar.grouping.useprofile", true);
"#;

const AUTOCONFIG_PREF: &str = r#"pref("general.config.filename", "antysnake.cfg");
pref("general.config.obscure_value", 0);
"#;

pub fn version_dir(root: &Path) -> PathBuf {
    root.join("engines").join("mullvad").join(VERSION)
}

pub fn installed_exe(root: &Path) -> Option<PathBuf> {
    let exe = version_dir(root).join("mullvadbrowser.exe");
    exe.is_file().then_some(exe)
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

fn validate_archive(seven: &Path, archive: &Path) -> Result<(), String> {
    let out = Command::new(seven)
        .args(["l", "-slt", "-sccUTF-8"])
        .arg(archive)
        .creation_flags_hidden()
        .output()
        .map_err(|e| format!("could not inspect Mullvad Browser archive: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not inspect Mullvad Browser archive: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Some(raw) = line.strip_prefix("Path = ") else { continue };
        if raw == "[0]" || raw.contains(":\\") {
            continue;
        }
        safe_relative(raw)?;
    }
    Ok(())
}

#[cfg(windows)]
trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
#[cfg(windows)]
impl Hidden for Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(crate::engines::CREATE_NO_WINDOW)
    }
}
#[cfg(not(windows))]
trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
#[cfg(not(windows))]
impl Hidden for Command {
    fn creation_flags_hidden(&mut self) -> &mut Self { self }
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
            // The root payload wins: its omni.ja is the toolkit archive while the copy's is the
            // browser archive. Only files unique to the duplicate are moved up.
            fs::rename(&from, &to).or_else(|_| {
                fs::copy(&from, &to).map(|_| ()).and_then(|_| fs::remove_file(&from))
            }).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn extract_with_7zip(seven: &Path, archive: &Path, staging: &Path) -> Result<(), String> {
    validate_archive(seven, archive)?;
    let out = Command::new(seven)
        .args(["x", "-y", "-sccUTF-8"])
        .arg(format!("-o{}", staging.display()))
        .arg(archive)
        .creation_flags_hidden()
        .output()
        .map_err(|e| format!("could not extract Mullvad Browser: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not extract Mullvad Browser: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    // The NSIS payload stores the app twice: once at the root and once below `Browser`.
    // The second copy also carries the real lowercase `browser/` chrome directory.
    let duplicate = staging.join("Browser");
    if duplicate.is_dir() {
        // Windows is case-insensitive: `Browser` and the real `browser` chrome dir are one name.
        // Rename the payload copy away first so merging can recreate the lowercase directory.
        let copy = staging.join(".Browser-copy");
        fs::rename(&duplicate, &copy).map_err(|e| e.to_string())?;
        merge_dir(&copy, staging)?;
        fs::remove_dir_all(&copy).map_err(|e| e.to_string())?;
    }
    for junk in ["$PLUGINSDIR", "[0]", "system-install", "uninstall.exe.nsis"] {
        let path = staging.join(junk);
        if path.is_dir() { let _ = fs::remove_dir_all(path); } else { let _ = fs::remove_file(path); }
    }
    Ok(())
}

fn extract_with_installer(archive: &Path, staging: &Path) -> Result<(), String> {
    let status = Command::new(archive)
        .arg("/S")
        .arg(format!("/D={}", staging.display()))
        .creation_flags_hidden()
        .status()
        .map_err(|e| format!("could not run the Mullvad Browser installer: {e}"))?;
    if !status.success() { return Err(format!("Mullvad Browser installer failed ({status})")); }
    Ok(())
}

fn install_defaults(staging: &Path) -> Result<(), String> {
    let prefs = staging.join("defaults").join("pref");
    fs::create_dir_all(&prefs).map_err(|e| e.to_string())?;
    fs::write(staging.join("antysnake.cfg"), MANAGED_CFG).map_err(|e| e.to_string())?;
    fs::write(prefs.join("zz-antysnake-autoconfig.js"), AUTOCONFIG_PREF).map_err(|e| e.to_string())
}

fn download(root: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String> {
    let base = root.join("engines").join("mullvad");
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let part = base.join(format!(".{VERSION}.part"));
    let _ = fs::remove_file(&part);
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .user_agent(concat!("AntySnake/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("could not create the download client: {e}"))?;
    let mut response = client.get(ARCHIVE_URL).send()
        .map_err(|e| format!("Mullvad Browser download failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("Mullvad Browser download failed: HTTP {}", response.status()));
    }
    let total = response.content_length().unwrap_or(ARCHIVE_BYTES);
    let mut file = fs::File::create(&part).map_err(|e| format!("could not write the download: {e}"))?;
    let mut hasher = Sha256::new();
    let mut got = 0u64;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut buf = [0u8; 128 * 1024];
    loop {
        let read = response.read(&mut buf).map_err(|e| format!("Mullvad Browser download failed: {e}"))?;
        if read == 0 { break; }
        file.write_all(&buf[..read]).map_err(|e| e.to_string())?;
        hasher.update(&buf[..read]);
        got += read as u64;
        if last.elapsed() >= Duration::from_millis(500) {
            progress(got, total);
            last = Instant::now();
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    progress(got, total);
    let digest = hex::encode(hasher.finalize());
    if digest != ARCHIVE_SHA256 {
        let _ = fs::remove_file(&part);
        return Err(format!("Mullvad Browser checksum mismatch: expected {ARCHIVE_SHA256}, got {digest}"));
    }
    Ok(part)
}

/// Return the managed executable, provisioning it first when needed. Concurrent callers wait for
/// the same extraction; a complete version directory is never downloaded again.
pub fn provision(root: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let provision_lock = &PROVISION_LOCK;
    let _guard = provision_lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(exe) = installed_exe(root) { return Ok(exe); }
    let dest = version_dir(root);
    let base = dest.parent().unwrap_or(root).to_path_buf();
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    if dest.exists() {
        let _ = fs::remove_dir_all(&dest);
    }
    let archive = download(root, &mut progress)?;
    let staging = base.join(format!(".staging-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        match seven_zip() {
            Some(seven) => extract_with_7zip(&seven, &archive, &staging)?,
            None => extract_with_installer(&archive, &staging)?,
        }
        if !staging.join("mullvadbrowser.exe").is_file() {
            return Err("Mullvad Browser archive did not contain mullvadbrowser.exe".into());
        }
        install_defaults(&staging)?;
        fs::write(staging.join("antysnake-build.json"), serde_json::to_string_pretty(&json!({
            "version": VERSION,
            "sha256": ARCHIVE_SHA256,
            "archive": ARCHIVE_NAME,
            "source": ARCHIVE_URL,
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
        return Err(format!("could not install Mullvad Browser: {e}"));
    }
    let _ = fs::remove_file(&archive);
    installed_exe(root).ok_or_else(|| "Mullvad Browser install is incomplete".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_stay_inside() {
        assert_eq!(safe_relative(r"Browser\browser\omni.ja").unwrap(), Path::new("Browser/browser/omni.ja"));
        assert_eq!(safe_relative("./a//b.txt").unwrap(), Path::new("a/b.txt"));
        for bad in ["../x", r"..\x", "/abs", r"C:\abs", ""] {
            assert!(safe_relative(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn duplicate_tree_merges_over_root() {
        let base = std::env::temp_dir().join(format!("as-merge-{}", uuid::Uuid::new_v4().simple()));
        let dup = base.join("Browser");
        fs::create_dir_all(dup.join("browser")).unwrap();
        fs::create_dir_all(dup.join("defaults/pref")).unwrap();
        fs::write(base.join("mullvadbrowser.exe"), "exe").unwrap();
        fs::write(base.join("browser/omni.ja"), "root").unwrap();
        fs::write(dup.join("mullvadbrowser.exe"), "exe2").unwrap();
        fs::write(dup.join("browser/omni.ja"), "dup").unwrap();
        fs::write(dup.join("defaults/pref/x.js"), "pref").unwrap();
        let copy = base.join(".Browser-copy");
        fs::rename(&dup, &copy).unwrap();
        // The archive also wrote the real lowercase browser tree at the root before the merge.
        fs::create_dir_all(base.join("browser")).unwrap();
        fs::write(base.join("browser/omni.ja"), "root").unwrap();
        merge_dir(&copy, &base).unwrap();
        fs::remove_dir_all(&copy).unwrap();
        assert_eq!(fs::read_to_string(base.join("mullvadbrowser.exe")).unwrap(), "exe");
        assert_eq!(fs::read_to_string(base.join("browser/omni.ja")).unwrap(), "root");
        assert_eq!(fs::read_to_string(base.join("defaults/pref/x.js")).unwrap(), "pref");
        fs::remove_dir_all(base).unwrap();
    }

    /// Real provisioning check. Downloads, verifies, extracts and installs the managed build.
    /// `cargo test real_provision -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_provision() {
        let root = std::env::temp_dir().join("as-managed-real");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let exe = provision(&root, |got, total| {
            if got == total || got % (20 * 1024 * 1024) < 128 * 1024 { println!("download {got}/{total}"); }
        }).unwrap();
        assert!(exe.starts_with(root.join("engines").join("mullvad")));
        assert!(exe.is_file());
        assert!(exe.parent().unwrap().join("browser/omni.ja").is_file(), "lowercase browser chrome was lost");
        assert!(exe.parent().unwrap().join("antysnake.cfg").is_file());
        assert!(exe.parent().unwrap().join("defaults/pref/zz-antysnake-autoconfig.js").is_file());
        let again = provision(&root, |_, _| panic!("second provision must not download")).unwrap();
        assert_eq!(exe, again);
        println!("managed exe: {}", exe.display());
    }

    #[test]
    fn managed_defaults_enable_webauthn() {
        let base = std::env::temp_dir().join(format!("as-prefs-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();
        install_defaults(&base).unwrap();
        let cfg = fs::read_to_string(base.join("antysnake.cfg")).unwrap();
        assert!(cfg.contains(r#"pref("security.webauth.webauthn", true);"#));
        assert!(cfg.contains(r#"pref("security.webauth.webauthn_enable_softtoken", false);"#));
        assert!(cfg.contains(r#"pref("security.webauth.webauthn_enable_usbtoken", true);"#));
        let auto = fs::read_to_string(base.join("defaults/pref/zz-antysnake-autoconfig.js")).unwrap();
        assert!(auto.contains(r#"general.config.filename", "antysnake.cfg""#));
        fs::remove_dir_all(base).unwrap();
    }
}
