//! RDP servers: validation, DPAPI password protection, .rdp rendering, temp files, TCP check.
//! The commands (store, history, notify) live in commands.rs.
use crate::engines::CREATE_NO_WINDOW;
use crate::model::{rdp_port, RdpServer};
use crate::validate::trim_name;
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::net::{Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const HOST_MAX: usize = 255;
pub const USER_MAX: usize = 100;
pub const PW_MAX: usize = 256;
pub const TEXT_MAX: usize = 400;
pub const RDP_MAX_ITEMS: usize = 500;
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// mstsc reads the file at start; the temp copy (with the blob) is removed after this.
pub const TMP_TTL: Duration = Duration::from_secs(15);

pub fn blank() -> RdpServer {
    RdpServer {
        id: String::new(), name: String::new(), host: String::new(), port: rdp_port(), username: String::new(),
        tags: String::new(), notes: String::new(), pw_blob: None, last_open: None,
    }
}

fn host_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Za-z0-9_]([A-Za-z0-9._-]*[A-Za-z0-9_])?\.?$").unwrap())
}

/// Plain hostname / IPv4 / IPv6 literal (brackets optional, stored without). No port, no scheme.
pub fn clean_host(raw: &str) -> Result<String, String> {
    let h = raw.trim();
    if h.is_empty() { return Err("host is required".into()); }
    if h.chars().count() > HOST_MAX { return Err(format!("host must be at most {HOST_MAX} characters")); }
    let bare = h.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or(h);
    if bare.parse::<Ipv6Addr>().is_ok() { return Ok(bare.to_ascii_lowercase()); }
    if h.contains(':') { return Err("host must be a plain hostname or IP address (set the port separately)".into()); }
    if !host_re().is_match(h) { return Err("host must be a hostname or IP address".into()); }
    Ok(h.to_string())
}

/// null → 3389; otherwise an integer 1..=65535.
pub fn parse_port(v: &Value) -> Result<u16, String> {
    if v.is_null() { return Ok(rdp_port()); }
    let n = v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite() && f.fract() == 0.0).map(|f| f as i64));
    match n {
        Some(n) if (1..=65535).contains(&n) => Ok(n as u16),
        _ => Err("port must be 1-65535".into()),
    }
}

/// Trimmed; `DOMAIN\user` and `user@domain` are fine. Too long is an error (never truncate a login).
pub fn clean_username(raw: &str) -> Result<String, String> {
    let u = raw.trim();
    if u.chars().count() > USER_MAX { return Err(format!("username must be at most {USER_MAX} characters")); }
    if u.chars().any(|c| c.is_control()) { return Err("username must not contain control characters".into()); }
    Ok(u.to_string())
}

/// Non-password fields of a create / update payload. On create a missing name falls back to the host.
pub fn apply(s: &mut RdpServer, data: &Value, creating: bool) -> Result<(), String> {
    if let Some(v) = data.get("host") { s.host = clean_host(v.as_str().unwrap_or(""))?; }
    if creating && s.host.is_empty() { return Err("host is required".into()); }
    if let Some(v) = data.get("port") { s.port = parse_port(v)?; }
    if let Some(v) = data.get("username") { s.username = clean_username(v.as_str().unwrap_or(""))?; }
    for (key, field) in [("tags", &mut s.tags), ("notes", &mut s.notes)] {
        if let Some(v) = data.get(key) { *field = v.as_str().unwrap_or("").chars().take(TEXT_MAX).collect(); }
    }
    match data.get("name").and_then(|v| v.as_str()) {
        Some(v) if !(creating && v.trim().is_empty()) => s.name = trim_name(v)?,
        _ if creating => s.name = trim_name(&s.host)?,
        _ => {}
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub enum PwChange { Keep, Set(String), Clear }

/// Password rule: absent (or null) keeps the stored blob; "" clears it; a non-empty string replaces
/// it. `hasPassword` in the payload is ignored. Anything else is an error. On create Keep/Clear = none.
pub fn pw_change(data: &Value) -> Result<PwChange, String> {
    match data.get("password") {
        None | Some(Value::Null) => Ok(PwChange::Keep),
        Some(Value::String(pw)) if pw.is_empty() => Ok(PwChange::Clear),
        Some(Value::String(pw)) => {
            if pw.chars().count() > PW_MAX { return Err(format!("password must be at most {PW_MAX} characters")); }
            if pw.contains('\0') { return Err("password must not contain NUL characters".into()); }
            Ok(PwChange::Set(pw.clone()))
        }
        Some(_) => Err("password must be a string".into()),
    }
}

/// Lowercase hex with whitespace removed; None when it is not a plausible hex blob.
pub fn norm_blob(b: &str) -> Option<String> {
    let h: String = b.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    (h.len() >= 32 && h.len() % 2 == 0 && h.bytes().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

pub fn full_address(host: &str, port: u16) -> String {
    if host.parse::<Ipv6Addr>().is_ok() { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

/// .rdp body (CRLF lines). The password line only appears with a valid blob.
pub fn render(s: &RdpServer) -> String {
    let mut lines = vec![
        format!("full address:s:{}", full_address(&s.host, s.port)),
        format!("username:s:{}", s.username),
        "domain:s:".to_string(),
    ];
    if let Some(blob) = s.pw_blob.as_deref().and_then(norm_blob) {
        lines.push(format!("password 51:b:{blob}"));
        lines.push("prompt for credentials:i:0".into());
    }
    for l in [
        "screen mode id:i:1", "smart sizing:i:1", "dynamic resolution:i:1", "disable wallpaper:i:0",
        "redirectclipboard:i:1", "audiomode:i:0", "authentication level:i:2", "enablecredsspsupport:i:1",
    ] {
        lines.push(l.into());
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

/// UTF-16LE with BOM, the encoding mstsc itself writes.
pub fn encode(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in text.encode_utf16() { out.extend_from_slice(&u.to_le_bytes()); }
    out
}

/// DPAPI (CurrentUser) over the UTF-16LE password; returns the lowercase hex blob. The password
/// goes over stdin as hex of its UTF-8 bytes (no codepage issues, never on the command line).
#[cfg(windows)]
pub fn protect(pw: &str) -> Result<String, String> {
    const PS: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$h = [Console]::In.ReadToEnd().Trim()
$b = New-Object byte[] ($h.Length / 2)
for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($h.Substring($i * 2, 2), 16) }
$u = [Text.Encoding]::Unicode.GetBytes([Text.Encoding]::UTF8.GetString($b))
$p = [Security.Cryptography.ProtectedData]::Protect($u, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[BitConverter]::ToString($p).Replace('-', '').ToLower()"#;
    let fail = || "could not protect password".to_string();
    let out = run_ps_stdin(PS, &hex::encode(pw.as_bytes())).map_err(|_| fail())?;
    norm_blob(&out).ok_or_else(fail)
}

/// Unix: no DPAPI — store the UTF-16LE bytes as hex (left-padded to the 16-byte minimum).
#[cfg(not(windows))]
pub fn protect(pw: &str) -> Result<String, String> {
    let mut bytes: Vec<u8> = pw.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    while bytes.len() < 16 { bytes.insert(0, 0); }
    Ok(hex::encode(bytes))
}

#[cfg(windows)]
pub(crate) fn run_ps_stdin(script: &str, input: &str) -> Result<String, ()> {
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| ())?;
    {
        let mut stdin = child.stdin.take().ok_or(())?;
        stdin.write_all(input.as_bytes()).map_err(|_| ())?;
    }
    let out = child.wait_with_output().map_err(|_| ())?;
    if !out.status.success() { return Err(()); }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn tmp_name(id: &str, millis: u128) -> String { format!("{id}-{millis}.rdp") }

fn is_tmp_for(name: &str, id: Option<&str>) -> bool {
    let Some(stem) = name.strip_suffix(".rdp") else { return false };
    let Some((owner, stamp)) = stem.rsplit_once('-') else { return false };
    !stamp.is_empty() && stamp.bytes().all(|c| c.is_ascii_digit()) && id.is_none_or(|i| owner == i)
}

/// Remove temp .rdp files for one id (or all of them). Best effort.
pub fn sweep_tmp(dir: &Path, id: Option<&str>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if is_tmp_for(&e.file_name().to_string_lossy(), id) { let _ = fs::remove_file(e.path()); }
    }
}

/// Delete one temp file once mstsc has had time to read it.
pub fn remove_later(path: PathBuf) {
    std::thread::spawn(move || {
        std::thread::sleep(TMP_TTL);
        let _ = fs::remove_file(&path);
    });
}

#[cfg(windows)]
fn mstsc_exe() -> PathBuf {
    let sys = std::env::var_os("SystemRoot").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let exe = sys.join("System32").join("mstsc.exe");
    if exe.is_file() { exe } else { PathBuf::from("mstsc.exe") }
}

/// GUI app: normal creation flags; returns as soon as mstsc is started.
#[cfg(windows)]
pub fn launch(file: &Path) -> Result<(), String> {
    Command::new(mstsc_exe()).arg(file).spawn().map(|_| ()).map_err(|e| format!("could not start mstsc: {e}"))
}

/// Unix: FreeRDP when present, otherwise hand the .rdp to the desktop opener.
#[cfg(not(windows))]
pub fn launch(file: &Path) -> Result<(), String> {
    if Command::new("xfreerdp").arg(file).spawn().is_ok() { return Ok(()); }
    Command::new("xdg-open").arg(file).spawn().map(|_| ()).map_err(|e| format!("could not open the .rdp file: {e}"))
}

/// TCP connect within `budget` (DNS included). Ok(ms) on success.
pub fn tcp_check(host: &str, port: u16, budget: Duration) -> Result<u64, String> {
    let start = Instant::now();
    let addrs: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(|_| "could not resolve host".to_string())?.collect();
    if addrs.is_empty() { return Err("could not resolve host".into()); }
    let timed_out = format!("timed out after {} s", budget.as_secs());
    let mut last = timed_out.clone();
    for a in addrs.iter().take(4) {
        let left = budget.saturating_sub(start.elapsed());
        if left.is_zero() { last = timed_out.clone(); break; }
        match TcpStream::connect_timeout(a, left) {
            Ok(_) => return Ok(start.elapsed().as_millis() as u64),
            Err(e) => last = match e.kind() {
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => timed_out.clone(),
                std::io::ErrorKind::ConnectionRefused => "connection refused (port closed)".into(),
                _ => e.to_string().chars().take(120).collect(),
            },
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RdpView;
    use serde_json::json;

    const BLOB: &str = "01000000D08C9DDF0115D1118C7A00C04FC297EB0100000000AABB";

    fn server() -> RdpServer {
        let mut s = blank();
        apply(&mut s, &json!({"name": "Box", "host": "10.0.0.5", "port": 3390, "username": "CORP\\me"}), true).unwrap();
        s.id = "ab12cd34".into();
        s
    }

    #[test]
    fn renders_rdp_file() {
        let mut s = server();
        s.pw_blob = Some(format!(" {} \n{}", &BLOB[..20], &BLOB[20..]));
        let body = render(&s);
        let lines: Vec<&str> = body.split("\r\n").collect();
        assert_eq!(lines[0], "full address:s:10.0.0.5:3390");
        assert_eq!(lines[1], "username:s:CORP\\me");
        assert_eq!(lines[2], "domain:s:");
        assert_eq!(lines[3], format!("password 51:b:{}", BLOB.to_ascii_lowercase()));
        for want in ["screen mode id:i:1", "smart sizing:i:1", "disable wallpaper:i:0", "redirectclipboard:i:1", "audiomode:i:0", "prompt for credentials:i:0"] {
            assert!(lines.contains(&want), "{want}");
        }
        assert!(!body.contains("screen mode id:i:2") && body.ends_with("\r\n") && !body.replace("\r\n", "").contains('\n'));

        s.pw_blob = None;
        assert!(!render(&s).contains("password 51") && !render(&s).contains("prompt for credentials"));
        s.pw_blob = Some("not hex!".into());
        assert!(!render(&s).contains("password 51"));

        s.host = clean_host("[FE80::1]").unwrap();
        s.port = 3389;
        assert!(render(&s).starts_with("full address:s:[fe80::1]:3389\r\n"));

        let bytes = encode("ab");
        assert_eq!(bytes, vec![0xFF, 0xFE, b'a', 0, b'b', 0]);
    }

    #[test]
    fn validation_clamps() {
        let s = server();
        assert_eq!((s.name.as_str(), s.host.as_str(), s.port, s.username.as_str()), ("Box", "10.0.0.5", 3390, "CORP\\me"));

        let mut s = blank();
        apply(&mut s, &json!({"host": " rdp.example.com ", "name": "  ", "tags": "t".repeat(500), "notes": 5}), true).unwrap();
        assert_eq!((s.name.as_str(), s.host.as_str(), s.port), ("rdp.example.com", "rdp.example.com", 3389));
        assert_eq!(s.tags.chars().count(), TEXT_MAX);
        assert_eq!(s.notes, "");

        let mut s = blank();
        apply(&mut s, &json!({"host": "h", "name": "x".repeat(80), "port": null}), true).unwrap();
        assert_eq!((s.name.chars().count(), s.port), (60, 3389));

        let err = |data: Value| { let mut s = blank(); apply(&mut s, &data, true).unwrap_err() };
        assert!(err(json!({"name": "x"})).contains("host is required"));
        assert!(err(json!({"host": "  "})).contains("host is required"));
        assert!(err(json!({"host": "h:3389"})).contains("plain hostname"));
        assert!(err(json!({"host": "a b"})).contains("hostname or IP"));
        assert!(err(json!({"host": "h\r\nusername:s:x"})).contains("hostname or IP"));
        assert!(err(json!({"host": "x".repeat(256)})).contains("255"));
        assert!(err(json!({"host": "h", "port": 0})).contains("1-65535"));
        assert!(err(json!({"host": "h", "port": 65536})).contains("1-65535"));
        assert!(err(json!({"host": "h", "port": "3389"})).contains("1-65535"));
        assert!(err(json!({"host": "h", "port": 33.5})).contains("1-65535"));
        assert!(err(json!({"host": "h", "username": "u".repeat(101)})).contains("100"));
        assert!(err(json!({"host": "h", "username": "a\nb"})).contains("control"));
        assert_eq!(parse_port(&json!(65535)).unwrap(), 65535);
        assert_eq!(parse_port(&json!(1.0)).unwrap(), 1);
        assert_eq!(clean_host("x".repeat(255).as_str()).unwrap().len(), 255);
        assert_eq!(clean_host("my_host.local.").unwrap(), "my_host.local.");

        // update: untouched fields stay, empty name is an error
        let mut s = server();
        apply(&mut s, &json!({"port": 4000}), false).unwrap();
        assert_eq!((s.name.as_str(), s.host.as_str(), s.port), ("Box", "10.0.0.5", 4000));
        assert!(apply(&mut s, &json!({"name": " "}), false).unwrap_err().contains("name"));
    }

    #[test]
    fn password_rules() {
        assert_eq!(pw_change(&json!({"password": "s3cret"})).unwrap(), PwChange::Set("s3cret".into()));
        assert_eq!(pw_change(&json!({})).unwrap(), PwChange::Keep);
        assert_eq!(pw_change(&json!({"name": "x"})).unwrap(), PwChange::Keep);
        assert_eq!(pw_change(&json!({"password": null})).unwrap(), PwChange::Keep);
        assert_eq!(pw_change(&json!({"password": ""})).unwrap(), PwChange::Clear);
        assert_eq!(pw_change(&json!({"hasPassword": false})).unwrap(), PwChange::Keep);
        assert_eq!(pw_change(&json!({"hasPassword": true, "password": ""})).unwrap(), PwChange::Clear);
        assert!(pw_change(&json!({"password": 5})).is_err());
        assert!(pw_change(&json!({"password": "p".repeat(257)})).is_err());
    }

    #[test]
    fn view_hides_blob() {
        let mut s = server();
        s.pw_blob = Some(BLOB.to_ascii_lowercase());
        let stored = serde_json::to_string(&s).unwrap();
        assert!(stored.contains("\"pwBlob\""));
        let v = serde_json::to_value(RdpView::from(s.clone())).unwrap();
        let text = v.to_string();
        assert!(!text.contains("pwBlob") && !text.to_ascii_lowercase().contains(&BLOB.to_ascii_lowercase()));
        assert_eq!(v["hasPassword"], json!(true));
        assert_eq!(v["port"], json!(3390));
        assert!(v.get("lastOpen").is_none());
        s.pw_blob = None;
        s.last_open = Some("2026-11-28 10:00".into());
        let v = serde_json::to_value(RdpView::from(s)).unwrap();
        assert_eq!((v["hasPassword"].clone(), v["lastOpen"].clone()), (json!(false), json!("2026-11-28 10:00")));
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 9);
    }

    #[test]
    fn temp_files() {
        assert!(is_tmp_for("ab12cd34-1764300000000.rdp", Some("ab12cd34")));
        assert!(!is_tmp_for("ab12cd34-1764300000000.rdp", Some("ab12cd3")));
        assert!(!is_tmp_for("ab12cd34-x.rdp", None) && !is_tmp_for("ab12cd34-1.txt", None));
        let dir = std::env::temp_dir().join(format!("gk-rdp-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        for n in [tmp_name("aa11bb22", 1), tmp_name("aa11bb22", 2), tmp_name("cc33dd44", 3), "keep.txt".into()] {
            fs::write(dir.join(n), "x").unwrap();
        }
        sweep_tmp(&dir, Some("aa11bb22"));
        let left = |d: &Path| { let mut v: Vec<String> = fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v };
        assert_eq!(left(&dir), vec!["cc33dd44-3.rdp".to_string(), "keep.txt".into()]);
        sweep_tmp(&dir, None);
        assert_eq!(left(&dir), vec!["keep.txt".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tcp_reachability() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(tcp_check("127.0.0.1", port, CHECK_TIMEOUT).is_ok());
        drop(l);
        assert!(tcp_check("127.0.0.1", port, CHECK_TIMEOUT).is_err());
        assert_eq!(tcp_check("no-such-host.invalid", 3389, CHECK_TIMEOUT).unwrap_err(), "could not resolve host");
    }

    #[test]
    fn dpapi_roundtrip() {
        const UNPROTECT: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$h = [Console]::In.ReadToEnd().Trim()
$b = New-Object byte[] ($h.Length / 2)
for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($h.Substring($i * 2, 2), 16) }
$u = [Security.Cryptography.ProtectedData]::Unprotect($b, $null, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[BitConverter]::ToString($u).Replace('-', '')"#;
        let pw = "pä$$ wörd'\"`;";
        let blob = protect(pw).unwrap();
        assert!(norm_blob(&blob).as_deref() == Some(blob.as_str()) && !blob.contains(&hex::encode(pw)));
        #[cfg(windows)]
        {
        let utf16 = hex::decode(run_ps_stdin(UNPROTECT, &blob).unwrap()).unwrap();
        let expect: Vec<u8> = pw.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(utf16, expect);
        }
        #[cfg(not(windows))]
        assert_eq!(hex::decode(&blob).unwrap().len(), 16);
    }
}
