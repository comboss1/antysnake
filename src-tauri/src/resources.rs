//! Resource caps (RAM / CPU per profile process tree, enforced by lowering process priority)
//! and Chromium network throttling.
use crate::engines::CREATE_NO_WINDOW;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub const TICK: Duration = Duration::from_secs(5);
pub const DEVTOOLS_WAIT: Duration = Duration::from_secs(6);

/// Profile override wins; otherwise the global setting. 0 (or less) means off.
pub fn effective(profile_val: i64, global: i64) -> i64 {
    if profile_val > 0 { profile_val } else { global.max(0) }
}

/// CPU % of the whole machine for a process tree between two samples (pid -> CPU seconds).
/// Pids that are new in `cur` count fully (they started within the interval); exited pids drop out.
pub fn cpu_pct(prev: &HashMap<u32, f64>, cur: &HashMap<u32, f64>, elapsed_s: f64, cores: usize) -> f64 {
    if elapsed_s <= 0.0 || cores == 0 { return 0.0; }
    let used: f64 = cur.iter().map(|(pid, c)| (c - prev.get(pid).copied().unwrap_or(0.0)).max(0.0)).sum();
    used / (elapsed_s * cores as f64) * 100.0
}

/// One process of a profile tree.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcSample { pub pid: u32, pub ws_bytes: u64, pub cpu_s: f64 }

/// Lines "<index> <pid> <workingSetBytes> <cpu 100ns ticks>" from the snapshot script.
pub fn parse_snapshot(text: &str, n: usize) -> Vec<Vec<ProcSample>> {
    let mut out = vec![Vec::new(); n];
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 4 { continue; }
        let (Ok(i), Ok(pid), Ok(ws), Ok(t)) = (f[0].parse::<usize>(), f[1].parse::<u32>(), f[2].parse::<u64>(), f[3].parse::<u64>()) else { continue };
        if i < n && !out[i].iter().any(|s: &ProcSample| s.pid == pid) {
            out[i].push(ProcSample { pid, ws_bytes: ws, cpu_s: t as f64 / 1e7 });
        }
    }
    out
}

/// Process trees for several profiles in one windowless PowerShell run. Roots are processes named
/// `names[i]` whose command line contains `dirs[i]`; descendants are added via ParentProcessId.
/// Static script; values via env ('|' cannot occur in Windows paths or file names).
#[cfg(windows)]
pub fn snapshot(targets: &[(String, String)]) -> Vec<Vec<ProcSample>> {
    if targets.is_empty() { return Vec::new(); }
    let ps = r#"$ErrorActionPreference='SilentlyContinue'
$names = $env:AS_NAMES -split '\|'; $dirs = $env:AS_DIRS -split '\|'
$all = @(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine,WorkingSetSize,KernelModeTime,UserModeTime)
$kids = @{}
foreach ($p in $all) { $k = [int]$p.ParentProcessId; if (-not $kids.ContainsKey($k)) { $kids[$k] = New-Object System.Collections.ArrayList }; [void]$kids[$k].Add($p) }
for ($i = 0; $i -lt $dirs.Count; $i++) {
  $d = $dirs[$i]; $n = $names[$i]; if (-not $d -or -not $n) { continue }
  $q = New-Object System.Collections.Queue; $seen = @{}
  foreach ($p in $all) { if ($p.Name -eq $n -and $p.CommandLine -and $p.CommandLine.IndexOf($d, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $q.Enqueue($p) } }
  while ($q.Count -gt 0) {
    $p = $q.Dequeue(); $id = [int]$p.ProcessId
    if ($seen.ContainsKey($id)) { continue }; $seen[$id] = 1
    "$i $id $([uint64]$p.WorkingSetSize) $([uint64]$p.KernelModeTime + [uint64]$p.UserModeTime)"
    if ($kids.ContainsKey($id)) { foreach ($c in $kids[$id]) { $q.Enqueue($c) } }
  }
}"#;
    let names = targets.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join("|");
    let dirs = targets.iter().map(|t| t.1.as_str()).collect::<Vec<_>>().join("|");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .env("AS_NAMES", names)
        .env("AS_DIRS", dirs)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => parse_snapshot(&String::from_utf8_lossy(&o.stdout), targets.len()),
        Err(_) => vec![Vec::new(); targets.len()],
    }
}

/// Unix: build the same trees from /proc (RSS pages and utime+stime at 100 Hz).
#[cfg(not(windows))]
pub fn snapshot(targets: &[(String, String)]) -> Vec<Vec<ProcSample>> {
    use std::fs;
    let mut out = vec![Vec::new(); targets.len()];
    if targets.is_empty() { return out; }
    let mut ppid: HashMap<u32, u32> = HashMap::new();
    let mut stat: HashMap<u32, ProcSample> = HashMap::new();
    let mut cmd: HashMap<u32, String> = HashMap::new();
    let entries = match fs::read_dir("/proc") { Ok(e) => e, Err(_) => return out };
    for entry in entries.flatten() {
        let pid = match entry.file_name().to_string_lossy().parse::<u32>() { Ok(p) => p, Err(_) => continue };
        let dir = entry.path();
        let raw = match fs::read(dir.join("cmdline")) { Ok(b) if !b.is_empty() => b, _ => continue };
        let text = String::from_utf8_lossy(&raw).replace('\0', " ");
        let statm = fs::read_to_string(dir.join("statm")).ok().and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok())).unwrap_or(0);
        let stats = match fs::read_to_string(dir.join("stat")) { Ok(s) => s, Err(_) => continue };
        let close = match stats.rfind(')') { Some(i) => i, None => continue };
        let f: Vec<&str> = stats[close + 1..].split_whitespace().collect();
        if f.len() < 13 { continue; }
        let ticks = f[11].parse::<f64>().unwrap_or(0.0) + f[12].parse::<f64>().unwrap_or(0.0);
        ppid.insert(pid, f[1].parse::<u32>().unwrap_or(0));
        stat.insert(pid, ProcSample { pid, ws_bytes: statm * 4096, cpu_s: ticks / 100.0 });
        cmd.insert(pid, text);
    }
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, parent) in &ppid { kids.entry(*parent).or_default().push(*pid); }
    for (idx, (name, dir)) in targets.iter().enumerate() {
        let want = name.trim_end_matches(".exe").to_ascii_lowercase();
        let mut queue: Vec<u32> = cmd.iter().filter_map(|(pid, line)| {
            if !line.contains(dir.as_str()) { return None; }
            let first = line.split_whitespace().next().unwrap_or("");
            let base = Path::new(first).file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            (base.contains(&want)).then_some(*pid)
        }).collect();
        let mut seen: HashSet<u32> = HashSet::new();
        while let Some(pid) = queue.pop() {
            if !seen.insert(pid) { continue; }
            if let Some(s) = stat.get(&pid) { out[idx].push(s.clone()); }
            if let Some(children) = kids.get(&pid) { queue.extend(children.iter().copied()); }
        }
    }
    out
}

/// Per-profile monitor state: last CPU sample, pids currently lowered to BelowNormal, and which
/// caps have already been reported this run (the notification is one-shot per metric).
#[derive(Default, Debug)]
pub struct Track {
    pub last: Option<(Instant, HashMap<u32, f64>)>,
    pub lowered: HashSet<u32>,
    pub ram_noted: bool,
    pub cpu_noted: bool,
}

/// Outcome of one tick for one profile: under every cap, or over one (RAM is checked first).
#[derive(Debug, PartialEq)]
pub enum Verdict { Ok, Throttle { metric: &'static str, value: f64, cap: i64 } }

/// `cpu` is None on the first sample (no delta yet), which never counts as over the cap.
pub fn judge(ram_mb: f64, cpu: Option<f64>, ram_cap: i64, cpu_cap: i64) -> Verdict {
    if ram_cap > 0 && ram_mb > ram_cap as f64 { return Verdict::Throttle { metric: "RAM", value: ram_mb, cap: ram_cap }; }
    match cpu {
        Some(c) if cpu_cap > 0 && c > cpu_cap as f64 => Verdict::Throttle { metric: "CPU", value: c, cap: cpu_cap },
        _ => Verdict::Ok,
    }
}

/// Priority changes for one tick. `notify` is set the first time a metric goes over its cap.
#[derive(Debug, Default, PartialEq)]
pub struct Step { pub lower: Vec<u32>, pub restore: Vec<u32>, pub notify: bool }

/// Over a cap: lower every pid of the tree not lowered yet (new tabs spawn at Normal). Back
/// under: restore the lowered pids that are still alive. Exited pids are forgotten.
pub fn step(t: &mut Track, v: &Verdict, pids: &[u32]) -> Step {
    let mut out = Step::default();
    match v {
        Verdict::Throttle { metric, .. } => {
            out.lower = pids.iter().copied().filter(|p| !t.lowered.contains(p)).collect();
            out.lower.sort_unstable();
            t.lowered = pids.iter().copied().collect();
            let noted = if *metric == "RAM" { &mut t.ram_noted } else { &mut t.cpu_noted };
            out.notify = !*noted;
            *noted = true;
        }
        Verdict::Ok => {
            out.restore = pids.iter().copied().filter(|p| t.lowered.contains(p)).collect();
            out.restore.sort_unstable();
            t.lowered.clear();
        }
    }
    out
}

/// Set BelowNormal on `lower` and Normal on `restore` in one windowless PowerShell run.
/// Static script; pid lists via env (comma separated). Best effort: exited pids are skipped.
#[cfg(windows)]
pub fn set_priority(lower: &[u32], restore: &[u32]) {
    if lower.is_empty() && restore.is_empty() { return; }
    let ps = r#"$ErrorActionPreference='SilentlyContinue'
foreach ($pair in @(@($env:AS_LOWER, 'BelowNormal'), @($env:AS_NORMAL, 'Normal'))) {
  foreach ($id in ($pair[0] -split ',')) {
    if ($id -match '^\d+$') { $p = Get-Process -Id ([int]$id); if ($p) { $p.PriorityClass = $pair[1] } }
  }
}"#;
    let join = |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .env("AS_LOWER", join(lower))
        .env("AS_NORMAL", join(restore))
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

/// Unix: renice down = +10, restore = 0 (own children, best effort).
#[cfg(not(windows))]
pub fn set_priority(lower: &[u32], restore: &[u32]) {
    for pid in lower {
        let _ = Command::new("renice").args(["-n", "10", "-p", &pid.to_string()]).output();
    }
    for pid in restore {
        let _ = Command::new("renice").args(["-n", "0", "-p", &pid.to_string()]).output();
    }
}

pub fn cores() -> usize { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) }

/* ---------------- Chromium network throttle (DevTools protocol) ---------------- */

/// `DevToolsActivePort`: first line the port, second line the browser target path.
pub fn parse_devtools_port(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines().map(str::trim);
    let port = lines.next()?.parse::<u16>().ok().filter(|p| *p > 0)?;
    let path = lines.next().unwrap_or("").to_string();
    Some((port, path))
}

/// Bytes per second for a kbit/s limit (CDP throughput unit).
pub fn kbps_to_bytes(kbps: i64) -> f64 { (kbps.max(0) * 1024 / 8) as f64 }

pub fn throttle_params(kbps: i64) -> Value {
    let b = kbps_to_bytes(kbps);
    json!({"offline": false, "latency": 0, "downloadThroughput": b, "uploadThroughput": b})
}

/// First `page` target's websocket URL from /json/list (must stay on loopback).
pub fn first_page_ws(list: &Value) -> Option<String> {
    list.as_array()?.iter()
        .filter(|t| t.get("type").and_then(|v| v.as_str()) == Some("page"))
        .filter_map(|t| t.get("webSocketDebuggerUrl").and_then(|v| v.as_str()))
        .find(|u| u.starts_with("ws://127.0.0.1:") || u.starts_with("ws://localhost:"))
        .map(|s| s.to_string())
}

pub type DevtoolsSocket = tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<std::net::TcpStream>>;

/// Waits for DevToolsActivePort (≤ 6 s), attaches to the first page target and applies the limit.
/// Keep the returned socket open (see `hold`): the emulation ends when it closes.
pub fn throttle_attach(profile_dir: &Path, kbps: i64) -> Result<DevtoolsSocket, String> {
    let port_file = profile_dir.join("DevToolsActivePort");
    let deadline = Instant::now() + DEVTOOLS_WAIT;
    let port = loop {
        if let Some((p, _)) = std::fs::read_to_string(&port_file).ok().as_deref().and_then(parse_devtools_port) { break p; }
        if Instant::now() > deadline { return Err("DevToolsActivePort did not appear within 6 s".into()); }
        std::thread::sleep(Duration::from_millis(250));
    };
    let client = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
    let mut ws_url = None;
    for _ in 0..12 {
        if let Ok(list) = client.get(format!("http://127.0.0.1:{port}/json/list")).send().and_then(|r| r.json::<Value>()) {
            ws_url = first_page_ws(&list);
            if ws_url.is_some() { break; }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let ws_url = ws_url.ok_or("no page target on the DevTools port")?;
    let (mut sock, _) = tungstenite::connect(ws_url.as_str()).map_err(|e| format!("devtools connect: {e}"))?;
    let send = |sock: &mut tungstenite::WebSocket<_>, v: Value| sock.send(tungstenite::Message::text(v.to_string())).map_err(|e| format!("devtools send: {e}"));
    send(&mut sock, json!({"id": 1, "method": "Network.enable"}))?;
    send(&mut sock, json!({"id": 2, "method": "Network.emulateNetworkConditions", "params": throttle_params(kbps)}))?;
    Ok(sock)
}

/// Blocks until the browser closes the DevTools session (or the process exits).
pub fn hold(mut sock: DevtoolsSocket) {
    loop {
        match sock.read() {
            Ok(tungstenite::Message::Close(_)) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_resolution() {
        assert_eq!(effective(2048, 4096), 2048);
        assert_eq!(effective(0, 4096), 4096);
        assert_eq!(effective(0, 0), 0);
        assert_eq!(effective(-1, 0), 0);
        assert_eq!(effective(0, -3), 0);
        assert_eq!(effective(50, 0), 50);
    }

    #[test]
    fn cpu_math() {
        let prev: HashMap<u32, f64> = [(1, 10.0), (2, 4.0), (9, 100.0)].into();
        let cur: HashMap<u32, f64> = [(1, 15.0), (2, 4.0), (3, 5.0)].into();
        // (5 + 0 + 5 new) s over 5 s on 4 cores = 50 %
        assert!((cpu_pct(&prev, &cur, 5.0, 4) - 50.0).abs() < 1e-9);
        assert_eq!(cpu_pct(&prev, &cur, 0.0, 4), 0.0);
        assert_eq!(cpu_pct(&prev, &cur, 5.0, 0), 0.0);
        // counter going backwards (pid reuse) never yields negative usage
        let back: HashMap<u32, f64> = [(1, 1.0)].into();
        assert_eq!(cpu_pct(&prev, &back, 5.0, 2), 0.0);
    }

    #[test]
    fn judge_throttles_never_kills() {
        assert_eq!(judge(3000.0, None, 2048, 50), Verdict::Throttle { metric: "RAM", value: 3000.0, cap: 2048 });
        assert_eq!(judge(100.0, None, 2048, 50), Verdict::Ok); // first sample: no CPU delta yet
        assert_eq!(judge(100.0, Some(95.0), 2048, 50), Verdict::Throttle { metric: "CPU", value: 95.0, cap: 50 });
        assert_eq!(judge(3000.0, Some(95.0), 2048, 50), Verdict::Throttle { metric: "RAM", value: 3000.0, cap: 2048 });
        assert_eq!(judge(100.0, Some(10.0), 2048, 50), Verdict::Ok);
        assert_eq!(judge(9999.0, Some(100.0), 0, 0), Verdict::Ok);
    }

    #[test]
    fn step_lowers_restores_and_notifies_once() {
        let mut t = Track::default();
        let ram = Verdict::Throttle { metric: "RAM", value: 3000.0, cap: 2048 };
        let cpu = Verdict::Throttle { metric: "CPU", value: 90.0, cap: 50 };
        assert_eq!(step(&mut t, &ram, &[2, 1]), Step { lower: vec![1, 2], restore: vec![], notify: true });
        // still over: only the new pid is lowered, no repeat notification
        assert_eq!(step(&mut t, &ram, &[1, 2, 3]), Step { lower: vec![3], restore: vec![], notify: false });
        // back under: restore the live lowered pids (2 exited)
        assert_eq!(step(&mut t, &Verdict::Ok, &[1, 3, 4]), Step { lower: vec![], restore: vec![1, 3], notify: false });
        assert!(t.lowered.is_empty());
        assert_eq!(step(&mut t, &Verdict::Ok, &[1, 3, 4]), Step::default());
        // RAM again: lowered again, still one-shot; CPU has its own first notification
        assert_eq!(step(&mut t, &ram, &[1]), Step { lower: vec![1], restore: vec![], notify: false });
        assert_eq!(step(&mut t, &cpu, &[1, 5]), Step { lower: vec![5], restore: vec![], notify: true });
        assert_eq!(step(&mut t, &cpu, &[1, 5]).notify, false);
    }

    #[test]
    fn snapshot_parse() {
        let s = parse_snapshot("0 100 1048576 50000000\n0 101 2097152 10000000\n1 7 5 5\njunk\n0 100 1 1\n5 1 1 1\n", 2);
        assert_eq!(s[0].len(), 2);
        assert_eq!(s[0][0], ProcSample { pid: 100, ws_bytes: 1048576, cpu_s: 5.0 });
        assert_eq!(s[1].len(), 1);
    }

    #[test]
    fn devtools_port_file() {
        assert_eq!(parse_devtools_port("53211\n/devtools/browser/abc-123\n"), Some((53211, "/devtools/browser/abc-123".into())));
        assert_eq!(parse_devtools_port("53211\r\n/devtools/browser/x\r\n"), Some((53211, "/devtools/browser/x".into())));
        assert_eq!(parse_devtools_port("53211"), Some((53211, String::new())));
        assert_eq!(parse_devtools_port(""), None);
        assert_eq!(parse_devtools_port("0\n/x"), None);
        assert_eq!(parse_devtools_port("abc\n/x"), None);
        assert_eq!(parse_devtools_port("70000\n/x"), None);
    }

    #[test]
    fn devtools_targets() {
        let list = json!([
            {"type": "service_worker", "webSocketDebuggerUrl": "ws://127.0.0.1:1/devtools/sw"},
            {"type": "page", "webSocketDebuggerUrl": "ws://evil.example:1/devtools/page/1"},
            {"type": "page", "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/2"},
        ]);
        assert_eq!(first_page_ws(&list).as_deref(), Some("ws://127.0.0.1:9222/devtools/page/2"));
        assert_eq!(first_page_ws(&json!({})), None);
        assert_eq!(kbps_to_bytes(1024), 131072.0);
        assert_eq!(throttle_params(8)["downloadThroughput"], 1024.0);
    }
}
