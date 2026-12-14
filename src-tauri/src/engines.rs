use crate::model::{EngineInfo, Relay};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Hide the console window of our helper processes (no-op outside Windows).
fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = cmd;
}
pub const FIREFOX: &str = "firefox";
pub const CHROMIUM: &str = "chromium";

/// (id, label, family, process name). Custom resolves its process name from customExe.
pub const ENGINES: [(&str, &str, &str, &str); 7] = [
    ("mullvad", "Mullvad Browser (managed)", FIREFOX, "mullvadbrowser.exe"),
    ("camoufox", "Camoufox (managed, spoofed)", FIREFOX, "camoufox.exe"),
    ("chrome", "Google Chrome (managed)", CHROMIUM, "chrome.exe"),
    ("chromium", "Chromium (managed)", CHROMIUM, "chrome.exe"),
    ("brave", "Brave (managed)", CHROMIUM, "brave.exe"),
    ("firefox", "Firefox (managed)", FIREFOX, "firefox.exe"),
    ("custom", "Custom executable…", FIREFOX, ""),
];

/// Chromium-based executables recognised for the custom engine; anything else is launched Gecko-style.
const CHROMIUM_EXES: [&str; 8] = ["chrome.exe", "msedge.exe", "brave.exe", "chromium.exe", "vivaldi.exe", "opera.exe", "thorium.exe", "yandex.exe"];

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from)
}
fn local_appdata() -> PathBuf { env_dir("LOCALAPPDATA").unwrap_or_default() }

fn file_name_lower(path: &str) -> String {
    Path::new(path.trim()).file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn custom_family(custom_exe: &str) -> &'static str {
    if CHROMIUM_EXES.contains(&file_name_lower(custom_exe).as_str()) { CHROMIUM } else { FIREFOX }
}

pub fn family(engine: &str, custom_exe: &str) -> &'static str {
    if engine == "custom" { return custom_family(custom_exe); }
    if engine == "chromium" { return CHROMIUM; }
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.2).unwrap_or(FIREFOX)
}

/// Process image name used to find / stop a profile's browser.
/// Taskbar title short name. The mapping lives here; custom executables use their file stem.
pub fn short_name(engine: &str, custom_exe: &str) -> String {
    match engine {
        "mullvad" => "mvb".into(),
        "camoufox" => "camoufox".into(),
        "chrome" => "chrome".into(),
        "brave" => "brave".into(),
        "firefox" => "firefox".into(),
        "custom" => Path::new(custom_exe.trim()).file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default(),
        other => other.to_string(),
    }
}

/// Browser brand as it appears at the end of its own window title.
pub fn window_brand(engine: &str, custom_exe: &str) -> String {
    match engine {
        "mullvad" => "Mullvad Browser".into(),
        "camoufox" => "Camoufox".into(),
        "chrome" => "Google Chrome".into(),
        "brave" => "Brave".into(),
        "firefox" => "Mozilla Firefox".into(),
        "custom" => Path::new(custom_exe.trim()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        other => other.to_string(),
    }
}

/// `<prefix> — <page title>` while stripping the browser brand and any previous prefix.
pub fn composed_title(current: &str, prefix: &str, brand: &str) -> String {
    let mut base = current.trim();
    if let Some(rest) = base.strip_prefix(prefix) {
        base = rest.trim_start_matches([' ', '—', '–', '-']).trim();
    }
    let cleaned = base.replace(['\u{200B}', '\u{FEFF}'], "");
    base = cleaned.trim();
    let mut brands = vec![brand, "Google Chrome for Testing", "Google Chrome", "Chromium", "Mozilla Firefox", "Mullvad Browser", "Brave", "Camoufox"];
    brands.sort_by_key(|b| std::cmp::Reverse(b.len()));
    for value in brands {
        if value.is_empty() { continue; }
        for sep in [" — ", " – ", " - ", " | "] {
            if let Some(rest) = base.strip_suffix(&format!("{sep}{value}")) {
                base = rest.trim();
                break;
            }
        }
        if base == value { base = ""; }
    }
    if base.is_empty() { prefix.to_string() } else { format!("{prefix} — {base}") }
}

pub fn proc_name(engine: &str, custom_exe: &str) -> String {
    if engine == "custom" { return file_name_lower(custom_exe); }
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.3).unwrap_or("mullvadbrowser.exe").to_string()
}

/// Standard install locations (Program Files, Program Files (x86), per-user LocalAppData).
#[cfg(windows)]
pub fn candidates(engine: &str, pf: Option<&Path>, pf86: Option<&Path>, local: Option<&Path>) -> Vec<PathBuf> {
    let rel: &[&str] = match engine {
        "chrome" => &["Google/Chrome/Application/chrome.exe"],
        "chromium" => &["Chromium/Application/chrome.exe"],
        "brave" => &["BraveSoftware/Brave-Browser/Application/brave.exe"],
        "firefox" => &["Mozilla Firefox/firefox.exe"],
        "mullvad" => &["Mullvad/MullvadBrowser/Release/mullvadbrowser.exe"],
        _ => &[],
    };
    let roots: Vec<&Path> = if engine == "mullvad" { local.into_iter().collect() } else { [pf, pf86, local].into_iter().flatten().collect() };
    let mut out = Vec::new();
    for root in roots {
        for r in rel { out.push(r.split('/').fold(root.to_path_buf(), |p, part| p.join(part))); }
    }
    out
}

/// Unix: look the engine binary up on PATH (and the usual prefixes).
#[cfg(not(windows))]
pub fn candidates(engine: &str, _pf: Option<&Path>, _pf86: Option<&Path>, _local: Option<&Path>) -> Vec<PathBuf> {
    let names: &[&str] = match engine {
        "chrome" => &["google-chrome", "google-chrome-stable"],
        "chromium" => &["chromium", "chromium-browser"],
        "brave" => &["brave-browser", "brave"],
        "firefox" => &["firefox"],
        "mullvad" => &["mullvad-browser", "mullvad-browser-bin"],
        _ => &[],
    };
    let mut dirs: Vec<PathBuf> = ["/usr/bin", "/usr/local/bin", "/opt", "/snap/bin"].into_iter().map(PathBuf::from).collect();
    if let Ok(path) = std::env::var("PATH") { dirs.extend(path.split(':').map(PathBuf::from)); }
    let mut out = Vec::new();
    for dir in dirs { for n in names { out.push(dir.join(n)); } }
    out
}

#[cfg(windows)]
pub fn camoufox_exe() -> Result<PathBuf, String> {
    let base = local_appdata().join("camoufox/camoufox/Cache/browsers/official");
    let mut found: Vec<PathBuf> = fs::read_dir(&base)
        .map_err(|_| "Camoufox not installed".to_string())?
        .flatten()
        .map(|e| e.path().join("camoufox.exe"))
        .filter(|p| p.exists())
        .collect();
    found.sort();
    found.pop().ok_or_else(|| "Camoufox not installed".to_string())
}

#[cfg(not(windows))]
pub fn camoufox_exe() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("CAMOUFOX_EXE") {
        let p = PathBuf::from(p);
        if p.is_file() { return Ok(p); }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    ["/.cache/camoufox/camoufox", "/.local/share/camoufox/camoufox"].iter()
        .map(|s| PathBuf::from(format!("{home}{s}")))
        .find(|p| p.is_file())
        .ok_or_else(|| "Camoufox not installed".to_string())
}

pub fn label(engine: &str) -> &'static str {
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.1).unwrap_or("browser")
}

pub fn system_exe(engine: &str, custom_exe: &str) -> Result<PathBuf, String> {
    match engine {
        "camoufox" => camoufox_exe(),
        "custom" => crate::validate::custom_exe_ok(custom_exe).map(PathBuf::from),
        _ => {
            let (pf, pf86, local) = (env_dir("ProgramFiles"), env_dir("ProgramFiles(x86)"), env_dir("LOCALAPPDATA"));
            candidates(engine, pf.as_deref(), pf86.as_deref(), local.as_deref()).into_iter().find(|p| p.is_file())
                .ok_or_else(|| format!("{} not found", label(engine)))
        }
    }
}

/// System-install fallback (kept for the case where a managed download fails).
#[allow(dead_code)]
pub fn exe_for(engine: &str, custom_exe: &str) -> Result<PathBuf, String> { system_exe(engine, custom_exe) }

/// Every engine with its state. Every non-custom engine is app-managed and provisionable;
/// availability stays true even before the first download, and `path` only exists once provisioned.
pub fn discover(root: Option<&Path>) -> Vec<EngineInfo> {
    ENGINES.iter().map(|(id, lbl, fam, _)| {
        let managed = cfg!(any(windows, target_os = "linux")) && crate::managed::MANAGED_ENGINES.contains(id);
        let path = if managed {
            root.and_then(|root| crate::managed::installed_exe(root, id))
        } else if *id == "custom" {
            None
        } else {
            system_exe(id, "").ok()
        };
        let drm = path.as_ref().filter(|_| matches!(*id, "chrome" | "chromium"))
            .map(|p| p.parent().map(|d| d.join("WidevineCdm").is_dir()).unwrap_or(false));
        EngineInfo {
            id: id.to_string(), label: lbl.to_string(), family: fam.to_string(),
            available: managed || path.is_some(), managed, provisioned: path.is_some(),
            version: crate::managed::version(id).map(str::to_string),
            size_bytes: root.filter(|_| managed).map(|root| crate::managed::installed_size(root, id)).unwrap_or(0),
            drm,
            path: path.map(|p| p.display().to_string()),
        }
    }).collect()
}

/// Command-line arguments for a launch. Chromium switches take `=value` (a separate value would be
/// parsed as a URL); Gecko gets the classic `-no-remote -profile <dir>`.
pub fn launch_args(family: &str, profile_dir: &Path, urls: &[String], extra: &[String]) -> Vec<OsString> {
    let mut out: Vec<OsString> = Vec::new();
    if family == CHROMIUM {
        let mut dir = OsString::from("--user-data-dir=");
        dir.push(profile_dir.as_os_str());
        out.push(dir);
        for a in ["--no-first-run", "--no-default-browser-check", "--disable-background-networking"] { out.push(a.into()); }
    } else {
        out.push("-no-remote".into());
        out.push("-profile".into());
        out.push(profile_dir.as_os_str().to_owned());
    }
    for e in extra { out.push(e.into()); }
    for u in urls { out.push(u.into()); }
    out
}

/// `--proxy-server` value for Chromium (credentials cannot be passed on the command line;
/// Chromium asks for them on first use).
pub fn chromium_proxy(kind: &str, host: &str, port: u16) -> String {
    let scheme = match kind { "socks5" => "socks5", "socks4" => "socks4", _ => "http" };
    format!("--proxy-server={scheme}://{}:{port}", host.trim())
}

/// PIDs of the engine binary launched with this profile dir. Static command, values via env.
pub fn pids_for(profile_dir: &Path, exe: &str) -> Vec<u32> {
    try_pids_for(profile_dir, exe).unwrap_or_default()
}

#[cfg(windows)]
pub fn try_pids_for(profile_dir: &Path, exe: &str) -> Result<Vec<u32>, String> {
    if exe.is_empty() { return Ok(Vec::new()); }
    let ps = "$ErrorActionPreference = 'Stop'; $pattern = '*' + [WildcardPattern]::Escape($env:GEO_PDIR) + '*'; $all = @(Get-CimInstance Win32_Process); $hit = New-Object 'System.Collections.Generic.HashSet[uint32]'; foreach ($p in $all) { if ($p.Name -eq $env:GEO_EXE -and $p.CommandLine -like $pattern) { [void]$hit.Add([uint32]$p.ProcessId) } }; $grew = $true; while ($grew) { $grew = $false; foreach ($p in $all) { if ($hit.Contains([uint32]$p.ParentProcessId) -and -not $hit.Contains([uint32]$p.ProcessId)) { [void]$hit.Add([uint32]$p.ProcessId); $grew = $true } } }; $hit";
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", ps])
        .env("GEO_PDIR", profile_dir)
        .env("GEO_EXE", exe);
    no_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("could not list browser processes: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not list browser processes ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).trim()));
    }
    String::from_utf8_lossy(&out.stdout).split_whitespace()
        .map(|s| s.parse::<u32>().map_err(|e| format!("bad browser process ID: {e}")))
        .collect()
}

/// Unix: walk /proc and match the profile dir in the command line plus the binary name.
#[cfg(not(windows))]
pub fn try_pids_for(profile_dir: &Path, exe: &str) -> Result<Vec<u32>, String> {
    if exe.is_empty() { return Ok(Vec::new()); }
    let want = exe.trim_end_matches(".exe").to_ascii_lowercase();
    let needle = profile_dir.to_string_lossy().to_string();
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc").map_err(|e| e.to_string())? {
        let entry = match entry { Ok(e) => e, Err(_) => continue };
        let pid = match entry.file_name().to_string_lossy().parse::<u32>() { Ok(p) => p, Err(_) => continue };
        let raw = match fs::read(entry.path().join("cmdline")) { Ok(b) if !b.is_empty() => b, _ => continue };
        let text = String::from_utf8_lossy(&raw).replace('\0', " ");
        if !text.contains(&needle) { continue; }
        let first = text.split_whitespace().next().unwrap_or("");
        let base = Path::new(first).file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let comm = fs::read_to_string(entry.path().join("comm")).unwrap_or_default().trim().to_ascii_lowercase();
        if base.contains(&want) || comm == want { found.push(pid); }
    }
    Ok(found)
}

#[cfg_attr(windows, allow(dead_code))]
pub fn spawn_browser(exe: &Path, args: &[OsString], log_path: &Path) -> Result<Child, String> {
    let log = fs::File::create(log_path).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err));
    no_window(&mut cmd);
    cmd.spawn().map_err(|e| format!("spawn failed: {e}"))
}

/// A launched browser root process. On Windows the handle comes from ShellExecuteEx and is closed
/// by the launcher watcher; elsewhere it is unused.
pub struct Launched {
    pub pid: u32,
    pub handle: isize,
}

#[cfg(windows)]
fn win_quote(s: &str) -> String {
    if s.is_empty() || s.contains([' ', '\t', '"']) { format!("\"{}\"", s.replace('"', "\\\"")) } else { s.to_string() }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    pub const COINIT_APARTMENTTHREADED: u32 = 0x2;
    pub const CLSCTX_INPROC_SERVER: u32 = 0x1;
    pub const GPS_READWRITE: u32 = 0x2;
    pub const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    pub const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
    pub const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
    pub const VT_LPWSTR: u16 = 31;
    pub const SW_SHOWNORMAL: i32 = 1;
    pub const STILL_ACTIVE: u32 = 259;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Guid { pub a: u32, pub b: u16, pub c: u16, pub d: [u8; 8] }
    pub const CLSID_SHELL_LINK: Guid = Guid { a: 0x0002_1401, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    pub const IID_SHELL_LINK_W: Guid = Guid { a: 0x0002_14F9, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    pub const IID_PERSIST_FILE: Guid = Guid { a: 0x0000_010B, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    pub const IID_PROPERTY_STORE: Guid = Guid { a: 0x886D_8EEB, b: 0x8CF2, c: 0x4446, d: [0x8D, 0x02, 0xCD, 0xBA, 0x1D, 0xBD, 0xCF, 0x99] };

    #[repr(C)]
    pub struct PropertyKey { pub fmtid: Guid, pub pid: u32 }
    pub const PKEY_APP_USER_MODEL_ID: PropertyKey = PropertyKey {
        fmtid: Guid { a: 0x9F4C_2855, b: 0x9F79, c: 0x4B39, d: [0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3] },
        pid: 5,
    };

    #[repr(C)]
    pub struct PropVariant { pub vt: u16, pub r1: u16, pub r2: u16, pub r3: u16, pub data: isize }

    #[repr(C)]
    pub struct ShellExecuteInfoW {
        pub cb_size: u32, pub f_mask: u32, pub hwnd: isize,
        pub lp_verb: *const u16, pub lp_file: *const u16, pub lp_parameters: *const u16,
        pub lp_directory: *const u16, pub n_show: i32, pub h_inst_app: isize,
        pub lp_id_list: *mut c_void, pub lp_class: *const u16, pub hkey_class: isize,
        pub dw_hot_key: u32, pub h_icon: isize, pub h_process: isize,
    }

    #[repr(C)]
    pub struct ShellLinkVtbl {
        pub query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        pub release: unsafe extern "system" fn(*mut c_void) -> u32,
        pub get_path: unsafe extern "system" fn(),
        pub get_id_list: unsafe extern "system" fn(),
        pub set_id_list: unsafe extern "system" fn(),
        pub get_description: unsafe extern "system" fn(),
        pub set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        pub get_working_directory: unsafe extern "system" fn(),
        pub set_working_directory: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        pub get_arguments: unsafe extern "system" fn(),
        pub set_arguments: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        pub get_hotkey: unsafe extern "system" fn(),
        pub set_hotkey: unsafe extern "system" fn(),
        pub get_show_cmd: unsafe extern "system" fn(),
        pub set_show_cmd: unsafe extern "system" fn(),
        pub get_icon_location: unsafe extern "system" fn(),
        pub set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
        pub set_relative_path: unsafe extern "system" fn(),
        pub resolve: unsafe extern "system" fn(),
        pub set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    }

    #[repr(C)]
    pub struct PersistFileVtbl {
        pub query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        pub release: unsafe extern "system" fn(*mut c_void) -> u32,
        pub get_class_id: unsafe extern "system" fn(),
        pub is_dirty: unsafe extern "system" fn(),
        pub load: unsafe extern "system" fn(),
        pub save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
    }

    #[repr(C)]
    pub struct PropertyStoreVtbl {
        pub query_interface: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        pub release: unsafe extern "system" fn(*mut c_void) -> u32,
        pub get_count: unsafe extern "system" fn(),
        pub get_at: unsafe extern "system" fn(),
        pub get_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32,
        pub set_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> i32,
        pub commit: unsafe extern "system" fn(*mut c_void) -> i32,
    }

    #[link(name = "ole32")]
    extern "system" {
        pub fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
        pub fn CoUninitialize();
        pub fn CoCreateInstance(clsid: *const Guid, outer: *mut c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
        pub fn PropVariantClear(v: *mut PropVariant) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        pub fn SHGetPropertyStoreFromParsingName(path: *const u16, pbc: *mut c_void, flags: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
        pub fn SHGetPropertyStoreForWindow(hwnd: isize, iid: *const Guid, out: *mut *mut c_void) -> i32;
        pub fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetProcessId(process: isize) -> u32;
        pub fn CloseHandle(handle: isize) -> i32;
        pub fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        pub fn GetExitCodeProcess(handle: isize, code: *mut u32) -> i32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn GetApplicationUserModelId(handle: isize, len: *mut u32, buf: *mut u16) -> i32;
        pub fn GetCurrentProcess() -> isize;
        pub fn DuplicateHandle(src: isize, src_handle: isize, dst: isize, out: *mut isize, access: u32, inherit: i32, options: u32) -> i32;
    }
    pub const DUPLICATE_SAME_ACCESS: u32 = 0x0000_0002;
    #[link(name = "user32")]
    extern "system" {
        pub fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, param: isize) -> i32;
        pub fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
        pub fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
        pub fn SetWindowTextW(hwnd: isize, text: *const u16) -> i32;
    }

    pub fn wide(s: &OsStr) -> Vec<u16> { s.encode_wide().chain(Some(0)).collect() }
    pub fn ok(hr: i32, what: &str) -> Result<(), String> {
        if hr < 0 { Err(format!("{what} failed (0x{:08X})", hr as u32)) } else { Ok(()) }
    }

    unsafe fn release(ptr: *mut c_void) {
        if ptr.is_null() { return; }
        let vt = *(ptr as *mut *const usize);
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
        f(ptr);
    }

    /// Write the shortcut and its System.AppUserModel.ID property. Only called when the cached
    /// launch key changes, never on every start.
    pub unsafe fn write_shortcut(lnk: &Path, exe: &Path, args: &str, wd: &Path, aumid: &str) -> Result<(), String> {
        let lnk_w = wide(lnk.as_os_str());
        let exe_w = wide(exe.as_os_str());
        let args_w = wide(OsStr::new(args));
        let wd_w = wide(wd.as_os_str());
        let aumid_w = wide(OsStr::new(aumid));
        let mut link: *mut c_void = null_mut();
        ok(CoCreateInstance(&CLSID_SHELL_LINK, null_mut(), CLSCTX_INPROC_SERVER, &IID_SHELL_LINK_W, &mut link), "CoCreateInstance(ShellLink)")?;
        let result = (|| -> Result<(), String> {
            let vt = *(link as *mut *const ShellLinkVtbl);
            ok(((*vt).set_description)(link, exe_w.as_ptr()), "SetDescription")?;
            ok(((*vt).set_working_directory)(link, wd_w.as_ptr()), "SetWorkingDirectory")?;
            ok(((*vt).set_arguments)(link, args_w.as_ptr()), "SetArguments")?;
            ok(((*vt).set_icon_location)(link, exe_w.as_ptr(), 0), "SetIconLocation")?;
            ok(((*vt).set_path)(link, exe_w.as_ptr()), "SetPath")?;
            let mut persist: *mut c_void = null_mut();
            ok(((*vt).query_interface)(link, &IID_PERSIST_FILE, &mut persist), "QueryInterface(IPersistFile)")?;
            if persist.is_null() { return Err("shortcut has no IPersistFile".into()); }
            let pvt = *(persist as *mut *const PersistFileVtbl);
            let save = ok(((*pvt).save)(persist, lnk_w.as_ptr(), 1), "IPersistFile::Save");
            release(persist);
            save?;
            let mut store: *mut c_void = null_mut();
            ok(SHGetPropertyStoreFromParsingName(lnk_w.as_ptr(), null_mut(), GPS_READWRITE, &IID_PROPERTY_STORE, &mut store), "SHGetPropertyStoreFromParsingName")?;
            if store.is_null() { return Err("shortcut has no property store".into()); }
            let svt = *(store as *mut *const PropertyStoreVtbl);
            let variant = PropVariant { vt: VT_LPWSTR, r1: 0, r2: 0, r3: 0, data: aumid_w.as_ptr() as isize };
            let set = ok(((*svt).set_value)(store, &PKEY_APP_USER_MODEL_ID, &variant), "SetValue(AppUserModelID)");
            let commit = if set.is_ok() { ok(((*svt).commit)(store), "IPropertyStore::Commit") } else { Err(String::new()) };
            release(store);
            set?;
            commit?;
            Ok(())
        })();
        release(link);
        result
    }

    /// Launch a .lnk through the shell and return the root process. ShellExecuteEx applies the
    /// shortcut's AppUserModelID to the taskbar association.
    pub unsafe fn shell_execute(lnk: &Path, wd: &Path) -> Result<Launched, String> {
        let lnk_w = wide(lnk.as_os_str());
        let verb = wide(OsStr::new("open"));
        let wd_w = wide(wd.as_os_str());
        let mut info = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: 0, lp_verb: verb.as_ptr(), lp_file: lnk_w.as_ptr(), lp_parameters: null(),
            lp_directory: wd_w.as_ptr(), n_show: SW_SHOWNORMAL, h_inst_app: 0,
            lp_id_list: null_mut(), lp_class: null(), hkey_class: 0, dw_hot_key: 0, h_icon: 0, h_process: 0,
        };
        if ShellExecuteExW(&mut info) == 0 {
            return Err(format!("ShellExecuteEx failed: {}", std::io::Error::last_os_error()));
        }
        if info.h_process == 0 { return Err("ShellExecuteEx did not return a process handle".into()); }
        let pid = GetProcessId(info.h_process);
        if pid == 0 {
            CloseHandle(info.h_process);
            return Err("ShellExecuteEx returned no process ID".into());
        }
        Ok(Launched { pid, handle: info.h_process })
    }

    struct WindowCtx { pids: Vec<u32>, aumid: Vec<u16>, count: usize }

    unsafe extern "system" fn enum_window(hwnd: isize, param: isize) -> i32 {
        let ctx = &mut *(param as *mut WindowCtx);
        if IsWindowVisible(hwnd) == 0 { return 1; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if !ctx.pids.contains(&pid) { return 1; }
        let mut store: *mut c_void = null_mut();
        if SHGetPropertyStoreForWindow(hwnd, &IID_PROPERTY_STORE, &mut store) < 0 || store.is_null() { return 1; }
        let vt = *(store as *mut *const PropertyStoreVtbl);
        let variant = PropVariant { vt: VT_LPWSTR, r1: 0, r2: 0, r3: 0, data: ctx.aumid.as_ptr() as isize };
        if ((*vt).set_value)(store, &PKEY_APP_USER_MODEL_ID, &variant) >= 0 && ((*vt).commit)(store) >= 0 {
            ctx.count += 1;
        }
        release(store);
        1
    }

    /// Stamp the AUMID on every visible top-level window of the tracked processes.
    pub fn tag_windows(pids: &[u32], aumid: &str) -> usize {
        let mut ctx = WindowCtx { pids: pids.to_vec(), aumid: wide(OsStr::new(aumid)), count: 0 };
        unsafe { EnumWindows(enum_window, &mut ctx as *mut WindowCtx as isize); }
        ctx.count
    }

    struct TitleCtx { pids: Vec<u32>, prefix: String, brand: String, changed: usize }

    unsafe extern "system" fn title_window(hwnd: isize, param: isize) -> i32 {
        let ctx = &mut *(param as *mut TitleCtx);
        if IsWindowVisible(hwnd) == 0 { return 1; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if !ctx.pids.contains(&pid) { return 1; }
        let mut buf = [0u16; 1024];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 { return 1; }
        let current = String::from_utf16_lossy(&buf[..len as usize]);
        let next = composed_title(&current, &ctx.prefix, &ctx.brand);
        if next != current {
            let text = wide(OsStr::new(&next));
            if SetWindowTextW(hwnd, text.as_ptr()) != 0 { ctx.changed += 1; }
        }
        1
    }

    /// Keep `<engine> <profile> — <page title>` on each window without touching other profiles.
    pub fn title_windows(pids: &[u32], prefix: &str, brand: &str) -> usize {
        let mut ctx = TitleCtx { pids: pids.to_vec(), prefix: prefix.to_string(), brand: brand.to_string(), changed: 0 };
        unsafe { EnumWindows(title_window, &mut ctx as *mut TitleCtx as isize); }
        ctx.changed
    }

    #[allow(dead_code)]
    pub fn read_window_titles(pid: u32) -> Vec<String> {
        struct Ctx { pid: u32, out: Vec<String> }
        unsafe extern "system" fn cb(hwnd: isize, param: isize) -> i32 {
            let ctx = &mut *(param as *mut Ctx);
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner != ctx.pid || IsWindowVisible(hwnd) == 0 { return 1; }
            let mut buf = [0u16; 1024];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 { ctx.out.push(String::from_utf16_lossy(&buf[..len as usize])); }
            1
        }
        let mut ctx = Ctx { pid, out: Vec::new() };
        unsafe { EnumWindows(cb, &mut ctx as *mut Ctx as isize); }
        ctx.out
    }

    #[allow(dead_code)]
    pub fn set_window_title(pid: u32, title: &str) -> usize {
        struct Ctx { pid: u32, title: Vec<u16>, changed: usize }
        unsafe extern "system" fn cb(hwnd: isize, param: isize) -> i32 {
            let ctx = &mut *(param as *mut Ctx);
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == ctx.pid && IsWindowVisible(hwnd) != 0 && SetWindowTextW(hwnd, ctx.title.as_ptr()) != 0 {
                ctx.changed += 1;
            }
            1
        }
        let mut ctx = Ctx { pid, title: wide(OsStr::new(title)), changed: 0 };
        unsafe { EnumWindows(cb, &mut ctx as *mut Ctx as isize); }
        ctx.changed
    }

    struct ReadCtx { pid: u32, out: Vec<String> }

    unsafe extern "system" fn read_window(hwnd: isize, param: isize) -> i32 {
        let ctx = &mut *(param as *mut ReadCtx);
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner != ctx.pid { return 1; }
        let mut store: *mut c_void = null_mut();
        if SHGetPropertyStoreForWindow(hwnd, &IID_PROPERTY_STORE, &mut store) < 0 || store.is_null() { return 1; }
        let vt = *(store as *mut *const PropertyStoreVtbl);
        let mut value = PropVariant { vt: 0, r1: 0, r2: 0, r3: 0, data: 0 };
        if ((*vt).get_value)(store, &PKEY_APP_USER_MODEL_ID, &mut value) >= 0 && value.vt == VT_LPWSTR {
            let mut len = 0isize;
            let p = value.data as *const u16;
            while *p.offset(len) != 0 { len += 1; }
            ctx.out.push(String::from_utf16_lossy(std::slice::from_raw_parts(p, len as usize)));
            PropVariantClear(&mut value);
        }
        release(store);
        1
    }

    #[allow(dead_code)]
    pub fn read_window_aumids(pid: u32) -> Vec<String> {
        let mut ctx = ReadCtx { pid, out: Vec::new() };
        unsafe { EnumWindows(read_window, &mut ctx as *mut ReadCtx as isize); }
        ctx.out
    }

    /// Process identity, only available for packaged/identity-bearing processes. Classic desktop
    /// apps normally return APPMODEL_ERROR_NO_APPLICATION here; the window property is the
    /// grouping key that actually matters.
    #[allow(dead_code)]
    pub fn process_aumid(pid: u32) -> String {
        unsafe {
            let handle = OpenProcess(0x1000, 0, pid);
            if handle == 0 { return format!("open failed ({})", std::io::Error::last_os_error()); }
            let mut len = 512u32;
            let mut buf = vec![0u16; len as usize];
            let rc = GetApplicationUserModelId(handle, &mut len, buf.as_mut_ptr());
            CloseHandle(handle);
            if rc != 0 { return format!("error {rc}") + if rc == 15703 { " (no desktop app identity)" } else { "" }; }
            buf.truncate(len.saturating_sub(1) as usize);
            String::from_utf16_lossy(&buf)
        }
    }

    pub fn alive(pid: u32) -> bool {
        unsafe {
            let handle = OpenProcess(0x1000, 0, pid);
            if handle == 0 { return false; }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(handle, &mut code) != 0;
            CloseHandle(handle);
            ok && code == STILL_ACTIVE
        }
    }

    pub fn exited(handle: isize) -> bool {
        if handle == 0 { return true; }
        unsafe { WaitForSingleObject(handle, 0) != 0x102 }
    }
}

/// Launch through a per-profile shortcut carrying a unique AppUserModelID, so Windows keeps every
/// profile as its own taskbar group instead of folding all windows of the same browser together.
/// The shortcut is cached; only changed arguments or a changed executable rewrite it.
#[cfg(windows)]
pub fn spawn_browser_taskbar(exe: &Path, args: &[OsString], data_dir: &Path, profile_id: &str, log_path: &Path) -> Result<Launched, String> {
    let aumid = format!("AntySnake.{profile_id}");
    let args_line = args.iter().map(|a| win_quote(&a.to_string_lossy())).collect::<Vec<_>>().join(" ");
    let lnk = data_dir.join("launch.lnk");
    let key_path = data_dir.join("launch.key");
    let key = format!("{}\n{}\n{}\n", exe.display(), args_line, aumid);
    let fresh = fs::read_to_string(&key_path).map(|old| old == key).unwrap_or(false) && lnk.is_file();
    let mut log = fs::File::create(log_path).map_err(|e| e.to_string())?;
    if !fresh {
        let lnk2 = lnk.clone();
        let exe2 = exe.to_path_buf();
        let dir2 = data_dir.to_path_buf();
        let args2 = args_line.clone();
        let aumid2 = aumid.clone();
        std::thread::spawn(move || {
            unsafe {
                if win::CoInitializeEx(std::ptr::null_mut(), win::COINIT_APARTMENTTHREADED) >= 0 {
                    match win::write_shortcut(&lnk2, &exe2, &args2, &dir2, &aumid2) {
                        Ok(()) => { let _ = fs::write(key_path, key); }
                        Err(e) => { let _ = fs::write(lnk2.with_extension("error"), e); }
                    }
                    win::CoUninitialize();
                }
            }
        }).join().ok();
        if let Ok(e) = fs::read_to_string(lnk.with_extension("error")) {
            let _ = fs::remove_file(lnk.with_extension("error"));
            let _ = writeln!(log, "[antysnake] shortcut: {e}");
            return Err(format!("could not prepare the taskbar shortcut: {e}"));
        }
        if !lnk.is_file() { return Err("could not prepare the taskbar shortcut".into()); }
    }
    let _ = writeln!(log, "[antysnake] launch {} via {}", exe.display(), lnk.display());
    let lnk2 = lnk.clone();
    let dir2 = data_dir.to_path_buf();
    let launched = std::thread::spawn(move || unsafe {
        let mut launched = None;
        if win::CoInitializeEx(std::ptr::null_mut(), win::COINIT_APARTMENTTHREADED) >= 0 {
            launched = Some(win::shell_execute(&lnk2, &dir2));
            win::CoUninitialize();
        }
        launched.unwrap_or_else(|| Err("could not initialize COM for the launch".into()))
    }).join().map_err(|_| "taskbar launch thread failed".to_string())??;
    Ok(launched)
}

#[cfg(windows)]
#[allow(dead_code)]
pub fn process_aumid(pid: u32) -> String { win::process_aumid(pid) }

#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool { win::alive(pid) }

#[cfg(windows)]
pub fn process_exited(handle: isize) -> bool { win::exited(handle) }

#[cfg(windows)]
pub fn close_process(handle: isize) {
    if handle != 0 { unsafe { win::CloseHandle(handle); } }
}

#[cfg(windows)]
pub fn tag_windows(pids: &[u32], aumid: &str) -> usize { win::tag_windows(pids, aumid) }

#[cfg(windows)]
pub fn title_windows(pids: &[u32], prefix: &str, brand: &str) -> usize { win::title_windows(pids, prefix, brand) }

#[cfg(not(windows))]
pub fn pid_alive(pid: u32) -> bool {
    Command::new("kill").arg("-0").arg(pid.to_string()).status().map(|s| s.success()).unwrap_or(false)
}

#[cfg(not(windows))]
pub fn process_exited(handle: isize) -> bool { handle < 0 || !pid_alive(handle as u32) }
#[cfg(not(windows))]
pub fn close_process(_handle: isize) {}
#[cfg(not(windows))]
pub fn tag_windows(_pids: &[u32], _aumid: &str) -> usize { 0 }
#[cfg(not(windows))]
pub fn title_windows(_pids: &[u32], _prefix: &str, _brand: &str) -> usize { 0 }

#[cfg(not(windows))]
pub fn spawn_browser_taskbar(exe: &Path, args: &[OsString], _data_dir: &Path, _profile_id: &str, log_path: &Path) -> Result<Launched, String> {
    let child = spawn_browser(exe, args, log_path)?;
    Ok(Launched { pid: child.id(), handle: child.id() as isize })
}

/// Last-resort direct spawn (no taskbar grouping) used when the shortcut path fails.
#[cfg(windows)]
pub fn spawn_browser_plain(exe: &Path, args: &[OsString], log_path: &Path) -> Result<Launched, String> {
    use std::os::windows::io::AsRawHandle;
    let child = spawn_browser(exe, args, log_path)?;
    let pid = child.id();
    let mut handle: isize = 0;
    let ok = unsafe {
        win::DuplicateHandle(win::GetCurrentProcess(), child.as_raw_handle() as isize,
            win::GetCurrentProcess(), &mut handle, 0, 0, win::DUPLICATE_SAME_ACCESS)
    };
    if ok == 0 { return Err("could not duplicate the browser process handle".into()); }
    Ok(Launched { pid, handle })
}

#[cfg(windows)]
pub fn kill_pid(pid: u32) -> Result<(), String> {
    let mut cmd = Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
    no_window(&mut cmd);
    let out = cmd.output().map_err(|e| format!("could not stop browser process {pid}: {e}"))?;
    if out.status.success() { Ok(()) }
    else { Err(format!("could not stop browser process {pid} ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).trim())) }
}

#[cfg(not(windows))]
pub fn kill_pid(pid: u32) -> Result<(), String> {
    let out = Command::new("kill").args(["-9", &pid.to_string()]).output()
        .map_err(|e| format!("could not stop browser process {pid}: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("could not stop browser process {pid}")) }
}

#[cfg(windows)]
pub fn mullvad_cli() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = env_dir("ProgramFiles").map(|p| p.join("Mullvad VPN").join("resources").join("mullvad.exe")).into_iter().collect();
    c.push(PathBuf::from(r"C:\Program Files\Mullvad VPN\resources\mullvad.exe"));
    c.into_iter().find(|p| p.is_file())
}

#[cfg(not(windows))]
pub fn mullvad_cli() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = ["/usr/bin/mullvad", "/usr/local/bin/mullvad", "/opt/Mullvad VPN/resources/mullvad"]
        .into_iter().map(PathBuf::from).collect();
    if let Ok(path) = std::env::var("PATH") {
        c.extend(path.split(':').map(|d| Path::new(d).join("mullvad")).collect::<Vec<_>>());
    }
    c.into_iter().find(|p| p.is_file())
}

fn mullvad(args: &[&str]) -> Result<String, String> {
    let cli = mullvad_cli().ok_or("Mullvad CLI not found")?;
    let mut cmd = Command::new(cli);
    cmd.args(args);
    no_window(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(text.trim().chars().take(300).collect()) }
}

pub fn repin(location: &str) -> Result<String, String> {
    mullvad(&["relay", "set", "location", location]).map(|t| t.trim().to_string())
}

pub fn relay_list_raw() -> Result<String, String> { mullvad(&["relay", "list"]) }

/// Parses `mullvad relay list`:
/// ```text
/// USA (us)
/// \tNew York, NY (nyc) @ 40.73061°N, -73.93524°W
/// \t\tus-nyc-wg-301 (146.70.x.x, 2a0d:...) - hosted by M247 (rented)
/// ```
/// Hosts that do not look like relay names are dropped. Result: sorted by country, city, host; deduped.
pub fn parse_relays(text: &str) -> Vec<Relay> {
    let strip_code = |s: &str| -> String {
        let s = s.trim();
        match s.rfind(" (") {
            Some(i) if s.ends_with(')') => s[..i].trim().to_string(),
            _ => s.to_string(),
        }
    };
    let (mut country, mut city) = (String::new(), String::new());
    let mut out: Vec<Relay> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() { continue; }
        let depth = line.chars().take_while(|c| *c == '\t').count();
        let body = line.trim();
        match depth {
            0 => { country = strip_code(body); city.clear(); }
            1 => { city = strip_code(body.split(" @ ").next().unwrap_or(body)); }
            _ => {
                let host = body.split_whitespace().next().unwrap_or("");
                if !country.is_empty() && crate::validate::valid_location(host) && host.matches('-').count() >= 2 {
                    out.push(Relay { host: host.to_string(), city: city.clone(), country: country.clone() });
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.country, &a.city, &a.host).cmp(&(&b.country, &b.city, &b.host)));
    out.dedup_by(|a, b| a.host == b.host);
    out
}

pub fn open_folder(path: &Path) -> Result<(), String> {
    Command::new("explorer").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const FIXTURE: &str = "Albania (al)\n\tTirana (tia) @ 41.32795°N, 19.81902°W\n\t\tal-tia-wg-002 (62.101.165.2, 2a04:27c0:0:f::f001) - hosted by iRegister (rented)\n\t\tal-tia-wg-001 (45.142.26.2, 2a04:27c0:0:e::f001) - hosted by iRegister (rented)\n\r\nUSA (us)\r\n\tNew York, NY (nyc) @ 40.73061°N, -73.93524°W\r\n\t\tus-nyc-wg-302 (1.2.3.4, ::1) - hosted by xtom (rented)\r\n\t\tus-nyc-wg-301 (1.2.3.5, ::2) - hosted by xtom (rented)\r\n\tAshburn, VA (qas) @ 39.04376°N, -77.48744°W\r\n\t\tus-qas-wg-101 (185.156.46.130, 2a02::a01f) - hosted by DataPacket (rented)\r\n\t\tnot a relay line\r\n\nAustria (at)\n\tVienna (vie) @ 48.21003°N, 16.36345°W\n\t\tat-vie-wg-001 (146.70.116.130, 2001:ac8:29:b3::f001) - hosted by M247 (rented)\n";

    #[test]
    fn relay_parser() {
        let r = parse_relays(FIXTURE);
        let hosts: Vec<&str> = r.iter().map(|x| x.host.as_str()).collect();
        assert_eq!(hosts, vec!["al-tia-wg-001", "al-tia-wg-002", "at-vie-wg-001", "us-qas-wg-101", "us-nyc-wg-301", "us-nyc-wg-302"]);
        let ny = r.iter().find(|x| x.host == "us-nyc-wg-301").unwrap();
        assert_eq!((ny.city.as_str(), ny.country.as_str()), ("New York, NY", "USA"));
        assert_eq!(r[0].city, "Tirana");
        assert_eq!(r[0].country, "Albania");
        assert!(parse_relays("").is_empty());
        assert!(parse_relays("Error: daemon not running").is_empty());
    }

    /// Trimmed real `mullvad relay list` output (CLI 2026.5).
    #[test]
    fn relay_parser_real_output() {
        const RELAYS: &str = "Albania (al)\n\tTirana (tia) @ 41.32795°N, 19.81902°W\n\t\tal-tia-wg-001 (45.142.26.2, 2a04:27c0:0:e::f001) - hosted by iRegister (rented)\n\t\tal-tia-wg-002 (62.101.165.2, 2a04:27c0:0:f::f001) - hosted by iRegister (rented)\n\t\tal-tia-wg-003 (45.142.26.126, 2a04:27c0:0:c::f001) - hosted by iRegister (rented)\n\t\tal-tia-wg-004 (62.101.165.126, 2a04:27c0:0:d::f001) - hosted by iRegister (rented)\n\nArgentina (ar)\n\tBuenos Aires (bue) @ -34.47456°N, -58.66452°W\n\t\tar-bue-wg-001 (149.22.83.2, 2a02:6ea0:f002:1::f001) - hosted by DataPacket (rented)\n\t\tar-bue-wg-002 (149.22.83.31, 2a02:6ea0:f002:2::f001) - hosted by DataPacket (rented)\n\nAustralia (au)\n\tAdelaide (adl) @ -34.92123°N, 138.59950°W\n\t\tau-adl-wg-301 (103.214.20.50, 2404:f780:0:deb::c1f) - hosted by hostuniversal (rented)\n\t\tau-adl-wg-302 (103.214.20.130, 2404:f780:0:dec::c2f) - hosted by hostuniversal (rented)\n\t\tau-adl-wg-303 (103.214.20.162, 2404:f780:0:def::f201) - hosted by hostuniversal (rented)\n\tBrisbane (bne) @ -27.47100°N, 153.02340°W\n\t\tau-bne-wg-301 (103.216.220.18, 2404:f780:4:deb::f001) - hosted by hostuniversal (rented)\n\t\tau-bne-wg-302 (103.216.220.34, 2404:f780:4:dec::a02f) - hosted by hostuniversal (rented)\n\t\tau-bne-wg-303 (103.216.220.66, 2404:f780:4:def::f201) - hosted by hostuniversal (rented)\n\tMelbourne (mel) @ -37.81502°N, 144.94601°W\n\t\tau-mel-wg-401 (163.47.16.146, 2406:d501:f:dfa::f001) - hosted by hostuniversal (rented)\n\t\tau-mel-wg-402 (163.47.16.150, 2406:d501:f:dfb::f001) - hosted by hostuniversal (rented)\n\t\tau-mel-wg-403 (163.47.16.154, 2406:d501:f:dfc::f001) - hosted by hostuniversal (rented)\n\tPerth (per) @ -31.95351°N, 115.85705°W\n\t\tau-per-wg-001 (158.173.123.2, 2406:d501:f:dfe::f001) - hosted by hostuniversal (rented)\n\t\tau-per-wg-003 (158.173.123.161, 2406:d501:f:e00::f001) - hosted by hostuniversal (rented)\n\tSydney (syd) @ -33.86148°N, 151.20548°W\n\t\tau-syd-wg-001 (146.70.200.2, 2001:ac8:84:5::f001) - hosted by M247 (rented)\nUSA (us)\n\tAshburn, VA (qas) @ 39.04376°N, -77.48744°W\n\t\tus-qas-wg-101 (185.156.46.130, 2a02:6ea0:e206:1::a01f) - hosted by DataPacket (rented)\n\t\tus-qas-wg-102 (185.156.46.143, 2a02:6ea0:e206:2::a02f) - hosted by DataPacket (rented)\n\tNew York, NY (nyc) @ 40.73061°N, -73.93524°W\n\t\tus-nyc-wg-301 (143.244.47.65, 2a02:6ea0:c43f::f001) - hosted by DataPacket (rented)\n\t\tus-nyc-wg-302 (143.244.47.78, 2a02:6ea0:c43f:1::f001) - hosted by DataPacket (rented)\n\t\tus-nyc-wg-303 (143.244.47.91, 2a02:6ea0:c43f:2::b52f) - hosted by DataPacket (rented)\n";
        let r = parse_relays(RELAYS);
        assert_eq!(r.len(), 23);
        assert_eq!(r[0], Relay { host: "al-tia-wg-001".into(), city: "Tirana".into(), country: "Albania".into() });
        let ny: Vec<&str> = r.iter().filter(|x| x.city == "New York, NY").map(|x| x.host.as_str()).collect();
        assert_eq!(ny, vec!["us-nyc-wg-301", "us-nyc-wg-302", "us-nyc-wg-303"]);
        assert_eq!(r.last().unwrap().host, "us-nyc-wg-303");
        assert!(r.iter().any(|x| x.city == "Buenos Aires" && x.country == "Argentina"));
        assert!(r.windows(2).all(|w| (&w[0].country, &w[0].city, &w[0].host) <= (&w[1].country, &w[1].city, &w[1].host)));
    }

    #[test]
    fn engine_args() {
        let dir = Path::new(r"C:\data\profiledata\ab12cd34");
        let urls = vec!["https://a.com".to_string()];
        let c = launch_args(CHROMIUM, dir, &urls, &["--proxy-server=socks5://h:1".to_string()]);
        let c: Vec<String> = c.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(c, vec![
            r"--user-data-dir=C:\data\profiledata\ab12cd34", "--no-first-run", "--no-default-browser-check",
            "--disable-background-networking", "--proxy-server=socks5://h:1", "https://a.com",
        ]);
        let f: Vec<String> = launch_args(FIREFOX, dir, &urls, &[]).iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(f, vec!["-no-remote", "-profile", r"C:\data\profiledata\ab12cd34", "https://a.com"]);
        assert_eq!(chromium_proxy("socks5", " h.com ", 1080), "--proxy-server=socks5://h.com:1080");
        assert_eq!(chromium_proxy("https", "h", 1), "--proxy-server=http://h:1");
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn read_existing_aumids() {
        for raw in std::env::var("ANTYSNAKE_PIDS").unwrap_or_default().split(',') {
            if let Ok(pid) = raw.parse::<u32>() {
                println!("pid {pid} process={} windows={:?} titles={:?}", process_aumid(pid), super::win::read_window_aumids(pid), super::win::read_window_titles(pid));
            }
        }
    }

    #[test]
    fn taskbar_titles_are_stable_and_prefixed() {
        assert_eq!(composed_title("New Tab — Mullvad Browser", "mvb Shop", "Mullvad Browser"), "mvb Shop — New Tab");
        assert_eq!(composed_title("mvb Shop — New Tab — Mullvad Browser", "mvb Shop", "Mullvad Browser"), "mvb Shop — New Tab");
        assert_eq!(composed_title("Mullvad Browser", "mvb Shop", "Mullvad Browser"), "mvb Shop");
        assert_eq!(composed_title("mvb Shop", "mvb Shop", "Mullvad Browser"), "mvb Shop");
        assert_eq!(short_name("mullvad", ""), "mvb");
        assert_eq!(short_name("custom", r"D:\Apps\LibreWolf.exe"), "librewolf");
        assert_eq!(window_brand("chrome", ""), "Google Chrome");
        assert_eq!(composed_title("Inbox - Gmail - Google Chrome", "chrome A", "Google Chrome"), "chrome A — Inbox - Gmail");
        assert_eq!(composed_title("New tab – Google Chrome for Testing", "chrome A", "Google Chrome"), "chrome A — New tab");
        assert_eq!(composed_title("Page — Mozilla Firefox", "firefox A", "Mozilla Firefox"), "firefox A — Page");
    }

    /// Real launch check: two profiles must end up with distinct per-window AUMIDs.
    /// Run with ANTYSNAKE_TEST_EXE pointing at the managed mullvadbrowser.exe:
    /// `cargo test real_taskbar_aumids -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_taskbar_aumids() {
        let exe = PathBuf::from(std::env::var("ANTYSNAKE_TEST_EXE").expect("ANTYSNAKE_TEST_EXE"));
        let base = std::env::temp_dir().join(format!("as-aumid-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();
        let mut launched = Vec::new();
        for id in ["aumid111", "aumid222"] {
            let dir = base.join(id);
            fs::create_dir_all(&dir).unwrap();
            let args = launch_args(FIREFOX, &dir, &[], &[]);
            let helper = spawn_browser_taskbar(&exe, &args, &dir, id, &dir.join("launch.log")).unwrap();
            launched.push((id, dir, helper));
        }
        std::thread::sleep(Duration::from_millis(1500));
        // A shortcut launch returns a short-lived shell helper; the real browser root owns the
        // profile dir, exactly like the production watcher discovers.
        let mut roots: Vec<(&str, Vec<u32>)> = Vec::new();
        for (id, dir, _helper) in &launched {
            let pids = pids_for(dir, "mullvadbrowser.exe");
            assert!(!pids.is_empty(), "no browser for {id}");
            roots.push((id, pids));
        }
        for (id, pids) in &roots {
            tag_windows(pids, &format!("AntySnake.{id}"));
        }
        for _ in 0..40 {
            for (id, pids) in &roots { tag_windows(pids, &format!("AntySnake.{id}")); }
            let ok = roots.iter().all(|(id, pids)| {
                let windows: Vec<String> = pids.iter().flat_map(|p| win::read_window_aumids(*p)).collect();
                !windows.is_empty() && windows.iter().all(|a| a == &format!("AntySnake.{id}"))
            });
            if ok { break; }
            std::thread::sleep(Duration::from_millis(250));
        }
        let mut seen = Vec::new();
        for (id, pids) in &roots {
            let mut windows = Vec::new();
            for pid in pids { windows.extend(win::read_window_aumids(*pid)); }
            println!("pids {pids:?} process={} windows={windows:?}", process_aumid(pids[0]));
            assert!(!windows.is_empty(), "profile {id} has no visible window");
            assert!(windows.iter().all(|a| a == &format!("AntySnake.{id}")), "wrong window AUMID for {id}: {windows:?}");
            seen.extend(windows);
        }
        assert_eq!(seen, vec!["AntySnake.aumid111".to_string(), "AntySnake.aumid222".to_string()]);
        for (id, pids) in &roots {
            let prefix = format!("mvb {id}");
            for _ in 0..10 {
                title_windows(pids, &prefix, "Mullvad Browser");
                let mut titles = Vec::new();
                for pid in pids { titles.extend(win::read_window_titles(*pid)); }
                if !titles.is_empty() && titles.iter().all(|t| t.starts_with(&prefix)) { break; }
                std::thread::sleep(Duration::from_millis(150));
            }
            let mut titles = Vec::new();
            for pid in pids { titles.extend(win::read_window_titles(*pid)); }
            println!("titles {id}: {titles:?}");
            assert!(titles.iter().all(|t| t.starts_with(&format!("{prefix} — ")) || t == &prefix), "unprefixed title: {titles:?}");
        }
        // Simulate a tab change overwriting the title: prefix is restored, not stacked.
        let (id, pids) = &roots[0];
        let window_pid = pids.iter().copied().find(|p| !win::read_window_titles(*p).is_empty()).unwrap();
        assert!(win::set_window_title(window_pid, "Cart — Mullvad Browser") > 0);
        title_windows(pids, &format!("mvb {id}"), "Mullvad Browser");
        let mut changed = Vec::new();
        for pid in pids { changed.extend(win::read_window_titles(*pid)); }
        assert!(changed.iter().all(|t| t == &format!("mvb {id} — Cart")), "{changed:?}");
        for (_, pids) in &roots { for pid in pids { let _ = kill_pid(*pid); } }
        for (_, _, helper) in &launched { close_process(helper.handle); }
        std::thread::sleep(Duration::from_millis(800));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn engine_table() {
        assert_eq!(family("chrome", ""), CHROMIUM);
        assert_eq!(family("chromium", ""), CHROMIUM);
        assert_eq!(family("mullvad", ""), FIREFOX);
        assert_eq!(family("custom", r"D:\x\Chromium.exe"), CHROMIUM);
        assert_eq!(family("custom", r"D:\x\librewolf.exe"), FIREFOX);
        let labels: Vec<(&str, &str)> = ENGINES.iter().map(|e| (e.0, e.1)).collect();
        assert_eq!(labels, vec![
            ("mullvad", "Mullvad Browser (managed)"), ("camoufox", "Camoufox (managed, spoofed)"),
            ("chrome", "Google Chrome (managed)"), ("chromium", "Chromium (managed)"),
            ("brave", "Brave (managed)"),
            ("firefox", "Firefox (managed)"), ("custom", "Custom executable…"),
        ]);
        let found = discover(None);
        assert_eq!(found.len(), 7);
        let custom = found.iter().find(|e| e.id == "custom").unwrap();
        assert!(!custom.available && custom.path.is_none());
        assert!(found.iter().all(|e| e.available == (e.managed || e.path.is_some())));
        assert!(found.iter().find(|e| e.id == "mullvad").unwrap().available);
        assert_eq!(proc_name("chromium", ""), "chrome.exe");
        assert_eq!(proc_name("custom", r"D:\Apps\LibreWolf.exe"), "librewolf.exe");
        assert_eq!(proc_name("custom", ""), "");
        let pf = PathBuf::from(r"C:\PF");
        let c = candidates("chrome", Some(&pf), None, Some(Path::new(r"C:\L")));
        assert_eq!(c, vec![pf.join("Google").join("Chrome").join("Application").join("chrome.exe"),
                           PathBuf::from(r"C:\L").join("Google").join("Chrome").join("Application").join("chrome.exe")]);
        assert!(candidates("custom", Some(&pf), None, None).is_empty());
        assert_eq!(candidates("mullvad", Some(&pf), None, Some(Path::new(r"C:\L"))).len(), 1);
    }
}
