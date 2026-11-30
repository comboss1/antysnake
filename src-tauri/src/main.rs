#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engines;
mod import;
mod library;
mod managed;
mod model;
mod prefs;
mod rdp;
mod resources;
mod store;
mod validate;
mod vault;
mod vpn;

use commands::AppState;
use tauri::Manager;

/// WebView2 data (renderer localStorage) lives under %LOCALAPPDATA%\<identifier>; it is in use once
/// the window exists, so it is moved before the builder runs. Best effort, rename only.
fn migrate_local_webview_data() {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) else { return };
    let (old, new) = (local.join(store::LEGACY_ID), local.join("com.antysnake.app"));
    if old.is_dir() && !new.exists() { let _ = std::fs::rename(&old, &new); }
}

fn main() {
    migrate_local_webview_data();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let root = app.path().app_data_dir()?;
            let legacy = root.parent().map(|p| p.join(store::LEGACY_ID));
            let migrated = match &legacy {
                Some(old) => match store::migrate_legacy(old, &root) {
                    Ok(how) => how.map(|h| (h, old.clone())),
                    Err(e) => { eprintln!("legacy data migration failed: {e}"); None }
                },
                None => None,
            };
            let state = AppState::new(root);
            state.dirs.ensure()?;
            *state.settings.lock().unwrap() = store::read_json(&state.dirs.settings());
            rdp::sweep_tmp(&state.dirs.rdp_tmp(), None);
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
            commands::clear_everything,
            commands::watchdog_state,
            commands::watchdog_repin,
            commands::notifications_list,
            commands::notifications_read,
            commands::notifications_dismiss,
            commands::app_info,
            commands::engines_list,
            commands::engines_provision,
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
            commands::archive_import
        ])
        .run(tauri::generate_context!())
        .expect("error while running app");
}
