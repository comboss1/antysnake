//! Optional encryption at rest for profiles.json (Settings → Security).
//!
//! Encrypted file: `{"encrypted": true, "key": "<hex DPAPI blob>", "nonce": "<hex, 12 bytes>",
//! "data": "<base64 AES-256-GCM ciphertext + 16-byte tag>"}`; the plaintext is the usual JSON array.
//! The AES key is 32 random bytes wrapped with DPAPI (CurrentUser scope, fixed entropy), so only
//! this Windows account on this machine can unwrap it. DPAPI output is salted per call, so a key
//! cannot be re-derived from a fresh blob: it is generated once, its blob travels in the envelope,
//! and the unwrapped key is cached in memory for later writes.
use crate::store::write_json;
use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine as _;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

pub const KEY_UNAVAILABLE: &str = "profile store is encrypted but the key is unavailable";
const DAMAGED: &str = "profile store is encrypted but the file is damaged";
const AAD: &[u8] = b"antysnake/profiles.json/v1";
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

pub type RawKey = [u8; 32];

/// (wrapped blob, key) of the key in use.
static KEY: Mutex<Option<(String, RawKey)>> = Mutex::new(None);

const PROTECT: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$h = [Console]::In.ReadToEnd().Trim()
$b = New-Object byte[] ($h.Length / 2)
for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($h.Substring($i * 2, 2), 16) }
$e = [Text.Encoding]::UTF8.GetBytes('AntySnake profiles.json v1')
$p = [Security.Cryptography.ProtectedData]::Protect($b, $e, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[BitConverter]::ToString($p).Replace('-', '').ToLower()"#;

const UNPROTECT: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$h = [Console]::In.ReadToEnd().Trim()
$b = New-Object byte[] ($h.Length / 2)
for ($i = 0; $i -lt $b.Length; $i++) { $b[$i] = [Convert]::ToByte($h.Substring($i * 2, 2), 16) }
$e = [Text.Encoding]::UTF8.GetBytes('AntySnake profiles.json v1')
$u = [Security.Cryptography.ProtectedData]::Unprotect($b, $e, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[BitConverter]::ToString($u).Replace('-', '').ToLower()"#;

fn is_hex(s: &str) -> bool { !s.is_empty() && s.len() % 2 == 0 && s.bytes().all(|c| c.is_ascii_hexdigit()) }

/// Key in use, or a fresh one wrapped with DPAPI.
fn current_key() -> Result<(String, RawKey), String> {
    let mut slot = KEY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = slot.as_ref() { return Ok(k.clone()); }
    let key: RawKey = Aes256Gcm::generate_key(OsRng).into();
    let wrapped = crate::rdp::run_ps_stdin(PROTECT, &hex::encode(key)).ok().filter(|b| is_hex(b))
        .ok_or("could not protect the profile store key (DPAPI)")?;
    *slot = Some((wrapped.clone(), key));
    Ok((wrapped, key))
}

/// Unwrap a DPAPI blob (cached when it is the key in use); it becomes the key for later writes.
fn unwrap_key(wrapped: &str) -> Option<RawKey> {
    let mut slot = KEY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((w, k)) = slot.as_ref() { if w == wrapped { return Some(*k); } }
    if !is_hex(wrapped) { return None; }
    let out = crate::rdp::run_ps_stdin(UNPROTECT, wrapped).ok()?;
    let key: RawKey = hex::decode(out).ok()?.try_into().ok()?;
    *slot = Some((wrapped.to_string(), key));
    Some(key)
}

pub fn is_envelope(v: &Value) -> bool { v.get("encrypted").and_then(Value::as_bool) == Some(true) }

pub fn seal(plain: &[u8], key: &RawKey, wrapped: &str) -> Result<Value, String> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let data = cipher.encrypt(&nonce, Payload { msg: plain, aad: AAD }).map_err(|_| "profile store encryption failed")?;
    Ok(json!({"encrypted": true, "key": wrapped, "nonce": hex::encode(nonce), "data": B64.encode(data)}))
}

pub fn open(env: &Value, unwrap: impl Fn(&str) -> Option<RawKey>) -> Result<Vec<u8>, String> {
    let field = |k: &str| env.get(k).and_then(Value::as_str).ok_or_else(|| DAMAGED.to_string());
    let nonce = hex::decode(field("nonce")?).ok().filter(|n| n.len() == 12).ok_or(DAMAGED)?;
    let data = B64.decode(field("data")?).map_err(|_| DAMAGED)?;
    let key = unwrap(field("key")?).ok_or(KEY_UNAVAILABLE)?;
    Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key))
        .decrypt(Nonce::from_slice(&nonce), Payload { msg: &data, aad: AAD })
        .map_err(|_| KEY_UNAVAILABLE.to_string())
}

/// Plain value or decrypted envelope; `None` when the file is not JSON at all.
fn decode(bytes: &[u8], unwrap: impl Fn(&str) -> Option<RawKey>) -> Result<Option<Value>, String> {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else { return Ok(None) };
    if !is_envelope(&v) { return Ok(Some(v)); }
    let plain = open(&v, unwrap)?;
    serde_json::from_slice(&plain).map(Some).map_err(|_| DAMAGED.to_string())
}

/// Read profiles.json in either format. A missing file is empty. Unparseable plaintext is
/// empty too (the long-standing `read_json` behaviour) unless `strict`; an encrypted store that
/// cannot be decrypted is always an error, never an empty list.
pub fn load<T: DeserializeOwned + Default>(path: &Path, strict: bool) -> Result<T, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) if strict => return Err(format!("profiles.json: {e}")),
        Err(_) => return Ok(T::default()),
    };
    let parsed = decode(&bytes, unwrap_key)?.ok_or_else(|| "profiles.json: not valid JSON".to_string())
        .and_then(|v| serde_json::from_value(v).map_err(|e| format!("profiles.json: {e}")));
    match parsed {
        Ok(v) => Ok(v),
        Err(e) if strict || e == KEY_UNAVAILABLE || e == DAMAGED => Err(e),
        Err(_) => Ok(T::default()),
    }
}

/// Atomic write: an envelope when `encrypt`, plain pretty JSON otherwise.
pub fn save<T: Serialize>(path: &Path, value: &T, encrypt: bool) -> Result<(), String> {
    if !encrypt { return write_json(path, value); }
    let plain = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let (wrapped, key) = current_key()?;
    write_json(path, &seal(&plain, &key, &wrapped)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> std::path::PathBuf { std::env::temp_dir().join(format!("as-vault-{}.json", uuid::Uuid::new_v4().simple())) }

    #[test]
    fn seal_open_pure() {
        let key = [7u8; 32];
        let env = seal(b"[{\"name\":\"x\"}]", &key, "abcd").unwrap();
        assert!(is_envelope(&env) && env["key"] == "abcd" && env["nonce"].as_str().unwrap().len() == 24);
        assert_eq!(open(&env, |w| (w == "abcd").then_some(key)).unwrap(), b"[{\"name\":\"x\"}]");
        assert_eq!(open(&env, |_| None).unwrap_err(), KEY_UNAVAILABLE);
        assert_eq!(open(&env, |_| Some([8u8; 32])).unwrap_err(), KEY_UNAVAILABLE);
        let mut bad = env.clone();
        bad["data"] = json!(B64.encode(b"tampered ciphertext bytes"));
        assert_eq!(open(&bad, |_| Some(key)).unwrap_err(), KEY_UNAVAILABLE);
        bad["nonce"] = json!("zz");
        assert_eq!(open(&bad, |_| Some(key)).unwrap_err(), DAMAGED);
        // two seals of the same data never share a nonce
        assert_ne!(seal(b"a", &key, "k").unwrap()["nonce"], seal(b"a", &key, "k").unwrap()["nonce"]);
    }

    #[test]
    fn roundtrip_encrypted_and_plain() {
        let path = tmp();
        let list = json!([{"id": "ab12cd34", "name": "Secret profile"}]);

        save(&path, &list, true).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let env: Value = serde_json::from_str(&raw).unwrap();
        assert!(is_envelope(&env) && !raw.contains("Secret profile"));
        assert_eq!(load::<Value>(&path, true).unwrap(), list);
        // drop the cached key: the DPAPI unwrap path must recover it
        *KEY.lock().unwrap() = None;
        assert_eq!(load::<Value>(&path, false).unwrap(), list);

        // a key this account cannot unwrap is an error, never an empty store
        let mut foreign = env.clone();
        foreign["key"] = json!("01000000d08c9ddf0115d1118c7a00c04fc297eb01000000");
        fs::write(&path, foreign.to_string()).unwrap();
        assert_eq!(load::<Value>(&path, false).unwrap_err(), KEY_UNAVAILABLE);

        save(&path, &list, false).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("Secret profile") && !raw.contains("encrypted"));
        assert_eq!(load::<Value>(&path, true).unwrap(), list);

        fs::write(&path, "not json").unwrap();
        assert_eq!(load::<Vec<Value>>(&path, false).unwrap(), Vec::<Value>::new());
        assert!(load::<Vec<Value>>(&path, true).is_err());
        fs::remove_file(&path).unwrap();
        assert_eq!(load::<Vec<Value>>(&path, true).unwrap(), Vec::<Value>::new());
    }
}
