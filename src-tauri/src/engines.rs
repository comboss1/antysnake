use crate::model::{EngineInfo, Relay};
use std::ffi::OsString;
use std::fs;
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
    ("mullvad", "Mullvad Browser", FIREFOX, "mullvadbrowser.exe"),
    ("camoufox", "Camoufox (spoofed)", FIREFOX, "camoufox.exe"),
    ("chrome", "Google Chrome", CHROMIUM, "chrome.exe"),
    ("edge", "Microsoft Edge", CHROMIUM, "msedge.exe"),
    ("brave", "Brave", CHROMIUM, "brave.exe"),
    ("firefox", "Firefox", FIREFOX, "firefox.exe"),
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
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.2).unwrap_or(FIREFOX)
}

/// Process image name used to find / stop a profile's browser.
pub fn proc_name(engine: &str, custom_exe: &str) -> String {
    if engine == "custom" { return file_name_lower(custom_exe); }
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.3).unwrap_or("mullvadbrowser.exe").to_string()
}

/// Standard install locations (Program Files, Program Files (x86), per-user LocalAppData).
#[cfg(windows)]
pub fn candidates(engine: &str, pf: Option<&Path>, pf86: Option<&Path>, local: Option<&Path>) -> Vec<PathBuf> {
    let rel: &[&str] = match engine {
        "chrome" => &["Google/Chrome/Application/chrome.exe"],
        "edge" => &["Microsoft/Edge/Application/msedge.exe"],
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
        "chrome" => &["google-chrome", "google-chrome-stable", "chromium"],
        "edge" => &["microsoft-edge", "microsoft-edge-stable"],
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

fn label(engine: &str) -> &'static str {
    ENGINES.iter().find(|e| e.0 == engine).map(|e| e.1).unwrap_or("browser")
}

pub fn exe_for(engine: &str, custom_exe: &str) -> Result<PathBuf, String> {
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

/// Every engine with its install state; custom is never "available" (it needs a per-profile path).
pub fn discover() -> Vec<EngineInfo> {
    ENGINES.iter().map(|(id, lbl, fam, _)| {
        let path = if *id == "custom" { None } else { exe_for(id, "").ok() };
        EngineInfo {
            id: id.to_string(), label: lbl.to_string(), family: fam.to_string(),
            available: path.is_some(), path: path.map(|p| p.display().to_string()),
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
    let ps = "$ErrorActionPreference = 'Stop'; $pattern = '*' + [WildcardPattern]::Escape($env:GEO_PDIR) + '*'; Get-CimInstance Win32_Process | Where-Object { $_.Name -eq $env:GEO_EXE -and $_.CommandLine -like $pattern } | Select-Object -ExpandProperty ProcessId";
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

#[cfg(windows)]
fn ps_quote(s: &str) -> String { format!("\"{}\"", s.replace('"', "\\\"")) }

/// Launch through a per-profile shortcut carrying a unique AppUserModelID, so Windows keeps every
/// profile as its own taskbar group instead of folding all windows of the same browser together.
#[cfg(windows)]
pub fn spawn_browser_taskbar(exe: &Path, args: &[OsString], data_dir: &Path, profile_id: &str, log_path: &Path) -> Result<Child, String> {
    const PS: &str = r#"param($Lnk,$Exe,$Args,$Wd,$Aumid)
$w = New-Object -ComObject WScript.Shell
$s = $w.CreateShortcut($Lnk)
$s.TargetPath = $Exe
$s.Arguments = $Args
$s.WorkingDirectory = $Wd
$s.Save()
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class Aumid {
 [StructLayout(LayoutKind.Sequential)] public struct PROPERTYKEY { public Guid fmtid; public uint pid; }
 [StructLayout(LayoutKind.Explicit)] public struct PROPVARIANT { [FieldOffset(0)] public ushort vt; [FieldOffset(8)] public IntPtr p; }
 [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
 interface IPropertyStore { uint GetCount(); void GetAt(uint i, out PROPERTYKEY k); void GetValue(ref PROPERTYKEY k, out PROPVARIANT v); void SetValue(ref PROPERTYKEY k, ref PROPVARIANT v); void Commit(); }
 [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
 static extern IPropertyStore SHGetPropertyStoreFromParsingName(string path, IntPtr pbc, uint flags, ref Guid iid);
 public static void Set(string path, string id) {
  var iid = new Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99");
  var st = SHGetPropertyStoreFromParsingName(path, IntPtr.Zero, 2, ref iid);
  var key = new PROPERTYKEY { fmtid = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), pid = 5 };
  var v = new PROPVARIANT { vt = 31, p = Marshal.StringToCoTaskMemUni(id) };
  st.SetValue(ref key, ref v); st.Commit(); Marshal.FreeCoTaskMem(v.p);
 }
}
"@
[Aumid]::Set($Lnk, $Aumid)
Start-Process -FilePath "$env:WINDIR\System32\cmd.exe" -ArgumentList ('/c start "" "' + $Lnk + '"') -WindowStyle Hidden
"#;
    let script = data_dir.join("launch-taskbar.ps1");
    if !script.is_file() { fs::write(&script, PS).map_err(|e| e.to_string())?; }
    let lnk = data_dir.join("launch.lnk");
    let args_line = args.iter().map(|a| {
        let s = a.to_string_lossy();
        if s.contains(' ') || s.contains('"') { ps_quote(&s) } else { s.into_owned() }
    }).collect::<Vec<_>>().join(" ");
    let log = fs::File::create(log_path).map_err(|e| e.to_string())?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script)
        .arg("-Lnk").arg(&lnk)
        .arg("-Exe").arg(exe)
        .arg("-Args").arg(args_line)
        .arg("-Wd").arg(data_dir)
        .arg("-Aumid").arg(format!("AntySnake.{profile_id}"))
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err));
    no_window(&mut cmd);
    cmd.spawn().map_err(|e| format!("spawn failed: {e}"))
}

#[cfg(not(windows))]
pub fn spawn_browser_taskbar(exe: &Path, args: &[OsString], _data_dir: &Path, _profile_id: &str, log_path: &Path) -> Result<Child, String> {
    spawn_browser(exe, args, log_path)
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

    #[test]
    fn engine_table() {
        assert_eq!(family("chrome", ""), CHROMIUM);
        assert_eq!(family("edge", ""), CHROMIUM);
        assert_eq!(family("mullvad", ""), FIREFOX);
        assert_eq!(family("custom", r"D:\x\Chromium.exe"), CHROMIUM);
        assert_eq!(family("custom", r"D:\x\librewolf.exe"), FIREFOX);
        let labels: Vec<(&str, &str)> = ENGINES.iter().map(|e| (e.0, e.1)).collect();
        assert_eq!(labels, vec![
            ("mullvad", "Mullvad Browser"), ("camoufox", "Camoufox (spoofed)"), ("chrome", "Google Chrome"),
            ("edge", "Microsoft Edge"), ("brave", "Brave"), ("firefox", "Firefox"), ("custom", "Custom executable…"),
        ]);
        let found = discover();
        assert_eq!(found.len(), 7);
        let custom = found.iter().find(|e| e.id == "custom").unwrap();
        assert!(!custom.available && custom.path.is_none());
        assert!(found.iter().all(|e| e.available == e.path.is_some()));
        assert_eq!(proc_name("edge", ""), "msedge.exe");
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
