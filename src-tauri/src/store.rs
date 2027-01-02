use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Dirs {
    pub root: PathBuf,
}
impl Dirs {
    pub fn profiles(&self) -> PathBuf { self.root.join("profiles.json") }
    pub fn proxies(&self) -> PathBuf { self.root.join("proxies.json") }
    pub fn statuses(&self) -> PathBuf { self.root.join("statuses.json") }
    pub fn folders(&self) -> PathBuf { self.root.join("folders.json") }
    pub fn settings(&self) -> PathBuf { self.root.join("settings.json") }
    pub fn notifications(&self) -> PathBuf { self.root.join("notifications.json") }
    pub fn profiledata(&self) -> PathBuf { self.root.join("profiledata") }
    pub fn logs(&self) -> PathBuf { self.root.join("logs") }
    pub fn templates(&self) -> PathBuf { self.root.join("templates.json") }
    pub fn trash(&self) -> PathBuf { self.root.join("trash.json") }
    pub fn history(&self) -> PathBuf { self.root.join("history.json") }
    pub fn library(&self, kind: &str) -> PathBuf { self.root.join(format!("{kind}.json")) }
    pub fn trashdata(&self) -> PathBuf { self.root.join("trashedata") }
    pub fn backups(&self) -> PathBuf { self.root.join("backups") }
    pub fn rdp(&self) -> PathBuf { self.root.join("rdp.json") }
    pub fn rdp_tmp(&self) -> PathBuf { self.root.join("rdp-tmp") }
    pub fn link_tmp(&self) -> PathBuf { self.root.join("link-tmp") }

    pub fn ensure(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.root.clone())?;
        fs::create_dir_all(self.profiledata())?;
        fs::create_dir_all(self.logs())?;
        fs::create_dir_all(self.trashdata())?;
        fs::create_dir_all(self.backups().join(crate::validate::IMPORT_DIR))?;
        fs::create_dir_all(self.link_tmp())?;
        Ok(())
    }
}

pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Stage JSON replacements and byte-for-byte backups on the same volume. The caller must hold
/// the store locks. If a commit rename fails, restore all earlier destinations in reverse order.
pub fn replace_json_batch(
    root: &Path,
    stores: &[(PathBuf, serde_json::Value)],
    before_commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let stage = root.join(format!(".reset-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let mut rollback_errors = Vec::new();
    let result = (|| {
        let mut staged = Vec::with_capacity(stores.len());
        for (i, (path, value)) in stores.iter().enumerate() {
            let old = stage.join(format!("{i}.old"));
            let old = match fs::symlink_metadata(path) {
                Ok(m) if m.is_file() => {
                    fs::copy(path, &old).map_err(|e| format!("{}: {e}", path.display()))?;
                    Some(old)
                }
                Ok(_) => return Err(format!("{} is not a regular file", path.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("{}: {e}", path.display())),
            };
            let next = stage.join(format!("{i}.json"));
            write_json(&next, value).map_err(|e| format!("{}: {e}", path.display()))?;
            staged.push((path, next, old));
        }
        before_commit()?;
        for (i, (path, next, _)) in staged.iter().enumerate() {
            if let Err(e) = fs::rename(next, path) {
                for (path, _, old) in staged[..i].iter().rev() {
                    let restored = match old {
                        Some(old) => fs::rename(old, path),
                        None => fs::remove_file(path),
                    };
                    if let Err(e) = restored { rollback_errors.push(format!("{}: {e}", path.display())); }
                }
                return Err(format!("{}: {e}", path.display()));
            }
        }
        Ok(())
    })();
    if rollback_errors.is_empty() {
        let _ = fs::remove_dir_all(&stage);
        result
    } else {
        let error = result.unwrap_err();
        Err(format!("{error}; rollback failed: {}; backups kept at {}", rollback_errors.join("; "), stage.display()))
    }
}

pub fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let name_s = name.to_string_lossy();
        if matches!(name_s.as_ref(), "cache2" | "startupCache" | "shader-cache" | "crashes" | "minidumps")
            || name_s.ends_with(".sqlite-wal") || name_s.ends_with(".sqlite-shm") {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() { copy_dir(&from, &to)?; } else { fs::copy(&from, &to).map_err(|e| e.to_string())?; }
    }
    Ok(())
}

pub const LEGACY_ID: &str = "com.geckoanty.app";
pub const LEGACY_MARKER: &str = ".migrated-from-geckoanty";

/// First boot under the new identifier: bring the old data dir over. Rename when the new dir is
/// missing or empty (instant, same volume); otherwise copy without overwriting anything. A marker
/// file stops later boots from trying again. Returns "moved" / "copied" when something happened.
pub fn migrate_legacy(old: &Path, new: &Path) -> Result<Option<&'static str>, String> {
    if new.join("profiles.json").exists() || new.join(LEGACY_MARKER).exists() || !old.is_dir() { return Ok(None); }
    let new_empty = !new.exists() || fs::read_dir(new).map(|mut d| d.next().is_none()).unwrap_or(false);
    let mut how = None;
    if new_empty {
        if new.exists() { let _ = fs::remove_dir(new); }
        if let Some(parent) = new.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        if fs::rename(old, new).is_ok() { how = Some("moved"); }
    }
    if how.is_none() {
        copy_missing(old, new)?;
        how = Some("copied");
    }
    let _ = fs::write(new.join(LEGACY_MARKER), old.display().to_string());
    Ok(how)
}

/// Full recursive copy (nothing skipped); files already present in `dst` are kept; symlinks ignored.
fn copy_missing(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        let to = dst.join(entry.file_name());
        if ft.is_symlink() { continue; }
        if ft.is_dir() { copy_missing(&entry.path(), &to)?; }
        else if ft.is_file() && !to.exists() { fs::copy(entry.path(), &to).map_err(|e| format!("{}: {e}", entry.path().display()))?; }
    }
    Ok(())
}

pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = fs::read_dir(path) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { total += dir_size(&p); }
            else if let Ok(m) = e.metadata() { total += m.len(); }
        }
    }
    total
}

/// Rename a doomed dir aside (fast, done under the lock); remove it later with `rm_staged`.
pub fn stage_out(path: &Path) -> Option<PathBuf> {
    if !path.is_dir() { return None; }
    let aside = path.with_file_name(format!(".purge-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    match fs::rename(path, &aside) { Ok(_) => Some(aside), Err(_) => Some(path.to_path_buf()) }
}

/// Remove a staged dir; true when something was left behind.
pub fn rm_staged(path: Option<PathBuf>) -> bool {
    match path {
        None => false,
        Some(p) => { let _ = fs::remove_dir_all(&p); p.exists() }
    }
}

/// UTC civil date/time from unix seconds: (y, m, d, hh, mm, ss).
pub fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32)
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "YYYYMMDD-HHMMSS" (UTC) for backup / archive file names.
pub fn file_stamp() -> String {
    let (y, m, d, hh, mm, ss) = civil(unix_now());
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

pub fn mtime_secs(meta: &fs::Metadata) -> f64 {
    meta.modified().ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf { std::env::temp_dir().join(format!("gk-mig-{tag}-{}", uuid::Uuid::new_v4().simple())) }

    #[test]
    fn replace_json_batch_rolls_back_commit_renames() {
        let root = tmp("reset");
        fs::create_dir(&root).unwrap();
        let (existing, absent, blocked) = (root.join("existing.json"), root.join("absent.json"), root.join("blocked.json"));
        fs::write(&existing, b"[ 1, 2 ]\n").unwrap();
        let stores = [&existing, &absent, &blocked].map(|path| (path.clone(), serde_json::json!([])));

        let result = replace_json_batch(&root, &stores, || {
            // Introduce a conflicting destination only after staging, to fail the third rename.
            fs::create_dir(&blocked).unwrap();
            Ok(())
        });
        assert!(result.unwrap_err().contains("blocked.json"));
        assert_eq!(fs::read(&existing).unwrap(), b"[ 1, 2 ]\n");
        assert!(!absent.exists());
        assert!(blocked.is_dir());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn migration() {
        // rename when the new dir does not exist
        let (old, new) = (tmp("old"), tmp("new"));
        fs::create_dir_all(old.join("profiledata/ab12")).unwrap();
        fs::write(old.join("profiles.json"), "[]").unwrap();
        fs::write(old.join("profiledata/ab12/cookies.sqlite-wal"), "w").unwrap();
        assert_eq!(migrate_legacy(&old, &new).unwrap(), Some("moved"));
        assert!(!old.exists() && new.join("profiles.json").exists() && new.join("profiledata/ab12/cookies.sqlite-wal").exists());
        assert_eq!(migrate_legacy(&old, &new).unwrap(), None);
        let _ = fs::remove_dir_all(&new);

        // copy (no overwrite) when the new dir already has files but no profiles.json
        let (old, new) = (tmp("old"), tmp("new"));
        fs::create_dir_all(old.join("logs")).unwrap();
        fs::write(old.join("profiles.json"), "[1]").unwrap();
        fs::write(old.join("settings.json"), "old").unwrap();
        fs::write(old.join("logs/a.log"), "x").unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("settings.json"), "new").unwrap();
        assert_eq!(migrate_legacy(&old, &new).unwrap(), Some("copied"));
        assert_eq!(fs::read_to_string(new.join("settings.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(new.join("profiles.json")).unwrap(), "[1]");
        assert!(new.join("logs/a.log").exists() && old.exists() && new.join(LEGACY_MARKER).exists());
        assert_eq!(migrate_legacy(&old, &new).unwrap(), None);

        // nothing to do: new already has profiles.json, or no legacy dir
        let other = tmp("none");
        assert_eq!(migrate_legacy(&other, &tmp("x")).unwrap(), None);
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(951782400), (2000, 2, 29, 0, 0, 0));
        assert_eq!(civil(1795804245), (2026, 11, 27, 18, 30, 45));
    }
}
