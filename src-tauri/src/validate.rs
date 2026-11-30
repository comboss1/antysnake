use regex::Regex;
use std::sync::OnceLock;

fn id_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9-]{0,23}$").unwrap())
}
fn url_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^https?://[^\s]{1,600}$").unwrap())
}

pub fn valid_id(id: &str) -> bool { id_re().is_match(id) }
pub fn valid_url(url: &str) -> bool { url.is_empty() || url_re().is_match(url) }
pub fn trim_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() { return Err("name is required".into()); }
    Ok(n.chars().take(60).collect())
}
pub const ENGINE_IDS: [&str; 7] = ["mullvad", "camoufox", "chrome", "chromium", "brave", "firefox", "custom"];
pub fn engine_ok(e: &str) -> bool { ENGINE_IDS.contains(&e) }

/// Absolute path to an existing `.exe` (custom engine). Returns the trimmed path.
pub fn custom_exe_ok(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() { return Err("custom engine needs customExe (path to a browser .exe)".into()); }
    if p.chars().count() > 400 || p.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '?' | '*')) {
        return Err("customExe is not a valid path".into());
    }
    let path = std::path::Path::new(p);
    if !path.is_absolute() { return Err("customExe must be an absolute path".into()); }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) { return Err("customExe must point to an .exe file".into()); }
    if !path.is_file() { return Err("customExe does not exist".into()); }
    Ok(p.to_string())
}

/// Integer limit from JSON, clamped to 0..=max (negatives → 0). Non-numbers are an error.
pub fn clamp_limit(v: &serde_json::Value, max: i64, key: &str) -> Result<i64, String> {
    let n = v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f.round() as i64))
        .ok_or_else(|| format!("{key} must be a number"))?;
    Ok(n.clamp(0, max))
}
pub const RAM_CAP_MAX: i64 = 8192;
pub const CPU_CAP_MAX: i64 = 100;
pub const NET_KBPS_MAX: i64 = 8192;
pub fn mode_ok(m: &str) -> bool { matches!(m, "direct" | "playwright") }

pub const PLATFORM_IDS: [&str; 6] = ["windows", "windows11", "macos", "macos_arm", "linux", "android"];
pub fn platform_ok(p: &str) -> bool { PLATFORM_IDS.contains(&p) }
/// Canvas / WebGL / client rects / audio.
pub fn spoof_mode_ok(m: &str) -> bool { matches!(m, "noise" | "real" | "off") }
pub fn webgpu_mode_ok(m: &str) -> bool { matches!(m, "real" | "off") }
pub fn webrtc_ok(m: &str) -> bool { matches!(m, "auto" | "disable_udp" | "disable") }
pub fn geolocation_ok(m: &str) -> bool { matches!(m, "auto" | "manual") }
pub fn cpu_arch_ok(a: &str) -> bool { matches!(a, "x86_64" | "x86" | "arm64") }

/// "mics/speakers/cameras", each 0..=16.
pub fn media_devices(v: &str) -> Option<[u8; 3]> {
    let parts: Vec<u8> = v.trim().split('/').map(|s| s.trim().parse::<u8>().ok().filter(|n| *n <= 16)).collect::<Option<_>>()?;
    <[u8; 3]>::try_from(parts).ok()
}

/// Empty, or a decimal degree within ±limit.
pub fn coord_ok(v: &str, limit: f64) -> bool {
    let v = v.trim();
    v.is_empty() || v.parse::<f64>().is_ok_and(|f| f.is_finite() && f.abs() <= limit)
}
pub fn valid_location(v: &str) -> bool {
    static L: OnceLock<Regex> = OnceLock::new();
    L.get_or_init(|| Regex::new(r"^[a-z]{2}(-[a-z]{3}(-[a-z0-9-]{1,24})?)?$").unwrap()).is_match(v)
}

pub fn proxy_type_ok(t: &str) -> bool { matches!(t, "http" | "socks5" | "socks4" | "https") }

pub fn proxy_url(host: &str, port: u16, login: &str, password: &str, t: &str) -> String {
    let scheme = if t == "https" { "http" } else { t };
    if login.is_empty() {
        format!("{scheme}://{host}:{port}")
    } else {
        format!("{scheme}://{}:{}@{host}:{port}", urlenc(login), urlenc(password))
    }
}

fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Site catalog ids (src/lib/sites.ts).
pub const MAIN_WEBSITES: [&str; 30] = [
    "none", "all", "facebook", "google", "x", "instagram", "tiktok", "vk", "linkedin", "reddit", "youtube",
    "telegram", "discord", "twitch", "crypto", "binance", "coinbase", "kraken", "bybit", "okx", "kucoin", "gate",
    "bitget", "mexc", "htx", "bitstamp", "gemini", "phemex", "bingx", "bitfinex",
];
pub const MAIN_WEBSITE_ERR: &str = "mainWebsite must be a known site id (see the site catalog)";

/// Catalog id for a homepage URL; same host rules as siteFromUrl in src/lib/sites.ts.
pub fn site_from_url(u: &str) -> &'static str {
    static R: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let rules = R.get_or_init(|| {
        [
            (r"crypto\.com$", "crypto"), (r"(^|\.)binance\.", "binance"), (r"coinbase\.", "coinbase"),
            (r"kraken\.", "kraken"), (r"bybit\.", "bybit"), (r"okx\.", "okx"), (r"kucoin\.", "kucoin"),
            (r"gate\.(io|com)$", "gate"), (r"bitget\.", "bitget"), (r"mexc\.", "mexc"), (r"htx\.|huobi\.", "htx"),
            (r"bitstamp\.", "bitstamp"), (r"gemini\.", "gemini"), (r"phemex\.", "phemex"), (r"bingx\.", "bingx"),
            (r"bitfinex\.", "bitfinex"),
            (r"facebook\.", "facebook"), (r"google\.", "google"), (r"(^|\.)x\.com$|twitter\.", "x"),
            (r"instagram\.", "instagram"), (r"tiktok\.", "tiktok"), (r"vk\.", "vk"), (r"linkedin\.", "linkedin"),
            (r"reddit\.", "reddit"), (r"youtube\.|youtu\.be$", "youtube"), (r"t\.me$|telegram\.", "telegram"),
            (r"discord\.", "discord"), (r"twitch\.", "twitch"),
        ].into_iter().map(|(re, id)| (Regex::new(re).unwrap(), id)).collect()
    });
    let host = url::Url::parse(u.trim()).ok().and_then(|p| p.host_str().map(|h| h.to_ascii_lowercase())).unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    if host.is_empty() { return "none"; }
    rules.iter().find(|(re, _)| re.is_match(host)).map(|(_, id)| *id).unwrap_or("none")
}
pub const LIB_KINDS: [&str; 3] = ["bookmarks", "homepages", "extensions"];
pub const LIB_NAME_MAX: usize = 200;
pub const LIB_ORDER_MAX: i64 = 60000;
pub const IMPORT_DIR: &str = "_import";
pub const TEMPLATE_FIELDS: [&str; 24] = [
    "platform", "engine", "customExe", "userAgent", "timezone", "language", "cpu", "memory",
    "screenW", "screenH", "webglVendor", "webglRenderer", "webrtc", "dnt",
    "canvasMode", "webglMode", "webgpuMode", "clientRectsMode", "audioMode", "mediaDevices",
    "geolocation", "latitude", "longitude", "cpuArch",
];

pub fn main_website_ok(m: &str) -> bool { MAIN_WEBSITES.contains(&m) }
pub fn lib_kind(kind: &str) -> Result<&'static str, String> {
    LIB_KINDS.iter().copied().find(|k| *k == kind).ok_or_else(|| "kind must be bookmarks, homepages or extensions".to_string())
}

pub fn lib_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() { return Err("name is required".into()); }
    if n.chars().count() > LIB_NAME_MAX { return Err(format!("name must be at most {LIB_NAME_MAX} characters")); }
    if n.chars().any(|c| c.is_control()) { return Err("name must not contain control characters".into()); }
    Ok(n.to_string())
}

/// http(s) URL with a host; extensions additionally need an https Chrome Web Store link.
pub fn lib_url(kind: &str, url: &str) -> Result<String, String> {
    let u = url.trim();
    if u.is_empty() { return Err("url is required".into()); }
    let parsed = url::Url::parse(u).ok();
    let host = parsed.as_ref().and_then(|p| p.host_str()).unwrap_or("").to_ascii_lowercase();
    if !url_re().is_match(u) || host.is_empty() || !matches!(parsed.as_ref().map(|p| p.scheme()), Some("http" | "https")) {
        return Err("url must be an http(s) URL".into());
    }
    if kind == "extensions" && (parsed.as_ref().map(|p| p.scheme()) != Some("https") || host != "chromewebstore.google.com") {
        return Err("extensions need an https Chrome Web Store link (chromewebstore.google.com)".into());
    }
    Ok(u.to_string())
}

fn backup_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[0-9]{8}-[0-9]{6}-cookies-[0-9a-f]{4}\.sqlite$").unwrap())
}
fn archive_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._() -]{0,100}\.zip$").unwrap())
}
pub fn backup_name_ok(n: &str) -> bool { backup_re().is_match(n) }
pub fn archive_name_ok(n: &str) -> bool { archive_re().is_match(n) }
pub fn archive_dir_ok(d: &str) -> bool { d == IMPORT_DIR || valid_id(d) }

/// Zip member name that is safe to extract on Windows: relative, no traversal,
/// no drive/stream separators, no reserved device names, no trailing dot/space.
pub fn safe_member(name: &str) -> bool {
    if name.is_empty() || name.contains('\\') || name.contains('\0') || name.contains(':') || name.starts_with('/') {
        return false;
    }
    for part in name.trim_end_matches('/').split('/') {
        if part.is_empty() || part == "." || part == ".." || part != part.trim_end_matches([' ', '.']) {
            return false;
        }
        if part.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')) { return false; }
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && matches!(stem.as_bytes()[3], b'1'..=b'9'));
        if reserved { return false; }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lib_urls() {
        assert!(lib_url("bookmarks", "https://crypto.com/us").is_ok());
        assert!(lib_url("homepages", "http://example.org/a?b=c").is_ok());
        assert!(lib_url("bookmarks", "javascript:alert(1)").is_err());
        assert!(lib_url("bookmarks", "ftp://x.org").is_err());
        assert!(lib_url("bookmarks", "https://").is_err());
        assert!(lib_url("bookmarks", "https://a b.com").is_err());
        assert!(lib_url("extensions", "https://chromewebstore.google.com/detail/x/abc").is_ok());
        assert!(lib_url("extensions", "http://chromewebstore.google.com/detail/x/abc").is_err());
        assert!(lib_url("extensions", "https://evil.com/chromewebstore.google.com").is_err());
        assert!(lib_url("extensions", "https://chromewebstore.google.com.evil.com/").is_err());
    }

    #[test]
    fn lib_names() {
        assert_eq!(lib_name("  Hi ").unwrap(), "Hi");
        assert!(lib_name("").is_err());
        assert!(lib_name("a\u{7}b").is_err());
        assert!(lib_name(&"x".repeat(201)).is_err());
        assert!(lib_name(&"x".repeat(200)).is_ok());
    }

    #[test]
    fn enums() {
        assert!(main_website_ok("crypto") && main_website_ok("none") && !main_website_ok("CRYPTO"));
        assert!(main_website_ok("binance") && main_website_ok("x") && main_website_ok("bitfinex") && !main_website_ok("myspace"));
        assert!(lib_kind("homepages").is_ok() && lib_kind("../x").is_err());
        for e in ["mullvad", "camoufox", "chrome", "chromium", "brave", "firefox", "custom"] { assert!(engine_ok(e)); }
        assert!(!engine_ok("opera") && !engine_ok("Chrome"));
    }

    #[test]
    fn sites_from_urls() {
        assert_eq!(site_from_url("https://www.binance.com/en"), "binance");
        assert_eq!(site_from_url("https://accounts.binance.us"), "binance");
        assert_eq!(site_from_url("https://crypto.com/us"), "crypto");
        assert_eq!(site_from_url("https://x.com/home"), "x");
        assert_eq!(site_from_url("https://mobile.twitter.com"), "x");
        assert_eq!(site_from_url("https://box.com"), "none");
        assert_eq!(site_from_url("https://youtu.be/abc"), "youtube");
        assert_eq!(site_from_url("https://t.me/foo"), "telegram");
        assert_eq!(site_from_url("https://www.gate.io"), "gate");
        assert_eq!(site_from_url("https://www.huobi.com"), "htx");
        assert_eq!(site_from_url("not a url"), "none");
        assert_eq!(site_from_url(""), "none");
        for id in ["binance", "x", "youtube", "telegram", "gate", "htx"] { assert!(main_website_ok(id)); }
    }

    #[test]
    fn custom_exe() {
        let dir = std::env::temp_dir().join(format!("gk-exe-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("My Browser.EXE");
        std::fs::write(&exe, b"MZ").unwrap();
        let txt = dir.join("x.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert_eq!(custom_exe_ok(&format!("  {}  ", exe.display())).unwrap(), exe.display().to_string());
        assert!(custom_exe_ok("").unwrap_err().contains("customExe"));
        assert!(custom_exe_ok("browser.exe").unwrap_err().contains("absolute"));
        assert!(custom_exe_ok(&txt.display().to_string()).unwrap_err().contains(".exe"));
        assert!(custom_exe_ok(&dir.join("missing.exe").display().to_string()).unwrap_err().contains("does not exist"));
        assert!(custom_exe_ok(&format!("{}\"x.exe", dir.display())).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limits_clamp() {
        use serde_json::json;
        assert_eq!(clamp_limit(&json!(4096), RAM_CAP_MAX, "k").unwrap(), 4096);
        assert_eq!(clamp_limit(&json!(99999), RAM_CAP_MAX, "k").unwrap(), 8192);
        assert_eq!(clamp_limit(&json!(-5), CPU_CAP_MAX, "k").unwrap(), 0);
        assert_eq!(clamp_limit(&json!(150), CPU_CAP_MAX, "k").unwrap(), 100);
        assert_eq!(clamp_limit(&json!(12.6), NET_KBPS_MAX, "k").unwrap(), 13);
        assert!(clamp_limit(&json!("12"), NET_KBPS_MAX, "k").is_err());
        assert!(clamp_limit(&json!(null), NET_KBPS_MAX, "k").is_err());
    }

    #[test]
    fn names() {
        assert!(backup_name_ok("20261127-183045-cookies-a1f0.sqlite"));
        assert!(!backup_name_ok("../20261127-183045-cookies-a1f0.sqlite"));
        assert!(archive_name_ok("20261127-183045-ab12-archive.zip"));
        assert!(!archive_name_ok("../x.zip") && !archive_name_ok("a/b.zip") && !archive_name_ok(".zip"));
        assert!(archive_dir_ok("_import") && archive_dir_ok("ab12cd34") && !archive_dir_ok("..") && !archive_dir_ok("A"));
    }

    #[test]
    fn members() {
        assert!(safe_member("profile.json"));
        assert!(safe_member("data/prefs.js"));
        assert!(safe_member("data/storage/default/"));
        for bad in ["/etc/x", "../x", "data/../../x", "data\\x", "C:/x", "data/a:b", "data/CON", "data/nul.txt",
                    "data/com1", "data/x.", "data/x ", "", "data//x", "./x", "data/a\0b"] {
            assert!(!safe_member(bad), "{bad}");
        }
        assert!(safe_member("data/com10") && safe_member("data/console.log"));
    }
}
