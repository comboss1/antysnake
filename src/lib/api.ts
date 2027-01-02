import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  ArchiveItem, Engine, EngineInfo, ImportSummary, Relay, RdpServer, CookieBackup, Folder, HistoryEvent, LibKind, LibraryItem, NotificationItem,
  Profile, ProfileTemplate, Proxy, Settings, Status, Template, TrashItem, Watchdog, LinkSummary, QuickPreset,
} from "../types";
import { mock } from "./mock";

const T = (() => {
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) return null;
  return mock; // browser preview without the shell
})();

function call<R>(command: string, args?: Record<string, unknown>): Promise<R> {
  if (T) return T.call<R>(command, args);
  return invoke<R>(command, args);
}

export const onEvent = <P>(name: string, cb: (payload: P) => void) => {
  if (T) return T.listen<P>(name, cb);
  return listen<P>(name, (e) => cb(e.payload));
};

export const api = {
  profiles: () => call<Profile[]>("profiles_list"),
  createProfile: (data: Partial<Profile>) => call<Profile>("profiles_create", { data }),
  updateProfile: (id: string, data: Partial<Profile>) => call<Profile>("profiles_update", { id, data }),
  deleteProfile: (id: string, data = true, purge = false) => call<{ ok: boolean }>("profiles_delete", { id, data, purge }),
  duplicateProfile: (id: string, data = false) => call<Profile>("profiles_duplicate", { id, data }),
  startProfile: (id: string, password?: string) => call<{ ok: boolean; note?: string }>("profiles_start", { id, password }),
  stopProfile: (id: string) => call<{ ok: boolean }>("profiles_stop", { id }),
  stopAll: () => call<{ stopped: number; failed: number }>("profiles_stop_all"),
  setPassword: (id: string, password: string, current?: string) => call<Profile>("profiles_password", { id, password, current }),
  openFolder: (id: string) => call<void>("profiles_open_folder", { id }),
  profileLog: (id: string) => call<string>("profiles_log", { id }),
  profileSize: (id: string) => call<number>("profiles_size", { id }),

  fromTemplate: (templateId: string, name: string) => call<Profile>("profiles_from_template", { templateId, name }),
  saveAsTemplate: (id: string, name: string) => call<Template>("profiles_save_template", { id, name }),

  proxies: () => call<Proxy[]>("proxies_list"),
  createProxy: (data: Partial<Proxy>) => call<Proxy>("proxies_create", { data }),
  updateProxy: (id: string, data: Partial<Proxy>) => call<Proxy>("proxies_update", { id, data }),
  deleteProxy: (id: string) => call<{ ok: boolean }>("proxies_delete", { id }),
  checkProxy: (id: string) => call<Proxy["lastCheck"]>("proxies_check", { id }),
  repinProxy: (id: string) => call<{ ok: boolean; ip: string }>("proxies_repin", { id }),

  statuses: () => call<Status[]>("statuses_list"),
  createStatus: (data: Partial<Status>) => call<Status>("statuses_create", { data }),
  updateStatus: (id: string, data: Partial<Status>) => call<Status>("statuses_update", { id, data }),
  deleteStatus: (id: string) => call<{ ok: boolean }>("statuses_delete", { id }),

  folders: () => call<Folder[]>("folders_list"),
  createFolder: (data: Partial<Folder>) => call<Folder>("folders_create", { data }),
  deleteFolder: (id: string) => call<{ ok: boolean }>("folders_delete", { id }),

  templates: () => call<Template[]>("templates_list"),
  deleteTemplate: (id: string) => call<{ ok: boolean }>("templates_delete", { id }),

  libraries: (kind: LibKind) => call<LibraryItem[]>("library_list", { kind }),
  createLibraryItem: (kind: LibKind, data: Partial<LibraryItem>) => call<LibraryItem>("library_create", { kind, data }),
  updateLibraryItem: (kind: LibKind, id: string, data: Partial<LibraryItem>) => call<LibraryItem>("library_update", { kind, id, data }),
  deleteLibraryItem: (kind: LibKind, id: string) => call<{ ok: boolean }>("library_delete", { kind, id }),
  libraryMatch: (mainWebsite: string) => call<Record<LibKind, LibraryItem[]>>("library_match", { mainWebsite }),

  trash: () => call<TrashItem[]>("trash_list"),
  restore: (id: string) => call<Profile>("trash_restore", { id }),
  purge: (id: string) => call<{ ok: boolean }>("trash_purge", { id }),

  history: (profile?: string, limit = 100) => call<HistoryEvent[]>("history_list", { profile, limit }),
  clearHistory: () => call<{ ok: boolean }>("history_clear"),

  cookieBackups: (id: string) => call<CookieBackup[]>("cookies_backups", { id }),
  exportCookies: (id: string) => call<CookieBackup>("cookies_export", { id }),
  importCookies: (id: string, file: string) => call<{ ok: boolean }>("cookies_import", { id, file }),

  archives: () => call<ArchiveItem[]>("archive_list"),
  exportArchive: (id: string, data = false) => call<ArchiveItem>("archive_export", { id, data }),
  importArchive: (file: string, dir?: string) => call<Profile>("archive_import", { file, dir }),
  linkPreview: (url: string) => call<LinkSummary>("link_preview", { url }),
  linkAccept: (url: string) => call<Profile>("link_accept", { url }),
  linkPending: () => call<string | null>("link_pending"),

  settings: () => call<Settings>("settings_get"),
  quickPresets: () => call<{ presets: QuickPreset[]; selectedId: string }>("quick_preset_list"),
  selectQuickPreset: (id: string) => call<Settings>("quick_preset_select", { id }),
  renameQuickPreset: (id: string, name: string) => call<Settings>("quick_preset_rename", { id, name }),
  deleteQuickPreset: (id: string) => call<Settings>("quick_preset_delete", { id }),
  createQuickPreset: (from?: string) => call<Settings>("quick_preset_create", { from }),
  saveQuickPreset: (profileId: string, name: string) => call<Settings>("quick_preset_save", { profileId, name }),
  quickCreateProfile: (name?: string, folderId?: string) => call<Profile>("profiles_quick_create", { name, folderId }),
  mcpStatus: () => call<import("../types").McpStatus>("mcp_status"),
  regenerateMcpToken: () => call<{ ok: boolean; token: string }>("mcp_regenerate_token"),
  clearEverything: () => call<{ ok: boolean }>("clear_everything"),
  setSetting: <K extends keyof Settings>(key: K, value: Settings[K]) => call<Settings>("settings_set", { key, value }),

  watchdog: () => call<Watchdog>("watchdog_state"),
  repin: () => call<{ ok: boolean; output: string }>("watchdog_repin"),

  notifications: () => call<NotificationItem[]>("notifications_list"),
  readNotifications: (id?: string) => call<{ ok: boolean }>("notifications_read", { id }),
  dismissNotification: (id: string) => call<{ ok: boolean }>("notifications_dismiss", { id }),

  applyTemplate: (id: string, templateId: string) => call<Profile>("profiles_apply_template", { id, templateId }),

  engines: () => call<EngineInfo[]>("engines_list"),
  provisionEngine: (engine: Engine) => call<EngineInfo>("engines_provision", { engine }),
  importEnginePack: (path: string) => call<{ imported: number; skipped: number; errors: string[] }>("engines_import_pack", { path }),

  rdp: () => call<RdpServer[]>("rdp_list"),
  createRdp: (data: Partial<RdpServer> & { password?: string }) => call<RdpServer>("rdp_create", { data }),
  updateRdp: (id: string, data: Partial<RdpServer> & { password?: string }) => call<RdpServer>("rdp_update", { id, data }),
  deleteRdp: (id: string) => call<{ ok: boolean }>("rdp_delete", { id }),
  openRdp: (id: string) => call<{ ok: boolean }>("rdp_open", { id }),
  checkRdp: (id: string) => call<{ ok: boolean; error?: string; ms?: number }>("rdp_check", { id }),
  relays: () => call<Relay[]>("relays_list"),
  importProfiles: (source: "dolphin" | "octo" | "generic", file: string, dryRun = false) =>
    call<ImportSummary>("profiles_import", { source, file, dryRun }),
  appInfo: () => call<{ version: string; dataDir: string }>("app_info"),
  exportDiagnostics: () => call<string>("app_diagnostics"),
};
