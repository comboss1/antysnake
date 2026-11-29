//! Exit watchdog semantics per VPN provider (pure; the loop lives in commands.rs).
use serde_json::Value;

pub const PROVIDERS: [&str; 3] = ["off", "mullvad", "generic"];
pub fn provider_ok(p: &str) -> bool { PROVIDERS.contains(&p) }

pub fn check_url(provider: &str) -> &'static str {
    if provider == "generic" { "https://ipinfo.io/json" } else { "https://am.i.mullvad.net/json" }
}

#[derive(Debug, Default, PartialEq)]
pub struct Eval { pub city: Option<String>, pub ip: Option<String>, pub healthy: bool, pub mismatch: bool }

fn city_matches(city: &str, expected: &str) -> bool {
    city.to_lowercase().contains(&expected.trim().to_lowercase())
}

/// mullvad: healthy when the answer says we exit through Mullvad with a known city.
/// generic: healthy when any IP comes back. Mismatch needs a healthy exit and a non-empty
/// expected city that the reported city does not contain.
pub fn evaluate(provider: &str, j: &Value, expected: &str) -> Eval {
    let s = |k: &str| j.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let city = s("city");
    let ip = s("ip");
    let healthy = if provider == "generic" {
        ip.is_some()
    } else {
        j.get("mullvad_exit_ip").and_then(|v| v.as_bool()).unwrap_or(false) && city.is_some()
    };
    let mismatch = healthy && !expected.trim().is_empty() && !city.as_deref().is_some_and(|c| city_matches(c, expected));
    Eval { city: Some(city.unwrap_or_default()), ip, healthy, mismatch }
}

/// Auto re-pin only exists for the Mullvad CLI.
pub fn can_repin(provider: &str) -> bool { provider == "mullvad" }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mullvad_semantics() {
        let ok = json!({"ip": "1.2.3.4", "city": "New York City", "mullvad_exit_ip": true});
        assert_eq!(evaluate("mullvad", &ok, "New York"), Eval { city: Some("New York City".into()), ip: Some("1.2.3.4".into()), healthy: true, mismatch: false });
        assert!(evaluate("mullvad", &ok, "Paris").mismatch);
        assert!(!evaluate("mullvad", &ok, "").mismatch);
        let leak = json!({"ip": "5.6.7.8", "city": "Paris", "mullvad_exit_ip": false});
        let e = evaluate("mullvad", &leak, "New York");
        assert!(!e.healthy && !e.mismatch);
    }

    #[test]
    fn generic_semantics() {
        let j = json!({"ip": "5.6.7.8", "city": "Amsterdam"});
        let e = evaluate("generic", &j, "");
        assert!(e.healthy && !e.mismatch);
        assert!(evaluate("generic", &j, "New York").mismatch);
        assert!(!evaluate("generic", &j, "amsterdam").mismatch);
        let no_city = json!({"ip": "5.6.7.8"});
        assert!(evaluate("generic", &no_city, "").healthy);
        assert!(evaluate("generic", &no_city, "Berlin").mismatch);
        let bad = json!({"error": "rate limited"});
        let e = evaluate("generic", &bad, "Berlin");
        assert!(!e.healthy && !e.mismatch);
        assert_eq!(check_url("generic"), "https://ipinfo.io/json");
        assert!(can_repin("mullvad") && !can_repin("generic"));
        assert!(provider_ok("generic") && !provider_ok("nord"));
        assert!(provider_ok("off") && !can_repin("off"));
    }
}
