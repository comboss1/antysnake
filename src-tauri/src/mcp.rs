//! Minimal loopback MCP streamable-HTTP JSON-RPC server.
//!
//! Only 127.0.0.1, bearer-token protected, one `POST /mcp` endpoint. Tools are thin wrappers
//! around the existing Tauri commands so the MCP surface cannot drift from the app contract.
use crate::commands::{self, AppState};
use crate::model::Folder;
use crate::store::{read_json, write_json};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tiny_http::{Header, Method, Request, Response, Server};

const MAX_BODY: usize = 1024 * 1024;
const MAX_WORKERS: usize = 4;
const SESSION_CAP: usize = 128;
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub struct McpServer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct McpRuntime {
    pub server: Option<McpServer>,
    pub last_error: String,
}

impl Default for McpServer {
    fn default() -> Self { Self { stop: Arc::new(AtomicBool::new(false)), thread: None } }
}

pub fn token_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() { return false; }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn new_token() -> String { uuid::Uuid::new_v4().simple().to_string() + &uuid::Uuid::new_v4().simple().to_string() }

/// Generate and persist a token when MCP is enabled without one.
pub fn ensure_token(state: &AppState) -> Result<(), String> {
    let mut settings = state.settings.lock().unwrap();
    if !settings.mcp_token.is_empty() { return Ok(()); }
    settings.mcp_token = new_token();
    crate::store::write_json(&state.dirs.settings(), &*settings)
}

pub fn port_ok(port: i64) -> bool { (1024..=65535).contains(&port) }

/// Bind first (so callers see bind errors), then serve on a worker thread.
pub fn start(app: &AppHandle) -> Result<(), String> {
    stop(app);
    let state = app.state::<AppState>();
    let (port, token) = {
        let s = state.settings.lock().unwrap();
        (s.mcp_port, s.mcp_token.clone())
    };
    if token.is_empty() { return Err("MCP token is empty".into()); }
    let address = format!("127.0.0.1:{port}");
    let server = Server::http(&address).map_err(|e| {
        let msg = format!("could not bind {address}: {e}");
        if let Ok(mut runtime) = state.mcp.lock() { runtime.last_error = msg.clone(); }
        msg
    })?;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let sessions: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let app2 = app.clone();
    let stop2 = stop_flag.clone();
    let thread = std::thread::spawn(move || {
        while !stop2.load(Ordering::Relaxed) {
            match server.recv_timeout(Duration::from_millis(400)) {
                Ok(Some(request)) => {
                    let app = app2.clone();
                    let sessions = sessions.clone();
                    let token_app = app2.clone();
                    if ACTIVE.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_WORKERS).then_some(n + 1)).is_err() {
                        let body = rpc_error(Value::Null, -32000, "server busy");
                        let _ = request.respond(json_response(400 + 103, body, None));
                        continue;
                    }
                    std::thread::spawn(move || {
                        let _guard = WorkerGuard;
                        handle_request(request, app, sessions, token_app);
                    });
                }
                Ok(None) => {}
                Err(_) => break,
            }
        }
    });
    state.mcp.lock().unwrap().server = Some(McpServer { stop: stop_flag, thread: Some(thread) });
    state.mcp.lock().unwrap().last_error.clear();
    Ok(())
}

struct WorkerGuard;
impl Drop for WorkerGuard { fn drop(&mut self) { ACTIVE.fetch_sub(1, Ordering::SeqCst); } }

pub fn stop(app: &AppHandle) {
    let server = {
        let state = app.state::<AppState>();
        let Ok(mut runtime) = state.mcp.lock() else { return };
        runtime.server.take()
    };
    if let Some(mut server) = server {
        server.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = server.thread.take() { let _ = thread.join(); }
    }
}

pub fn running(app: &AppHandle) -> bool {
    app.state::<AppState>().mcp.lock().map(|r| r.server.is_some()).unwrap_or(false)
}

fn active_guard_ok() -> bool {
    ACTIVE.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_WORKERS).then_some(n + 1)).is_ok()
}

fn header_value(request: &Request, name: &str) -> Option<String> {
    request.headers().iter().find(|h| h.field.to_string().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn json_response(status: u16, body: String, session: Option<&str>) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut response = Response::from_string(body).with_status_code(status);
    if let Ok(header) = Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]) { response.add_header(header); }
    if let Ok(header) = Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]) { response.add_header(header); }
    if let Ok(header) = Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]) { response.add_header(header); }
    if let Some(session) = session {
        if let Ok(header) = Header::from_bytes(&b"Mcp-Session-Id"[..], session.as_bytes()) { response.add_header(header); }
    }
    response
}

fn rpc_error(id: Value, code: i64, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

fn rpc_result(id: Value, result: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

fn handle_request(mut request: Request, app: AppHandle, sessions: Arc<Mutex<HashSet<String>>>, _token_app: AppHandle) {
    let path = request.url().split('?').next().unwrap_or("");
    if request.method() == &Method::Get {
        if path == "/mcp" {
            let body = json!({"ok": true, "server": "antysnake", "version": env!("CARGO_PKG_VERSION")}).to_string();
            let _ = request.respond(json_response(200, body, None));
        } else {
            let _ = request.respond(json_response(404, rpc_error(Value::Null, -32001, "not found"), None));
        }
        return;
    }
    if request.method() != &Method::Post || path != "/mcp" {
        let _ = request.respond(json_response(404, rpc_error(Value::Null, -32001, "not found"), None));
        return;
    }
    let state = app.state::<AppState>();
    let expected = state.settings.lock().unwrap().mcp_token.clone();
    let supplied = header_value(&request, "Authorization");
    let supplied = supplied.as_deref().and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if expected.is_empty() || !token_eq(supplied, &expected) {
        let _ = request.respond(json_response(401, rpc_error(Value::Null, -32001, "unauthorized"), None));
        return;
    }
    let session_header = header_value(&request, "Mcp-Session-Id");
    if let Some(session) = &session_header {
        if !sessions.lock().unwrap().contains(session) {
            let _ = request.respond(json_response(404, rpc_error(Value::Null, -32002, "unknown session"), None));
            return;
        }
    }
    let mut body = Vec::new();
    let read = request.as_reader().take((MAX_BODY + 1) as u64).read_to_end(&mut body);
    if read.is_err() {
        let _ = request.respond(json_response(400, rpc_error(Value::Null, -32700, "could not read body"), None));
        return;
    }
    if body.len() > MAX_BODY {
        let _ = request.respond(json_response(413, rpc_error(Value::Null, -32003, "body too large"), None));
        return;
    }
    let parsed: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => {
            let _ = request.respond(json_response(400, rpc_error(Value::Null, -32700, "parse error"), session_header.as_deref()));
            return;
        }
    };
    if let Some(batch) = parsed.as_array() {
        let mut responses = Vec::new();
        let mut new_session = None;
        for item in batch {
            if let Some(outcome) = process_one(&app, &sessions, item) {
                if outcome.notification {
                    continue;
                }
                if new_session.is_none() { new_session = outcome.session.clone(); }
                responses.push(serde_json::from_str::<Value>(&outcome.body).unwrap_or(Value::Null));
            }
        }
        let body = Value::Array(responses).to_string();
        let _ = request.respond(json_response(200, body, new_session.or(session_header).as_deref()));
        return;
    }
    if !parsed.is_object() {
        let _ = request.respond(json_response(400, rpc_error(Value::Null, -32600, "invalid request"), session_header.as_deref()));
        return;
    }
    match process_one(&app, &sessions, &parsed) {
        Some(outcome) if !outcome.notification => {
            let session = outcome.session.or(session_header);
            let _ = request.respond(json_response(200, outcome.body, session.as_deref()));
        }
        _ => { let _ = request.respond(json_response(202, String::new(), session_header.as_deref())); }
    }
}

struct RpcOutcome { body: String, session: Option<String>, notification: bool }

/// Returns None for notifications (with an outcome) and invalid requests without an id.
fn process_one(app: &AppHandle, sessions: &Arc<Mutex<HashSet<String>>>, request: &Value) -> Option<RpcOutcome> {
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let notification = id.is_none();
    if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || method.is_empty() {
        return id.map(|id| RpcOutcome { body: rpc_error(id, -32600, "invalid request"), session: None, notification: false });
    }
    if method.starts_with("notifications/") {
        return Some(RpcOutcome { body: String::new(), session: None, notification: true });
    }
    let id = id?;
    let (body, session) = match method {
        "initialize" => {
            let session = uuid::Uuid::new_v4().to_string();
            {
                let mut set = sessions.lock().unwrap();
                if set.len() >= SESSION_CAP { set.clear(); }
                set.insert(session.clone());
            }
            let result = json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "antysnake", "version": env!("CARGO_PKG_VERSION")},
            });
            (rpc_result(id, result), Some(session))
        }
        "ping" => (rpc_result(id, json!({})), None),
        "tools/list" => (rpc_result(id, json!({"tools": tools()})), None),
        "tools/call" => {
            let name = request.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = request.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call_tool(app, name, &args)));
            let result = match outcome {
                Ok(Ok(value)) => {
                    let text = value.as_str().map(str::to_string).unwrap_or_else(|| value.to_string());
                    json!({"content": [{"type": "text", "text": text}], "isError": false})
                }
                Ok(Err(error)) => json!({"content": [{"type": "text", "text": error}], "isError": true}),
                Err(_) => json!({"content": [{"type": "text", "text": "tool panicked"}], "isError": true}),
            };
            (rpc_result(id, result), None)
        }
        _ => (rpc_error(id, -32601, &format!("method not found: {method}")), None),
    };
    Some(RpcOutcome { body, session, notification })
}

fn s(args: &Value, name: &str) -> Result<String, String> {
    args.get(name).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{name} is required"))
}
/// The only MCP-specific link input: the dialog passes the same URL string to the same backend.
fn link_url(args: &Value) -> Result<String, String> { s(args, "url") }
fn opt_s(args: &Value, name: &str) -> Option<String> { args.get(name).and_then(Value::as_str).map(str::to_string) }
fn opt_bool(args: &Value, name: &str) -> Option<bool> { args.get(name).and_then(Value::as_bool) }
fn obj(args: &Value, name: &str) -> Result<Value, String> {
    args.get(name).filter(|v| v.is_object()).cloned().ok_or_else(|| format!("{name} must be an object"))
}
fn str_list(args: &Value, name: &str) -> Result<Vec<String>, String> {
    args.get(name).and_then(Value::as_array).ok_or_else(|| format!("{name} must be an array"))?
        .iter().map(|v| v.as_str().map(str::to_string).ok_or_else(|| format!("{name} must contain strings"))).collect()
}

fn profile(app: &AppHandle, id: &str) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let list = commands::list_views(&state)?;
    let view = list.into_iter().find(|p| p.p.id == id).ok_or("profile not found")?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

fn update(app: &AppHandle, id: &str, data: Value) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let view = commands::profiles_update(state, id.to_string(), data)?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

fn set_tags(app: &AppHandle, id: &str, tags: &[String], add: bool) -> Result<Value, String> {
    let current = profile(app, id)?;
    let mut list: Vec<String> = current.get("tags").and_then(Value::as_str).unwrap_or("")
        .split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    if add {
        for tag in tags { let tag = tag.trim(); if !tag.is_empty() && !list.iter().any(|t| t == tag) { list.push(tag.to_string()); } }
    } else {
        list.retain(|t| !tags.iter().any(|tag| tag.trim() == t));
    }
    update(app, id, json!({"tags": list.join(", ")}))
}

fn storage_dirs(profile: &Path) -> Vec<PathBuf> {
    ["Local Storage", "Session Storage", "IndexedDB", "storage/default", "storage/permanent"]
        .into_iter().map(|name| profile.join(name)).filter(|p| p.is_dir()).collect()
}

fn zip_dir(zip: &mut zip::ZipWriter<fs::File>, root: &Path, dir: &Path, base: &Path) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            zip_dir(zip, root, &path, base)?;
        } else {
            let mut source = fs::File::open(&path).map_err(|e| e.to_string())?;
            zip.start_file(rel, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
            std::io::copy(&mut source, zip).map_err(|e| e.to_string())?;
        }
        let _ = base;
    }
    Ok(())
}

fn local_storage_export(state: &AppState, id: &str, path: &str) -> Result<Value, String> {
    let dir = state.dirs.profiledata().join(id);
    if !dir.is_dir() { return Err("profile data folder not found".into()); }
    let dirs = storage_dirs(&dir);
    if dirs.is_empty() { return Err("this profile has no local/session storage yet".into()); }
    let out = PathBuf::from(path);
    let parent = out.parent().ok_or("path has no parent")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(fs::File::create(&out).map_err(|e| e.to_string())?);
    for sub in &dirs { zip_dir(&mut zip, &dir, sub, &dir)?; }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(json!({"ok": true, "file": out.display().to_string(), "dirs": dirs.len()}))
}

fn local_storage_import(state: &AppState, id: &str, path: &str) -> Result<Value, String> {
    let target = state.dirs.profiledata().join(id);
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let rel = safe_zip_path(entry.name())?;
        let out = target.join(rel);
        if entry.is_dir() { fs::create_dir_all(&out).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = out.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut to = fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut to).map_err(|e| e.to_string())?;
    }
    Ok(json!({"ok": true, "entries": zip.len()}))
}

fn safe_zip_path(path: &str) -> Result<PathBuf, String> {
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') { return Err(format!("unsafe path: {path}")); }
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        match part { "" | "." => {}, ".." => return Err(format!("unsafe path: {path}")), _ => out.push(part) }
    }
    if out.as_os_str().is_empty() || out.components().any(|c| !matches!(c, Component::Normal(_))) { return Err(format!("unsafe path: {path}")); }
    Ok(out)
}

fn call_tool(app: &AppHandle, name: &str, args: &Value) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let _ = active_guard_ok; // concurrency is enforced before spawning; keep helper referenced
    match name {
        "profiles_list" => Ok(serde_json::to_value(commands::list_views(&state)?).map_err(|e| e.to_string())?),
        "profiles_get" => profile(app, &s(args, "id")?),
        "profiles_create" => Ok(serde_json::to_value(commands::profiles_create(state, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "profiles_update" => update(app, &s(args, "id")?, obj(args, "data")?),
        "profiles_delete" => commands::profiles_delete(app.clone(), state, s(args, "id")?, opt_bool(args, "data"), opt_bool(args, "purge")),
        "profiles_duplicate" => Ok(serde_json::to_value(commands::profiles_duplicate(state, s(args, "id")?, opt_bool(args, "data"))?).map_err(|e| e.to_string())?),
        "profiles_start" => commands::profiles_start(app.clone(), state, s(args, "id")?, opt_s(args, "password")),
        "profiles_stop" => commands::profiles_stop(state, s(args, "id")?),
        "profiles_running" => {
            let list = commands::list_views(&state)?;
            let running: Vec<Value> = list.into_iter().filter(|p| p.running)
                .filter_map(|p| serde_json::to_value(p).ok()).collect();
            Ok(json!({"running": running, "count": running.len()}))
        }
        "profiles_set_status" => update(app, &s(args, "id")?, json!({"statusId": opt_s(args, "status_id").unwrap_or_default()})),
        "profiles_notes_get" => {
            let p = profile(app, &s(args, "id")?)?;
            Ok(json!({"notes": p.get("notes"), "notesColor": p.get("notesColor"), "notesStyle": p.get("notesStyle")}))
        }
        "profiles_notes_set" => {
            let mut data = Map::new();
            data.insert("notes".into(), Value::String(opt_s(args, "notes").unwrap_or_default()));
            if let Some(v) = opt_s(args, "notes_color") { data.insert("notesColor".into(), Value::String(v)); }
            if let Some(v) = opt_s(args, "notes_style") { data.insert("notesStyle".into(), Value::String(v)); }
            update(app, &s(args, "id")?, Value::Object(data))
        }
        "profiles_tags_add" => set_tags(app, &s(args, "id")?, &str_list(args, "tags")?, true),
        "profiles_tags_remove" => set_tags(app, &s(args, "id")?, &str_list(args, "tags")?, false),
        "profiles_access_get" => {
            let p = profile(app, &s(args, "id")?)?;
            Ok(json!({"id": p.get("id"), "passwordProtected": p.get("passwordProtected"), "running": p.get("running")}))
        }
        "profiles_cookies_export" => Ok(serde_json::to_value(commands::cookies_export(state, s(args, "id")?)?).map_err(|e| e.to_string())?),
        "profiles_cookies_import" => commands::cookies_import(state, s(args, "id")?, s(args, "file")?),
        "profiles_local_storage_export" => local_storage_export(&state, &s(args, "id")?, &s(args, "path")?),
        "profiles_local_storage_import" => local_storage_import(&state, &s(args, "id")?, &s(args, "path")?),

        "proxies_list" => Ok(serde_json::to_value(commands::proxies_list(state)).map_err(|e| e.to_string())?),
        "proxies_get" => {
            let id = s(args, "id")?;
            let list = commands::proxies_list(state);
            let p = list.into_iter().find(|p| p.id == id).ok_or("proxy not found")?;
            Ok(serde_json::to_value(p).map_err(|e| e.to_string())?)
        }
        "proxies_create" => Ok(serde_json::to_value(commands::proxies_create(state, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "proxies_update" => Ok(serde_json::to_value(commands::proxies_update(state, s(args, "id")?, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "proxies_delete" => commands::proxies_delete(state, s(args, "id")?),
        "proxies_check" => Ok(serde_json::to_value(commands::proxies_check(state, s(args, "id")?)?).map_err(|e| e.to_string())?),
        "proxies_change_ip" => commands::proxies_repin(state, s(args, "id")?),

        "folders_list" => Ok(serde_json::to_value(commands::folders_list(state)).map_err(|e| e.to_string())?),
        "folders_create" => Ok(serde_json::to_value(commands::folders_create(state, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "folders_update" => {
            let id = s(args, "id")?;
            let data = obj(args, "data")?;
            let _g = state.g();
            let mut list: Vec<Folder> = read_json(&state.dirs.folders());
            let folder = list.iter_mut().find(|f| f.id == id).ok_or("folder not found")?;
            if let Some(name) = data.get("name").and_then(Value::as_str) { folder.name = name.trim().chars().take(80).collect(); }
            let out = folder.clone();
            write_json(&state.dirs.folders(), &list)?;
            Ok(serde_json::to_value(out).map_err(|e| e.to_string())?)
        }
        "folders_delete" => commands::folders_delete(state, s(args, "id")?),
        "folders_attach" => update(app, &s(args, "profile_id")?, json!({"folderId": s(args, "folder_id")?})),
        "folders_detach" => update(app, &s(args, "profile_id")?, json!({"folderId": ""})),
        "folders_reorder" => {
            let ids = str_list(args, "ids")?;
            let _g = state.g();
            let mut list: Vec<Folder> = read_json(&state.dirs.folders());
            let mut ordered = Vec::new();
            for id in &ids { if let Some(i) = list.iter().position(|f| &f.id == id) { ordered.push(list.remove(i)); } }
            ordered.extend(list);
            write_json(&state.dirs.folders(), &ordered)?;
            Ok(serde_json::to_value(&ordered).map_err(|e| e.to_string())?)
        }
        "statuses_list" => Ok(serde_json::to_value(commands::statuses_list(state)).map_err(|e| e.to_string())?),
        "statuses_create" => Ok(serde_json::to_value(commands::statuses_create(state, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "statuses_update" => Ok(serde_json::to_value(commands::statuses_update(state, s(args, "id")?, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "statuses_delete" => commands::statuses_delete(state, s(args, "id")?),
        "statuses_attach" => update(app, &s(args, "profile_id")?, json!({"statusId": s(args, "status_id")?})),
        "statuses_detach" => update(app, &s(args, "profile_id")?, json!({"statusId": ""})),
        "tags_list" => {
            let list = commands::list_views(&state)?;
            let mut tags: Vec<String> = list.into_iter().flat_map(|p| {
                p.p.tags.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect::<Vec<_>>()
            }).collect();
            tags.sort(); tags.dedup();
            Ok(json!(tags))
        }

        "bookmarks_list" => Ok(serde_json::to_value(commands::library_list(state, "bookmarks".into())?).map_err(|e| e.to_string())?),
        "bookmarks_create" => Ok(serde_json::to_value(commands::library_create(state, "bookmarks".into(), obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "bookmarks_update" => Ok(serde_json::to_value(commands::library_update(state, "bookmarks".into(), s(args, "id")?, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "bookmarks_delete" => commands::library_delete(state, "bookmarks".into(), s(args, "id")?),
        "homepages_list" => Ok(serde_json::to_value(commands::library_list(state, "homepages".into())?).map_err(|e| e.to_string())?),
        "homepages_create" => Ok(serde_json::to_value(commands::library_create(state, "homepages".into(), obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "homepages_update" => Ok(serde_json::to_value(commands::library_update(state, "homepages".into(), s(args, "id")?, obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "homepages_delete" => commands::library_delete(state, "homepages".into(), s(args, "id")?),
        "extensions_list" => Ok(serde_json::to_value(commands::library_list(state, "extensions".into())?).map_err(|e| e.to_string())?),
        "extensions_add" => Ok(serde_json::to_value(commands::library_create(state, "extensions".into(), obj(args, "data")?)?).map_err(|e| e.to_string())?),
        "extensions_delete" => commands::library_delete(state, "extensions".into(), s(args, "id")?),

        "engines_list" => Ok(serde_json::to_value(commands::engines_list(state)).map_err(|e| e.to_string())?),
        "engines_provision" => Ok(serde_json::to_value(commands::engines_provision(app.clone(), state, s(args, "engine")?)?).map_err(|e| e.to_string())?),
        "settings_get" => Ok(serde_json::to_value(commands::settings_get(state)).map_err(|e| e.to_string())?),
        "quick_preset_list" => {
            let s = commands::settings_get(state);
            Ok(json!({"presets": s.quick_presets, "selectedId": s.quick_preset_id}))
        }
        "quick_preset_select" => Ok(serde_json::to_value(commands::quick_preset_select(state, s(args, "id")?)?).map_err(|e| e.to_string())?),
        "profiles_quick_create" => Ok(serde_json::to_value(commands::profiles_quick_create(state, opt_s(args, "name"), opt_s(args, "folderId"))?).map_err(|e| e.to_string())?),
        "settings_set" => {
            let key = s(args, "key")?;
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            Ok(serde_json::to_value(commands::settings_set(app.clone(), state, key, value)?).map_err(|e| e.to_string())?)
        }
        "watchdog_state" => Ok(serde_json::to_value(commands::watchdog_state(state)).map_err(|e| e.to_string())?),
        "watchdog_repin" => commands::watchdog_repin(app.clone(), state),
        "diagnostics_export" => Ok(Value::String(commands::app_diagnostics(app.clone(), state)?)),

        "links_preview" => {
            let url = link_url(args)?;
            Ok(serde_json::to_value(commands::preview_link(&state, &url)?).map_err(|e| e.to_string())?)
        }
        "links_accept" => {
            let url = link_url(args)?;
            Ok(serde_json::to_value(commands::accept_link_view(app, &state, &url)?).map_err(|e| e.to_string())?)
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

fn schema(fields: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": fields, "required": required, "additionalProperties": false})
}
fn f(kind: &str, desc: &str) -> Value { json!({"type": kind, "description": desc}) }
fn arr(desc: &str) -> Value { json!({"type": "array", "items": {"type": "string"}, "description": desc}) }
fn data_field(desc: &str) -> Value { json!({"type": "object", "description": desc, "additionalProperties": true}) }

fn tool(name: &str, description: &str, input: Value) -> Value {
    json!({"name": name, "description": description, "inputSchema": input})
}

fn tools() -> Vec<Value> {
    let id = || f("string", "Profile ID");
    vec![
        tool("profiles_list", "List every profile with running and access state.", schema(json!({}), &[])),
        tool("profiles_get", "Get one profile.", schema(json!({"id": id()}), &["id"])),
        tool("profiles_create", "Create a profile. `data` is a partial profile (name, engine, tags, notes, …).", schema(json!({"data": data_field("Profile fields")}), &["data"])),
        tool("profiles_update", "Update fields on a profile; only supplied fields change.", schema(json!({"id": id(), "data": data_field("Profile fields to change")}), &["id", "data"])),
        tool("profiles_delete", "Move a profile to trash, or purge it. Defaults: data=true, purge=false.", schema(json!({"id": id(), "data": f("boolean", "Also move/delete its data folder"), "purge": f("boolean", "Skip the trash")}), &["id"])),
        tool("profiles_duplicate", "Duplicate a profile; data=true copies its browser folder.", schema(json!({"id": id(), "data": f("boolean", "Copy profile data")}), &["id"])),
        tool("profiles_start", "Launch a profile. Optional password for protected profiles.", schema(json!({"id": id(), "password": f("string", "Profile password")}), &["id"])),
        tool("profiles_stop", "Stop a running profile.", schema(json!({"id": id()}), &["id"])),
        tool("profiles_running", "List running profiles.", schema(json!({}), &[])),
        tool("profiles_set_status", "Set or clear (status_id=\"\") a profile status.", schema(json!({"id": id(), "status_id": f("string", "Status ID")}), &["id", "status_id"])),
        tool("profiles_notes_get", "Get notes, colour and style for a profile.", schema(json!({"id": id()}), &["id"])),
        tool("profiles_notes_set", "Set a profile note; colour/style optional.", schema(json!({"id": id(), "notes": f("string", "Note text"), "notes_color": f("string", "Note colour"), "notes_style": f("string", "Note style")}), &["id"])),
        tool("profiles_tags_add", "Add tags to a profile.", schema(json!({"id": id(), "tags": arr("Tags to add")}), &["id", "tags"])),
        tool("profiles_tags_remove", "Remove tags from a profile.", schema(json!({"id": id(), "tags": arr("Tags to remove")}), &["id", "tags"])),
        tool("profiles_access_get", "Get password-protection and running state.", schema(json!({"id": id()}), &["id"])),
        tool("profiles_cookies_export", "Export a cookie backup from the profile.", schema(json!({"id": id()}), &["id"])),
        tool("profiles_cookies_import", "Restore a named cookie backup into the profile.", schema(json!({"id": id(), "file": f("string", "Backup filename")}), &["id", "file"])),
        tool("profiles_local_storage_export", "Zip local/session storage and IndexedDB into an absolute path.", schema(json!({"id": id(), "path": f("string", "Output .zip path")}), &["id", "path"])),
        tool("profiles_local_storage_import", "Restore a local-storage zip into the profile.", schema(json!({"id": id(), "path": f("string", "Input .zip path")}), &["id", "path"])),

        tool("proxies_list", "List proxies.", schema(json!({}), &[])),
        tool("proxies_get", "Get one proxy.", schema(json!({"id": f("string", "Proxy ID")}), &["id"])),
        tool("proxies_create", "Create a proxy (name, type, host, port, login, password, changeUrl).", schema(json!({"data": data_field("Proxy fields")}), &["data"])),
        tool("proxies_update", "Update proxy fields.", schema(json!({"id": f("string", "Proxy ID"), "data": data_field("Proxy fields to change")}), &["id", "data"])),
        tool("proxies_delete", "Delete a proxy.", schema(json!({"id": f("string", "Proxy ID")}), &["id"])),
        tool("proxies_check", "Check a proxy exit and record the result.", schema(json!({"id": f("string", "Proxy ID")}), &["id"])),
        tool("proxies_change_ip", "Call the proxy change-IP URL and re-check it.", schema(json!({"id": f("string", "Proxy ID")}), &["id"])),

        tool("folders_list", "List folders.", schema(json!({}), &[])),
        tool("folders_create", "Create a folder.", schema(json!({"data": data_field("Folder fields")}), &["data"])),
        tool("folders_update", "Rename a folder.", schema(json!({"id": f("string", "Folder ID"), "data": data_field("Folder fields to change")}), &["id", "data"])),
        tool("folders_delete", "Delete a folder.", schema(json!({"id": f("string", "Folder ID")}), &["id"])),
        tool("folders_attach", "Put a profile in a folder.", schema(json!({"profile_id": id(), "folder_id": f("string", "Folder ID")}), &["profile_id", "folder_id"])),
        tool("folders_detach", "Remove a profile from its folder.", schema(json!({"profile_id": id()}), &["profile_id"])),
        tool("folders_reorder", "Reorder folders by an ID list.", schema(json!({"ids": arr("Folder IDs in order")}), &["ids"])),

        tool("statuses_list", "List statuses.", schema(json!({}), &[])),
        tool("statuses_create", "Create a status.", schema(json!({"data": data_field("Status fields")}), &["data"])),
        tool("statuses_update", "Update a status.", schema(json!({"id": f("string", "Status ID"), "data": data_field("Status fields to change")}), &["id", "data"])),
        tool("statuses_delete", "Delete a status.", schema(json!({"id": f("string", "Status ID")}), &["id"])),
        tool("statuses_attach", "Set a profile status.", schema(json!({"profile_id": id(), "status_id": f("string", "Status ID")}), &["profile_id", "status_id"])),
        tool("statuses_detach", "Clear a profile status.", schema(json!({"profile_id": id()}), &["profile_id"])),
        tool("tags_list", "List the distinct tags in use.", schema(json!({}), &[])),

        tool("bookmarks_list", "List bookmark library items.", schema(json!({}), &[])),
        tool("bookmarks_create", "Add a bookmark library item.", schema(json!({"data": data_field("Bookmark fields")}), &["data"])),
        tool("bookmarks_update", "Update a bookmark library item.", schema(json!({"id": f("string", "Item ID"), "data": data_field("Fields to change")}), &["id", "data"])),
        tool("bookmarks_delete", "Delete a bookmark library item.", schema(json!({"id": f("string", "Item ID")}), &["id"])),
        tool("homepages_list", "List homepage library items.", schema(json!({}), &[])),
        tool("homepages_create", "Add a homepage library item.", schema(json!({"data": data_field("Homepage fields")}), &["data"])),
        tool("homepages_update", "Update a homepage library item.", schema(json!({"id": f("string", "Item ID"), "data": data_field("Fields to change")}), &["id", "data"])),
        tool("homepages_delete", "Delete a homepage library item.", schema(json!({"id": f("string", "Item ID")}), &["id"])),
        tool("extensions_list", "List extension library items.", schema(json!({}), &[])),
        tool("extensions_add", "Add an extension library item.", schema(json!({"data": data_field("Extension fields")}), &["data"])),
        tool("extensions_delete", "Delete an extension library item.", schema(json!({"id": f("string", "Item ID")}), &["id"])),

        tool("engines_list", "List engines, pinned versions and provisioning state.", schema(json!({}), &[])),
        tool("engines_provision", "Download or repair an app-owned engine build.", schema(json!({"engine": f("string", "Engine ID")}), &["engine"])),
        tool("settings_get", "Get all settings.", schema(json!({}), &[])),
        tool("quick_preset_list", "List quick-profile presets and the selected preset id.", schema(json!({}), &[])),
        tool("quick_preset_select", "Select the preset used by profiles_quick_create.", schema(json!({"id": f("string", "Quick preset ID")}), &["id"])),
        tool("profiles_quick_create", "Create a profile from the selected quick preset; optional name and folderId override the preset.", schema(json!({"name": f("string", "Profile name override"), "folderId": f("string", "Folder ID override")}), &[])),
        tool("settings_set", "Set one validated setting key.", schema(json!({"key": f("string", "Setting key"), "value": {}}), &["key", "value"])),
        tool("watchdog_state", "Get VPN watchdog state.", schema(json!({}), &[])),
        tool("watchdog_repin", "Re-pin the configured Mullvad relay.", schema(json!({}), &[])),
        tool("diagnostics_export", "Write a diagnostics zip and return its path.", schema(json!({}), &[])),

        tool("links_preview", "Preview an antysnake://import link. Same validation, caps and sha256/HTTPS rules as the import dialog; writes nothing.", schema(json!({"url": f("string", "antysnake://import?… link")}), &["url"])),
        tool("links_accept", "Accept an antysnake://import link and return the created profile. Same checks as the dialog; no confirmation step.", schema(json!({"url": f("string", "antysnake://import?… link")}), &["url"])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_compare_is_constant_shape() {
        assert!(token_eq("abc", "abc"));
        assert!(!token_eq("abc", "abd"));
        assert!(!token_eq("abc", "ab"));
        assert!(token_eq("", ""));
    }

    #[test]
    fn rpc_errors_are_well_formed() {
        let parsed: Value = serde_json::from_str(&rpc_error(json!(7), -32601, "method not found")).unwrap();
        assert_eq!(parsed["jsonrpc"], "2.0");
        assert_eq!(parsed["id"], 7);
        assert_eq!(parsed["error"]["code"], -32601);
        let result: Value = serde_json::from_str(&rpc_result(json!(7), json!({"ok": true}))).unwrap();
        assert_eq!(result["result"]["ok"], true);
    }

    #[test]
    fn tool_table_has_unique_names_and_schemas() {
        let list = tools();
        let names: HashSet<&str> = list.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names.len(), list.len());
        assert!(list.iter().all(|t| t["inputSchema"]["type"] == "object" && !t["description"].as_str().unwrap_or("").is_empty()));
        assert!(names.contains("profiles_list") && names.contains("settings_set"));
        assert!(names.contains("links_preview") && names.contains("links_accept"));
        for name in ["quick_preset_list", "quick_preset_select", "profiles_quick_create"] {
            assert!(names.contains(name), "{name}");
        }
        for name in ["links_preview", "links_accept"] {
            let t = list.iter().find(|t| t["name"] == name).unwrap();
            assert_eq!(t["inputSchema"]["required"], json!(["url"]));
            assert_eq!(t["inputSchema"]["properties"]["url"]["type"], "string");
            assert_eq!(t["inputSchema"]["additionalProperties"], false);
        }
    }

    #[test]
    fn link_tools_share_the_dialog_parser_and_summary() {
        use base64::Engine;
        let prox = (0..10).map(|i| json!({
            "id": format!("p{i}"), "name": format!("proxy {i}"), "type": "socks5",
            "host": format!("10.0.0.{i}"), "port": 1080,
        })).collect::<Vec<_>>();
        let doc = json!({
            "v": 1,
            "profile": {"name": "MCP link", "engine": "firefox", "platform": "linux",
                        "proxyId": "p0", "timezone": "Europe/Berlin", "language": "de-DE"},
            "proxies": prox,
            "cookies": [{"host": ".example.com", "name": "sid", "value": "v", "path": "/"}],
            "localStorage": [{"origin": "https://example.com", "key": "k", "value": "v"}]
        });
        let url = format!("antysnake://import?data={}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(&doc).unwrap()));

        // The MCP wrapper only pulls the argument out; parsing and summarising are the same code.
        let via_mcp = link_url(&json!({"url": url.clone()})).unwrap();
        let (kind, doc) = crate::link::parse_url(&via_mcp).unwrap();
        let (direct_kind, direct_doc) = crate::link::parse_url(&url).unwrap();
        let via_tool = crate::link::summarize(&kind, &doc.unwrap());
        let direct = crate::link::summarize(&direct_kind, &direct_doc.unwrap());
        assert_eq!(via_tool, direct);
        assert_eq!((via_tool.proxy_count, via_tool.cookie_count, via_tool.storage_count), (10, 1, 1));
        assert_eq!(via_tool.proxy_hosts.len(), 8, "summary caps the host list");

        // Same HTTPS/sha256 rule and the same missing-argument error as the dialog backend.
        let sha = "a".repeat(64);
        let http = format!("antysnake://import?url=http%3A%2F%2Fexample.com%2Fa.zip&sha256={sha}");
        assert!(crate::link::parse_url(&link_url(&json!({"url": http})).unwrap()).unwrap_err().contains("https"));
        let bad_sha = "antysnake://import?url=https%3A%2F%2Fexample.com%2Fa.zip&sha256=abc";
        assert!(crate::link::parse_url(&link_url(&json!({"url": bad_sha})).unwrap()).unwrap_err().contains("64 hex"));
        assert_eq!(link_url(&json!({})).unwrap_err(), "url is required");
        assert_eq!(link_url(&json!({"url": 1})).unwrap_err(), "url is required");
    }

    #[test]
    fn quick_tool_helpers_follow_the_selected_preset() {
        let root = std::env::temp_dir().join(format!("gk-mcp-quick-{}", uuid::Uuid::new_v4().simple()));
        let st = AppState::new(root);
        st.dirs.ensure().unwrap();
        {
            let mut s = st.settings.lock().unwrap();
            s.quick_presets = vec![
                crate::model::QuickPreset { id: "a".into(), name: "A".into(), fields: Default::default() },
                crate::model::QuickPreset {
                    id: "b".into(), name: "B".into(),
                    fields: serde_json::json!({"engine": "firefox", "tags": "mcp"}).as_object().unwrap().clone(),
                },
            ];
            s.quick_preset_id = "b".into();
        }
        let p = commands::quick_create_profile(&st, Some("From MCP".into()), None).unwrap();
        assert_eq!((p.p.name.as_str(), p.p.engine.as_str(), p.p.tags.as_str()), ("From MCP", "firefox", "mcp"));
        commands::select_quick_preset(&st, "a").unwrap();
        assert_eq!(st.settings.lock().unwrap().quick_preset_id, "a");
        let _ = std::fs::remove_dir_all(st.dirs.root);
    }

    #[test]
    fn zip_paths_are_relative() {
        assert_eq!(safe_zip_path("a/b.txt").unwrap(), Path::new("a/b.txt"));
        assert!(safe_zip_path("../x").is_err());
        assert!(safe_zip_path("C:\\x").is_err());
    }
}
