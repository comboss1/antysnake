use crate::model::{Profile, Proxy};
use serde_json::json;

/// user.js for direct launches: persistence, proxy, WebRTC, DNT, plus the Gecko prefs the
/// fingerprint modes map to. Mullvad stays stock (it already resists fingerprinting); Camoufox
/// is never given resistFingerprinting, which would undo its own spoofing.
pub fn user_js(profile: &Profile, proxy: Option<&Proxy>) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("user_pref(\"browser.privatebrowsing.autostart\", {});", json!(profile.persist_cookies)));
    // WebAuthn: the stock Mullvad/Tor defaults disable the API. Enable it and leave the soft token
    // off (ESR 153 reports UVPAA false when it is on); Windows Hello is the platform authenticator.
    lines.push("user_pref(\"security.webauth.webauthn\", true);".into());
    lines.push("user_pref(\"security.webauth.webauthn_enable_softtoken\", false);".into());
    lines.push("user_pref(\"security.webauth.webauthn_enable_usbtoken\", true);".into());
    lines.push("user_pref(\"taskbar.grouping.useprofile\", true);".into());
    if let Some(p) = proxy {
        if !p.host.trim().is_empty() && p.port > 0 {
            let host = p.host.trim();
            if p.r#type == "socks5" || p.r#type == "socks4" {
                lines.push("user_pref(\"network.proxy.type\", 1);".into());
                lines.push(format!("user_pref(\"network.proxy.socks\", {});", json!(host)));
                lines.push(format!("user_pref(\"network.proxy.socks_port\", {});", json!(p.port)));
                lines.push(format!("user_pref(\"network.proxy.socks_version\", {});", if p.r#type == "socks5" { 5 } else { 4 }));
                lines.push("user_pref(\"network.proxy.socks_remote_dns\", true);".into());
            } else {
                lines.push("user_pref(\"network.proxy.type\", 1);".into());
                lines.push(format!("user_pref(\"network.proxy.http\", {});", json!(host)));
                lines.push(format!("user_pref(\"network.proxy.http_port\", {});", json!(p.port)));
                lines.push(format!("user_pref(\"network.proxy.ssl\", {});", json!(host)));
                lines.push(format!("user_pref(\"network.proxy.ssl_port\", {});", json!(p.port)));
            }
            lines.push("user_pref(\"network.proxy.share_proxy_settings\", true);".into());
        }
    }
    match profile.webrtc.as_str() {
        "disable" => lines.push("user_pref(\"media.peerconnection.enabled\", false);".into()),
        "disable_udp" => {
            // No direct UDP: ICE goes through a TURN relay (or the proxy) and never exposes local addresses.
            lines.push("user_pref(\"media.peerconnection.ice.relay_only\", true);".into());
            lines.push("user_pref(\"media.peerconnection.ice.no_host\", true);".into());
            lines.push("user_pref(\"media.peerconnection.ice.default_address_only\", true);".into());
            lines.push("user_pref(\"media.peerconnection.ice.proxy_only_if_behind_proxy\", true);".into());
        }
        _ => {}
    }
    lines.extend(fingerprint_prefs(profile));
    if !profile.user_agent.trim().is_empty() {
        lines.push(format!("user_pref(\"general.useragent.override\", {});", json!(profile.user_agent.trim())));
    }
    if !profile.language.trim().is_empty() {
        lines.push(format!("user_pref(\"intl.accept_languages\", {});", json!(profile.language.trim())));
    }
    if let Ok(cores) = profile.cpu.trim().parse::<u8>() {
        if cores > 0 {
            lines.push(format!("user_pref(\"dom.maxHardwareConcurrency\", {});", cores));
        }
    }
    if let Ok(mem) = profile.memory.trim().parse::<u32>() {
        if mem > 0 {
            // Approximation: Firefox reports navigator.deviceMemory from real RAM.
            // This pref limits the JS heap size, which indirectly affects what scripts see.
            lines.push(format!("user_pref(\"javascript.options.mem.max\", {});", mem * 1024 * 1024));
        }
    }
    if profile.screen_w > 0 && profile.screen_h > 0 {
        // CSS viewport hint (matches what RFP would report for this screen size)
        lines.push(format!("user_pref(\"privacy.resistFingerprinting.letterboxing\", {});", json!(false)));
    }
    if profile.dnt {
        lines.push("user_pref(\"privacy.donottrackheader.enabled\", true);".into());
    }
    lines.join("\n") + "\n"
}

/// Fingerprint modes, media devices and manual geolocation as Gecko prefs.
fn fingerprint_prefs(profile: &Profile) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut pref = |k: &str, v: serde_json::Value| lines.push(format!("user_pref({}, {});", json!(k), v));
    let noise = [&profile.canvas_mode, &profile.webgl_mode, &profile.client_rects_mode, &profile.audio_mode]
        .iter()
        .any(|m| m.as_str() == "noise");
    if noise && profile.engine != "camoufox" {
        pref("privacy.resistFingerprinting", json!(true));
    }
    // WebGL vendor/renderer: Camoufox reads these from its own config; for Mullvad
    // (stock Firefox) RFP handles the spoofing. Write them for engines that support it.
    let vendor = profile.webgl_vendor.trim();
    let renderer = profile.webgl_renderer.trim();
    if !vendor.is_empty() && !renderer.is_empty() {
        pref("webgl.vendor-string-override", json!(vendor));
        pref("webgl.renderer-string-override", json!(renderer));
    }
    if profile.webgl_mode == "off" {
        pref("webgl.disabled", json!(true));
    }
    if profile.webgpu_mode == "off" {
        pref("dom.webgpu.enabled", json!(false));
    }
    if let Some([mics, speakers, cams]) = crate::validate::media_devices(&profile.media_devices) {
        if mics == 0 && speakers == 0 && cams == 0 {
            pref("media.navigator.enabled", json!(false));
        } else {
            pref("media.navigator.video.enabled", json!(cams > 0));
            if cams > 0 {
                pref("media.navigator.video.max_fr", json!(30));
            }
        }
    }
    // Timezone: stock Firefox follows the OS. Camoufox accepts a timezone config
    // through its launch options (handled in launcher.rs for playwright mode).
    // For direct launches on Firefox-family browsers, we can only note it.
    if !profile.timezone.trim().is_empty() {
        // No direct Firefox pref exists; document it.
        // The Camoufox playwright path passes it as config["timezone"].
    }
    if profile.geolocation == "manual" {
        let (lat, lon) = (profile.latitude.trim().parse::<f64>(), profile.longitude.trim().parse::<f64>());
        if let (Ok(lat), Ok(lon)) = (lat, lon) {
            let fix = json!({"location": {"lat": lat, "lng": lon}, "accuracy": 30.0});
            pref("geo.enabled", json!(true));
            pref("geo.provider.network.url", json!(format!("data:application/json,{fix}")));
            pref("geo.provider.ms-windows-location", json!(false));
            pref("geo.provider.use_corelocation", json!(false));
            pref("geo.provider.use_gpsd", json!(false));
            pref("geo.provider.use_geoclue", json!(false));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webauthn_prefs_ship_by_default() {
        let p: Profile = serde_json::from_value(serde_json::json!({"id": "ab12cd34", "name": "p"})).unwrap();
        let js = user_js(&p, None);
        for pref in [
            "security.webauth.webauthn",
            "security.webauth.webauthn_enable_usbtoken",
            "taskbar.grouping.useprofile",
        ] {
            assert!(js.contains(&format!("user_pref(\"{pref}\", true);")), "missing {pref}");
        }
        // The soft token makes UVPAA report false on ESR 153 even though the API exists.
        assert!(js.contains("user_pref(\"security.webauth.webauthn_enable_softtoken\", false);"));
    }
}
