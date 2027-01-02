#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engines;
mod import;
mod library;
mod link;
mod managed;
mod mcp;
mod model;
mod prefs;
mod rdp;
mod resources;
mod store;
mod validate;
mod vault;
mod vpn;

use commands::AppState;
use std::io::Write;
use tauri::{Emitter, Manager};

fn logs_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
        .map(|p| p.join("com.antysnake.app").join("logs"))
}

fn epoch_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn log_line(file: &str, text: &str) {
    if let Some(dir) = logs_dir() {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(file)) {
            let _ = writeln!(f, "[{}] {text}", epoch_secs());
        }
    }
}

/// Panic + startup log under the app data dir; both stay local.
fn install_logging() {
    let Some(dir) = logs_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let hook_path = dir.join("panic.log");
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&hook_path) {
            let _ = writeln!(f, "[{}] v{} {}: {} @ {:?}", epoch_secs(), env!("CARGO_PKG_VERSION"), std::env::consts::OS, info, info.location());
        }
    }));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("startup.log")) {
        let _ = writeln!(f, "[{}] start v{} {} {}", epoch_secs(), env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    }
}

/// WebView2 data (renderer localStorage) lives under %LOCALAPPDATA%\<identifier>; it is in use once
/// the window exists, so it is moved before the builder runs. Best effort, rename only.
fn migrate_local_webview_data() {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) else { return };
    let (old, new) = (local.join(store::LEGACY_ID), local.join("com.antysnake.app"));
    if old.is_dir() && !new.exists() { let _ = std::fs::rename(&old, &new); }
}

/// Bring the main window forward and focus it.
fn focus_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn main() {
    install_logging();
    migrate_local_webview_data();
    tauri::Builder::default()
        // Must stay first: a second launch is detected before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            log_line("link.log", &format!("second instance argv={argv:?}"));
            focus_main(app);
            if let Some(url) = link::extract_url(&argv) {
                log_line("link.log", &format!("forwarding {url}"));
                link::set_pending(url.clone());
                let _ = app.emit("link-open", url);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            managed::validate_manifest()?;
            // Portable installs have no NSIS registration: make the scheme point at this exe.
            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = app.deep_link().register_all();
            }
            let root = app.path().app_data_dir()?;
            let legacy = root.parent().map(|p| p.join(store::LEGACY_ID));
            let migrated = match &legacy {
                Some(old) => match store::migrate_legacy(old, &root) {
                    Ok(how) => how.map(|h| (h, old.clone())),
                    Err(e) => { eprintln!("legacy data migration failed: {e}"); None }
                },
                None => None,
            };
            let mut state = AppState::new(root);
            state.resources = app.path().resource_dir().unwrap_or_default();
            state.dirs.ensure()?;
            *state.settings.lock().unwrap() = {
                let mut s: model::Settings = store::read_json(&state.dirs.settings());
                commands::normalize_quick_presets(&mut s);
                s
            };
            rdp::sweep_tmp(&state.dirs.rdp_tmp(), None);
            let _ = std::fs::remove_dir_all(state.dirs.link_tmp());
            let _ = std::fs::create_dir_all(state.dirs.link_tmp());
            let mut notifs: Vec<model::Notif> = store::read_json(&state.dirs.notifications());
            if notifs.len() > commands::NOTIFY_CAP { notifs.drain(..notifs.len() - commands::NOTIFY_CAP); }
            *state.notifs.lock().unwrap() = notifs;
            for kind in validate::LIB_KINDS { library::ensure_seeded(&state.dirs, kind); }
            *state.watchdog.lock().unwrap() = {
                let s = state.settings.lock().unwrap();
                model::Wdog {
                    provider: s.vpn_provider.clone(),
                    expected: s.watchdog_expected_city.clone(),
                    auto_repin: s.watchdog_auto_repin_relay,
                    auto_repin_proxy: s.watchdog_auto_repin_proxy,
                    check: s.watchdog_check,
                    ..Default::default()
                }
            };
            app.manage(state);
            {
                let st = app.state::<AppState>();
                if let Some(url) = link::extract_url(std::env::args()) {
                    link::set_pending(url);
                }
                if st.settings.lock().unwrap().mcp_enabled {
                    if let Err(e) = mcp::ensure_token(&st).and_then(|_| mcp::start(app.handle())) {
                        st.mcp.lock().unwrap().last_error = e;
                    }
                }
            }
            if let Some((how, old)) = migrated { commands::note_migration(app.handle(), how, &old); }
            commands::spawn_watchdog(app.handle().clone());
            commands::spawn_resource_monitor(app.handle().clone());
            commands::cleanup_managed_versions(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::profiles_list,
            commands::profiles_create,
            commands::profiles_update,
            commands::profiles_delete,
            commands::profiles_duplicate,
            commands::profiles_start,
            commands::profiles_stop,
            commands::profiles_stop_all,
            commands::profiles_password,
            commands::profiles_open_folder,
            commands::profiles_log,
            commands::profiles_size,
            commands::profiles_import,
            commands::proxies_list,
            commands::proxies_create,
            commands::proxies_update,
            commands::proxies_delete,
            commands::proxies_check,
            commands::proxies_repin,
            commands::statuses_list,
            commands::statuses_create,
            commands::statuses_update,
            commands::statuses_delete,
            commands::folders_list,
            commands::folders_create,
            commands::folders_delete,
            commands::settings_get,
            commands::settings_set,
            commands::quick_preset_list,
            commands::quick_preset_select,
            commands::quick_preset_rename,
            commands::quick_preset_delete,
            commands::quick_preset_create,
            commands::quick_preset_save,
            commands::profiles_quick_create,
            commands::mcp_status,
            commands::mcp_regenerate_token,
            commands::clear_everything,
            commands::watchdog_state,
            commands::watchdog_repin,
            commands::notifications_list,
            commands::notifications_read,
            commands::notifications_dismiss,
            commands::app_info,
            commands::app_diagnostics,
            commands::engines_list,
            commands::engines_provision,
            commands::engines_import_pack,
            commands::relays_list,
            commands::rdp_list,
            commands::rdp_create,
            commands::rdp_update,
            commands::rdp_delete,
            commands::rdp_open,
            commands::rdp_check,
            commands::templates_list,
            commands::templates_delete,
            commands::profiles_save_template,
            commands::profiles_from_template,
            commands::profiles_apply_template,
            commands::library_list,
            commands::library_create,
            commands::library_update,
            commands::library_delete,
            commands::library_match,
            commands::trash_list,
            commands::trash_restore,
            commands::trash_purge,
            commands::history_list,
            commands::history_clear,
            commands::cookies_backups,
            commands::cookies_export,
            commands::cookies_import,
            commands::archive_list,
            commands::archive_export,
            commands::archive_import,
            commands::link_preview,
            commands::link_accept,
            commands::link_pending
        ])
        .run(tauri::generate_context!())
        .expect("error while running app");
}
