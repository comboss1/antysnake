//! Profile import from Dolphin / Octo / generic JSON or CSV exports. Pure: parsing, mapping,
//! validation and proxy / folder dedupe planning. commands.rs commits a plan under the store lock.
use crate::model::{Folder, Proxy};
use crate::validate::{lib_url, main_website_ok, proxy_type_ok, site_from_url, trim_name};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const SOURCES: [&str; 3] = ["dolphin", "octo", "generic"];
pub const MAX_ROWS: usize = 500;
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ERRORS: usize = 60;

/// Decode file bytes: UTF-8 (BOM stripped) or UTF-16 LE/BE with BOM.
pub fn decode(bytes: &[u8]) -> Result<String, String> {
    let utf16 = |be: bool| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2)
            .map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&units).map_err(|_| "file is not valid UTF-16".to_string())
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).map_err(|_| "file is not valid UTF-8".into()),
        _ => String::from_utf8(bytes.to_vec()).map_err(|_| "file is not valid UTF-8".into()),
    }
}

/* ---------------- CSV ---------------- */

/// Delimiter of the header line: the most frequent of `;`, `,`, tab outside quotes (ties → `,`).
pub fn detect_delim(text: &str) -> char {
    let mut counts = [(',', 0usize), (';', 0), ('\t', 0)];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' | '\r' if !quoted => break,
            _ if !quoted => { if let Some(x) = counts.iter_mut().find(|x| x.0 == c) { x.1 += 1; } }
            _ => {}
        }
    }
    counts.iter().fold((',', 0), |best, x| if x.1 > best.1 { *x } else { best }).0
}

/// RFC 4180-style records: quoted fields, `""` escapes, embedded delimiters / newlines,
/// CRLF / LF / CR line ends. Blank lines are dropped.
pub fn parse_csv(text: &str, delim: char) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut was_quoted = false;
    let mut chars = text.chars().peekable();
    let end_row = |row: &mut Vec<String>, rows: &mut Vec<Vec<String>>| {
        let r = std::mem::take(row);
        if !(r.len() == 1 && r[0].trim().is_empty()) { rows.push(r); }
    };
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') { chars.next(); field.push('"'); } else { quoted = false; }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.trim().is_empty() && !was_quoted => { field.clear(); quoted = true; was_quoted = true; }
            c if c == delim => { row.push(std::mem::take(&mut field)); was_quoted = false; }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') { chars.next(); }
                row.push(std::mem::take(&mut field));
                was_quoted = false;
                end_row(&mut row, &mut rows);
            }
            _ => field.push(c),
        }
    }
    if quoted { return Err("CSV: unterminated quoted field".into()); }
    if !field.is_empty() || !row.is_empty() || was_quoted {
        row.push(field);
        end_row(&mut row, &mut rows);
    }
    Ok(rows)
}

/// Header key normal form: lowercase ASCII letters and digits only ("Proxy_Host" → "proxyhost").
pub fn norm_key(k: &str) -> String {
    k.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

fn norm_obj(o: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in o { out.entry(norm_key(k)).or_insert_with(|| v.clone()); }
    // Octo / others nest fingerprint data; outer keys win.
    for nest in ["fingerprint", "fp"] {
        if let Some(Value::Object(inner)) = o.iter().find(|(k, _)| norm_key(k) == nest).map(|(_, v)| v) {
            for (k, v) in inner { out.entry(norm_key(k)).or_insert_with(|| v.clone()); }
        }
    }
    out
}

/// Records (label, normalized object) from JSON or CSV text; rows past MAX_ROWS are counted, not parsed.
/// (label like "row 3" / "item 3", parsed record or its error)
pub type Record = (String, Result<Map<String, Value>, String>);
pub type Validator<'a> = &'a dyn Fn(&Map<String, Value>) -> Result<(), String>;

pub fn records(text: &str) -> Result<(Vec<Record>, usize), String> {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.is_empty() { return Err("file is empty".into()); }
    if t.starts_with('[') || t.starts_with('{') {
        let v: Value = serde_json::from_str(t).map_err(|e| format!("JSON: {e}"))?;
        let list: Vec<Value> = match v {
            Value::Array(a) => a,
            Value::Object(o) => {
                let inner = ["profiles", "data", "items", "browserProfiles", "browser_profiles"]
                    .iter().find_map(|k| o.get(*k).and_then(|x| x.as_array()).cloned());
                match inner { Some(a) => a, None => vec![Value::Object(o)] }
            }
            _ => return Err("JSON must be an array of profiles or {\"profiles\": [...]}".into()),
        };
        let extra = list.len().saturating_sub(MAX_ROWS);
        let recs = list.into_iter().take(MAX_ROWS).enumerate().map(|(i, v)| {
            let label = format!("item {}", i + 1);
            match v { Value::Object(o) => (label, Ok(norm_obj(&o))), _ => (label, Err("not an object".into())) }
        }).collect();
        return Ok((recs, extra));
    }
    let rows = parse_csv(t, detect_delim(t))?;
    let mut it = rows.into_iter();
    let header: Vec<String> = it.next().ok_or("CSV has no header")?.iter().map(|h| norm_key(h)).collect();
    if header.iter().all(|h| h.is_empty()) { return Err("CSV header is empty".into()); }
    let body: Vec<Vec<String>> = it.collect();
    let extra = body.len().saturating_sub(MAX_ROWS);
    let recs = body.into_iter().take(MAX_ROWS).enumerate().map(|(i, r)| {
        let label = format!("row {}", i + 1);
        if r.len() > header.len() && r[header.len()..].iter().any(|x| !x.trim().is_empty()) {
            return (label, Err(format!("{} fields but the header has {}", r.len(), header.len())));
        }
        let mut m = Map::new();
        for (k, v) in header.iter().zip(r) {
            if !k.is_empty() { m.entry(k.clone()).or_insert(Value::String(v)); }
        }
        (label, Ok(m))
    }).collect();
    Ok((recs, extra))
}

/* ---------------- mapping ---------------- */

/// Text of a loosely typed value: strings, numbers, string arrays (joined) and
/// Dolphin / Octo `{value|content|data|resolution}` wrappers.
fn text(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.iter().filter_map(text).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(","),
        Value::Object(o) => return ["value", "content", "data", "resolution", "text", "name"].iter().find_map(|k| o.get(*k).and_then(text)),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}
fn first_text(v: &Value) -> Option<String> {
    match v { Value::Array(a) => a.iter().find_map(first_text), _ => text(v) }
}
fn pick(r: &Map<String, Value>, keys: &[&str]) -> Option<String> { keys.iter().find_map(|k| r.get(*k).and_then(text)) }

#[derive(Debug, Clone, PartialEq)]
pub struct ProxySpec { pub r#type: String, pub host: String, pub port: u16, pub login: String, pub password: String }
impl ProxySpec {
    pub fn key(&self) -> String { format!("{}:{}:{}", self.host.to_ascii_lowercase(), self.port, self.login) }
}
pub fn proxy_key(p: &Proxy) -> String { format!("{}:{}:{}", p.host.trim().to_ascii_lowercase(), p.port, p.login) }

pub(crate) fn host_ok(h: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\[[0-9A-Fa-f:.]+\]|[A-Za-z0-9]([A-Za-z0-9._-]{0,253}))$").unwrap()).is_match(h)
}

fn proxy_type(t: &str) -> Result<String, String> {
    let t = t.trim().to_ascii_lowercase();
    let t = match t.as_str() { "" => "http".to_string(), "socks" => "socks5".into(), "https" => "http".into(), _ => t };
    if !proxy_type_ok(&t) { return Err(format!("unsupported proxy type “{t}”")); }
    Ok(t)
}

fn proxy_build(t: &str, host: &str, port: &str, login: &str, password: &str) -> Result<ProxySpec, String> {
    let host = host.trim();
    if !host_ok(host) { return Err(format!("proxy host “{}” is not valid", host.chars().take(60).collect::<String>())); }
    let port = port.trim().parse::<u16>().ok().filter(|p| *p > 0).ok_or("proxy port must be 1-65535")?;
    if login.chars().count() > 255 || password.chars().count() > 255 || login.chars().chain(password.chars()).any(|c| c.is_control()) {
        return Err("proxy login/password is not valid".into());
    }
    Ok(ProxySpec { r#type: proxy_type(t)?, host: host.to_string(), port, login: login.to_string(), password: password.to_string() })
}

/// `type://user:pass@host:port`, `user:pass@host:port`, `host:port`, `host:port:user:pass`.
pub fn parse_proxy_str(s: &str) -> Result<ProxySpec, String> {
    let s = s.trim();
    let (t, rest) = match s.split_once("://") { Some((t, r)) => (t, r), None => ("http", s) };
    let rest = rest.trim_end_matches('/');
    if let Some((cred, hp)) = rest.rsplit_once('@') {
        let (host, port) = hp.rsplit_once(':').ok_or("proxy needs host:port")?;
        let (login, pass) = cred.split_once(':').unwrap_or((cred, ""));
        return proxy_build(t, host, port, login, pass);
    }
    let parts: Vec<&str> = rest.split(':').collect();
    match parts.len() {
        2 => proxy_build(t, parts[0], parts[1], "", ""),
        4 => proxy_build(t, parts[0], parts[1], parts[2], parts[3]),
        _ => Err("proxy must look like type://user:pass@host:port".into()),
    }
}

fn proxy_of(r: &Map<String, Value>) -> Result<Option<ProxySpec>, String> {
    match r.get("proxy") {
        Some(Value::Object(o)) => {
            let o = norm_obj(o);
            let g = |keys: &[&str]| pick(&o, keys).unwrap_or_default();
            let host = g(&["host", "ip", "server", "address"]);
            if host.is_empty() { return Ok(None); }
            return proxy_build(&g(&["type", "protocol", "scheme"]), &host, &g(&["port"]),
                               &g(&["login", "username", "user"]), &g(&["password", "pass"])).map(Some);
        }
        Some(v) => if let Some(s) = text(v) {
            if !matches!(s.to_ascii_lowercase().as_str(), "none" | "direct" | "no" | "-") { return parse_proxy_str(&s).map(Some); }
        },
        None => {}
    }
    let host = pick(r, &["proxyhost", "proxyip", "proxyserver"]).unwrap_or_default();
    if host.is_empty() { return Ok(None); }
    let g = |keys: &[&str]| pick(r, keys).unwrap_or_default();
    proxy_build(&g(&["proxytype", "proxyprotocol"]), &host, &g(&["proxyport"]),
                &g(&["proxyuser", "proxylogin", "proxyusername"]), &g(&["proxypass", "proxypassword"])).map(Some)
}

fn platform_of(s: &str) -> Result<&'static str, String> {
    let l = s.trim().to_ascii_lowercase();
    if l.starts_with("win") { Ok("windows") }
    else if l.starts_with("mac") || l.contains("os x") || l == "osx" || l == "darwin" { Ok("macos") }
    else if l.starts_with("lin") || l == "ubuntu" { Ok("linux") }
    else { Err(format!("unsupported platform “{}”", s.chars().take(30).collect::<String>())) }
}

/// Engine from the user agent family: Firefox → firefox, Chrome/Chromium → chrome, else mullvad.
pub fn engine_from_ua(ua: &str) -> &'static str {
    if ua.contains("Firefox/") { "firefox" } else if ua.contains("Chrome/") || ua.contains("Chromium/") { "chrome" } else { "mullvad" }
}

fn homepage_of(s: &str) -> Result<String, String> {
    let s = s.trim();
    let u = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    lib_url("homepages", &u).map_err(|_| format!("homepage “{}” is not an http(s) URL", s.chars().take(60).collect::<String>()))
}

pub(crate) fn timezone_ok(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Za-z]{1,32}(/[A-Za-z0-9_+\-]{1,32}){0,2}$").unwrap()).is_match(s)
}
pub(crate) fn language_ok(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Za-z]{2,3}(-[A-Za-z0-9]{1,8})*([ ]*,[ ]*[A-Za-z]{2,3}(-[A-Za-z0-9]{1,8})*(;q=[0-9.]{1,5})?)*$").unwrap())
        .is_match(s) && s.len() <= 100
}

fn screen_of(r: &Map<String, Value>) -> Result<Option<(i64, i64)>, String> {
    let parse = |s: &str| s.trim().parse::<i64>().ok().filter(|n| (320..=10000).contains(n));
    if let Some(s) = pick(r, &["screen", "resolution", "screenresolution"]) {
        if matches!(s.to_ascii_lowercase().as_str(), "real" | "auto" | "random") { return Ok(None); }
        let parts: Vec<&str> = s.split(['x', 'X', '×', '*', ',']).collect();
        if parts.len() == 2 {
            if let (Some(w), Some(h)) = (parse(parts[0]), parse(parts[1])) { return Ok(Some((w, h))); }
        }
        return Err(format!("screen “{}” must look like 1920x1080", s.chars().take(30).collect::<String>()));
    }
    match (pick(r, &["screenwidth", "screenw", "width"]), pick(r, &["screenheight", "screenh", "height"])) {
        (None, None) => Ok(None),
        (Some(w), Some(h)) => match (parse(&w), parse(&h)) {
            (Some(w), Some(h)) => Ok(Some((w, h))),
            _ => Err("screen width/height must be numbers 320-10000".into()),
        },
        _ => Err("screen needs both width and height".into()),
    }
}

fn tags_of(source: &str, r: &Map<String, Value>) -> String {
    let raw = pick(r, &["tags", "tag", "labels"]).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    if source != "generic" { out.push(source.to_string()); }
    for t in raw.split([',', ';', '|']) {
        let t: String = t.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        if !t.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&t)) && out.len() < 20 { out.push(t); }
    }
    out.join(",")
}

/// One mapped row: a profile patch (keys as in apply_patch), its proxy and folder name.
#[derive(Debug, Clone)]
pub struct Mapped { pub patch: Map<String, Value>, pub proxy: Option<ProxySpec>, pub folder: String }

pub fn map_record(source: &str, label: &str, r: &Map<String, Value>) -> Result<Mapped, String> {
    let mut p = Map::new();
    let name = pick(r, &["name", "profilename", "title"]).unwrap_or_else(|| format!("{source} {label}"));
    p.insert("name".into(), trim_name(&name)?.into());
    p.insert("tags".into(), tags_of(source, r).into());
    if let Some(n) = pick(r, &["notes", "note", "description", "comment"]) {
        p.insert("notes".into(), n.chars().filter(|c| !c.is_control() || *c == '\n').take(400).collect::<String>().into());
    }
    let platform = match pick(r, &["platform", "os"]) { Some(s) => platform_of(&s)?, None => "windows" };
    p.insert("platform".into(), platform.into());
    let ua = pick(r, &["useragent", "ua"]).unwrap_or_default();
    if ua.chars().count() > 400 || ua.chars().any(|c| c.is_control()) { return Err("user agent is too long or has control characters".into()); }
    p.insert("engine".into(), engine_from_ua(&ua).into());
    if !ua.is_empty() { p.insert("userAgent".into(), ua.into()); }
    let home = match r.get("homepage").or_else(|| ["website", "url", "startpage", "startpages", "homepages", "startpageurl"].iter().find_map(|k| r.get(*k))) {
        Some(v) => first_text(v).map(|s| homepage_of(&s)).transpose()?,
        None => None,
    };
    let declared = pick(r, &["mainwebsite"]).map(|s| s.to_ascii_lowercase()).filter(|m| main_website_ok(m) && m != "none");
    let mw = declared.unwrap_or_else(|| home.as_deref().map(site_from_url).unwrap_or("none").to_string());
    p.insert("mainWebsite".into(), mw.into());
    if let Some(h) = home { p.insert("homepage".into(), h.into()); }
    if let Some(tz) = pick(r, &["timezone", "tz"]).filter(|t| !t.eq_ignore_ascii_case("auto")) {
        if !timezone_ok(&tz) { return Err(format!("timezone “{}” is not an IANA name", tz.chars().take(40).collect::<String>())); }
        p.insert("timezone".into(), tz.into());
    }
    if let Some(l) = pick(r, &["language", "lang", "locale", "languages"]).filter(|t| !t.eq_ignore_ascii_case("auto")) {
        if !language_ok(&l) { return Err(format!("language “{}” is not valid", l.chars().take(40).collect::<String>())); }
        p.insert("language".into(), l.into());
    }
    if let Some((w, h)) = screen_of(r)? {
        p.insert("screenW".into(), w.into());
        p.insert("screenH".into(), h.into());
    }
    let folder = match pick(r, &["folder", "foldername", "group", "groupname"]) { Some(f) => trim_name(&f)?, None => String::new() };
    Ok(Mapped { patch: p, proxy: proxy_of(r)?, folder })
}

/* ---------------- planning ---------------- */

#[derive(Debug, Clone, PartialEq)]
pub enum Ref { Existing(String), New(usize) }

#[derive(Debug, Clone)]
pub struct Planned { pub patch: Map<String, Value>, pub proxy: Option<Ref>, pub folder: Option<Ref> }

#[derive(Debug, Default)]
pub struct Plan {
    pub items: Vec<Planned>,
    pub new_proxies: Vec<ProxySpec>,
    pub new_folders: Vec<String>,
    pub proxies_reused: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

impl Plan {
    fn error(&mut self, e: String) {
        self.skipped += 1;
        if self.errors.len() < MAX_ERRORS { self.errors.push(e); }
    }
}

/// Parse + map + validate every record; proxies dedupe on host:port:login against `proxies` and
/// earlier rows, folders by case-insensitive name. `validate` runs the store's profile validation.
pub fn plan(source: &str, text: &str, proxies: &[Proxy], folders: &[Folder], validate: Validator) -> Result<Plan, String> {
    if !SOURCES.contains(&source) { return Err("source must be dolphin, octo or generic".into()); }
    let (recs, extra) = records(text)?;
    let mut plan = Plan::default();
    let mut proxy_ix: HashMap<String, Ref> = proxies.iter().map(|p| (proxy_key(p), Ref::Existing(p.id.clone()))).collect();
    let mut folder_ix: HashMap<String, Ref> = folders.iter().map(|f| (f.name.trim().to_lowercase(), Ref::Existing(f.id.clone()))).collect();
    for (label, rec) in recs {
        let mapped = rec.and_then(|r| map_record(source, &label, &r)).and_then(|m| validate(&m.patch).map(|_| m));
        let m = match mapped { Ok(m) => m, Err(e) => { plan.error(format!("{label}: {e}")); continue; } };
        let proxy = m.proxy.map(|spec| {
            let key = spec.key();
            if let Some(r) = proxy_ix.get(&key) {
                if matches!(r, Ref::Existing(_)) || plan.items.iter().any(|i| i.proxy.as_ref() == Some(r)) { plan.proxies_reused += 1; }
                return r.clone();
            }
            plan.new_proxies.push(spec);
            let r = Ref::New(plan.new_proxies.len() - 1);
            proxy_ix.insert(key, r.clone());
            r
        });
        let folder = (!m.folder.is_empty()).then(|| {
            folder_ix.entry(m.folder.to_lowercase()).or_insert_with(|| {
                plan.new_folders.push(m.folder.clone());
                Ref::New(plan.new_folders.len() - 1)
            }).clone()
        });
        plan.items.push(Planned { patch: m.patch, proxy, folder });
    }
    if extra > 0 {
        plan.skipped += extra;
        plan.errors.push(format!("only the first {MAX_ROWS} rows are imported; {extra} more skipped"));
    }
    if plan.skipped > plan.errors.len() && plan.errors.len() >= MAX_ERRORS {
        plan.errors.push("… more errors not shown".into());
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(_: &Map<String, Value>) -> Result<(), String> { Ok(()) }

    #[test]
    fn csv_quotes_and_delims() {
        assert_eq!(detect_delim("name;tags;proxy\n"), ';');
        assert_eq!(detect_delim("name,tags\n"), ',');
        assert_eq!(detect_delim("\"a;b;c\",x\n"), ',');
        assert_eq!(detect_delim("a\tb\tc;d\n"), '\t');
        let rows = parse_csv("a;b;c\r\n\"x;1\";\"he said \"\"hi\"\"\";\"multi\nline\"\r\n\r\nlast;;\n", ';').unwrap();
        assert_eq!(rows, vec![
            vec!["a", "b", "c"],
            vec!["x;1", "he said \"hi\"", "multi\nline"],
            vec!["last", "", ""],
        ]);
        let rows = parse_csv("a,b\n1,\"2\"", ',').unwrap();
        assert_eq!(rows[1], vec!["1", "2"]);
        assert!(parse_csv("a,\"b\n", ',').is_err());
        assert_eq!(parse_csv("a,b\rc,d", ',').unwrap().len(), 2);
    }

    #[test]
    fn proxy_strings() {
        let p = parse_proxy_str("socks5://us%er:p@ss:w@1.2.3.4:1080").unwrap();
        assert_eq!((p.r#type.as_str(), p.host.as_str(), p.port, p.login.as_str(), p.password.as_str()), ("socks5", "1.2.3.4", 1080, "us%er", "p@ss:w"));
        let p = parse_proxy_str("proxy.example.com:8080").unwrap();
        assert_eq!((p.r#type.as_str(), p.port, p.login.as_str()), ("http", 8080, ""));
        let p = parse_proxy_str("h.com:3128:u:pw").unwrap();
        assert_eq!((p.login.as_str(), p.password.as_str()), ("u", "pw"));
        assert_eq!(parse_proxy_str("https://h.com:443").unwrap().r#type, "http");
        assert!(parse_proxy_str("ssh://h.com:22").unwrap_err().contains("unsupported"));
        assert!(parse_proxy_str("h.com:0").is_err());
        assert!(parse_proxy_str("h.com:99999").is_err());
        assert!(parse_proxy_str("bad host:80").is_err());
        assert!(parse_proxy_str("justahost").is_err());
    }

    #[test]
    fn csv_mapping() {
        let csv = "Profile_Name;Tags;OS;User Agent;Proxy_Host;Proxy_Port;Proxy_User;Proxy_Pass;Website;Timezone;Language;Screen;Folder\n\
                   Acc 1;a, b;macOS;Mozilla/5.0 (Windows NT 10.0) Firefox/128.0;1.1.1.1;8000;u;p;www.binance.com/en;Europe/Berlin;de-DE,de;1366x768;Farm\n\
                   \"Acc; 2\";;win;Mozilla/5.0 AppleWebKit Chrome/131.0 Safari/537.36;1.1.1.1;8000;u;other;https://crypto.com;;;;farm\n";
        let plan = plan("octo", csv, &[], &[], &ok).unwrap();
        assert_eq!(plan.errors, Vec::<String>::new());
        assert_eq!(plan.items.len(), 2);
        let a = &plan.items[0].patch;
        assert_eq!(a["name"], "Acc 1");
        assert_eq!(a["tags"], "octo,a,b");
        assert_eq!(a["platform"], "macos");
        assert_eq!(a["engine"], "firefox");
        assert_eq!(a["homepage"], "https://www.binance.com/en");
        assert_eq!(a["mainWebsite"], "binance");
        assert_eq!(a["timezone"], "Europe/Berlin");
        assert_eq!((a["screenW"].as_i64(), a["screenH"].as_i64()), (Some(1366), Some(768)));
        let b = &plan.items[1].patch;
        assert_eq!(b["name"], "Acc; 2");
        assert_eq!(b["engine"], "chrome");
        assert_eq!(b["mainWebsite"], "crypto");
        // same host:port:login → one proxy, reused by row 2; same folder name (case-insensitive)
        assert_eq!(plan.new_proxies.len(), 1);
        assert_eq!(plan.items[0].proxy, Some(Ref::New(0)));
        assert_eq!(plan.items[1].proxy, Some(Ref::New(0)));
        assert_eq!(plan.proxies_reused, 1);
        assert_eq!(plan.new_folders, vec!["Farm"]);
        assert_eq!(plan.items[1].folder, Some(Ref::New(0)));
    }

    #[test]
    fn dolphin_json_and_dedupe() {
        let existing = Proxy { id: "px1".into(), name: "x".into(), r#type: "http".into(), host: "10.0.0.1".into(), port: 3000,
                               login: "bob".into(), password: "pw".into(), change_url: String::new(), last_check: None };
        let folders = vec![Folder { id: "f1".into(), name: "Main".into() }];
        let json = r#"{"data": [
            {"name": "D1", "tags": ["fb", "warm"], "platform": "windows", "mainWebsite": "facebook",
             "useragent": {"mode": "manual", "value": "Mozilla/5.0 Chrome/120.0"},
             "proxy": {"type": "socks5", "host": "10.0.0.1", "port": 3000, "login": "bob", "password": "x"},
             "notes": {"content": "hello", "color": "red"}, "timezone": {"mode": "auto", "value": ""},
             "screen": {"mode": "real", "resolution": null}, "folder": "main"},
            {"name": "D2", "proxy": {"type": "ssh", "host": "h.com", "port": 22}},
            {"name": "D3", "homepage": "javascript:alert(1)"},
            {"name": "", "proxy": "http://10.0.0.2:80", "startPages": ["https://kraken.com"]},
            42
        ]}"#;
        let plan = plan("dolphin", json, &[existing], &folders, &ok).unwrap();
        assert_eq!(plan.items.len(), 2, "{:?}", plan.errors);
        assert_eq!(plan.skipped, 3);
        assert_eq!(plan.errors.len(), 3);
        assert!(plan.errors[0].starts_with("item 2:") && plan.errors[0].contains("ssh"));
        assert!(plan.errors[1].starts_with("item 3:") && plan.errors[1].contains("homepage"));
        assert!(plan.errors[2].contains("not an object"));
        let d1 = &plan.items[0];
        assert_eq!(d1.patch["tags"], "dolphin,fb,warm");
        assert_eq!(d1.patch["mainWebsite"], "facebook");
        assert_eq!(d1.patch["engine"], "chrome");
        assert_eq!(d1.patch["notes"], "hello");
        assert!(d1.patch.get("timezone").is_none() && d1.patch.get("screenW").is_none());
        assert_eq!(d1.proxy, Some(Ref::Existing("px1".into())));
        assert_eq!(d1.folder, Some(Ref::Existing("f1".into())));
        assert_eq!(plan.proxies_reused, 1);
        let d4 = &plan.items[1];
        assert_eq!(d4.patch["name"], "dolphin item 4");
        assert_eq!(d4.patch["mainWebsite"], "kraken");
        assert_eq!(d4.patch["engine"], "mullvad");
        assert_eq!(d4.proxy, Some(Ref::New(0)));
        assert!(plan.new_folders.is_empty());
    }

    #[test]
    fn caps_and_shapes() {
        let mut csv = String::from("name\n");
        for i in 0..(MAX_ROWS + 7) { csv.push_str(&format!("p{i}\n")); }
        let plan = plan("generic", &csv, &[], &[], &ok).unwrap();
        assert_eq!(plan.items.len(), MAX_ROWS);
        assert_eq!(plan.skipped, 7);
        assert!(plan.errors[0].contains("500"));
        assert_eq!(plan.items[0].patch["tags"], "");
        let single = super::plan("generic", r#"{"name": "solo", "os": "Linux"}"#, &[], &[], &ok).unwrap();
        assert_eq!(single.items[0].patch["platform"], "linux");
        let arr = super::plan("generic", r#"{"profiles": [{"title": "t"}]}"#, &[], &[], &ok).unwrap();
        assert_eq!(arr.items[0].patch["name"], "t");
        assert!(super::plan("evil", "name\nx", &[], &[], &ok).is_err());
        assert!(super::plan("generic", "", &[], &[], &ok).is_err());
        assert!(super::plan("generic", "[1,", &[], &[], &ok).is_err());
        let bad = super::plan("generic", "name,os,timezone,screen\nx,amiga,,\ny,win,Not A/Zone!,\nz,win,,big\nw,win,,,extra", &[], &[], &ok).unwrap();
        assert_eq!(bad.items.len(), 0);
        assert_eq!(bad.skipped, 4);
        let rejecting = |_: &Map<String, Value>| Err::<(), String>("nope".into());
        let r = super::plan("generic", "name\nx", &[], &[], &rejecting).unwrap();
        assert_eq!((r.items.len(), r.errors[0].as_str()), (0, "row 1: nope"));
    }

    #[test]
    fn decoding() {
        assert_eq!(decode(b"\xEF\xBB\xBFname").unwrap(), "name");
        let mut u16le = vec![0xFF, 0xFE];
        for u in "ab".encode_utf16() { u16le.extend_from_slice(&u.to_le_bytes()); }
        assert_eq!(decode(&u16le).unwrap(), "ab");
        assert!(decode(&[0xC3, 0x28]).is_err());
    }
}
