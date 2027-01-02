/** Browser-preview mock (no Tauri shell): lets the UI run in plain Chromium for design work. */
import type { EngineInfo, Folder, HistoryEvent, ImportSummary, LibraryItem, NotificationItem, Profile, Proxy, RdpServer, Relay, Settings, Status, Template, TrashItem } from "../types";

const R0 = { ramCapMb: 0, cpuCapPct: 0, netKbps: 0 };
const FP0 = {
  canvasMode: "noise", webglMode: "noise", webgpuMode: "real", clientRectsMode: "noise", audioMode: "noise",
  mediaDevices: "2/2/1", geolocation: "auto", latitude: "", longitude: "", cpuArch: "x86_64",
} as const;
let profiles: Profile[] = [
  { id: "a1", name: "crypto-enus", tags: "crypto,main", notes: "en-US door only", notesColor: "green", notesStyle: "text", mainWebsite: "crypto", platform: "windows", engine: "mullvad", launchMode: "direct", homepage: "https://crypto.com/us", proxyId: "", persistCookies: true, webrtc: "auto", dnt: false, timezone: "", language: "en-US", cpu: "", memory: "", screenW: 1920, screenH: 1080, webglVendor: "", webglRenderer: "", mac: "", deviceName: "", statusId: "s1", folderId: "f1", ...R0, ...FP0, passwordProtected: true, running: true, lastStart: "28.11 19:02" },
  { id: "a2", name: "myx-http-ny", tags: "myx", notes: "residential HTTP, captcha-prone", notesColor: "orange", notesStyle: "text", mainWebsite: "crypto", platform: "windows", engine: "camoufox", launchMode: "direct", homepage: "https://crypto.com/us", proxyId: "p1", persistCookies: true, webrtc: "auto", dnt: false, timezone: "", language: "en-US", cpu: "", memory: "", screenW: 1920, screenH: 1080, webglVendor: "", webglRenderer: "", mac: "", deviceName: "", statusId: "s2", folderId: "f1", ...R0, ...FP0, ramCapMb: 2048, passwordProtected: false, running: false, lastStart: "27.11 14:12" },
  { id: "a3", name: "osint-reader", tags: "research", notes: "", notesColor: "gray", notesStyle: "text", mainWebsite: "google", platform: "windows", engine: "camoufox", launchMode: "playwright", homepage: "", proxyId: "p2", persistCookies: false, webrtc: "disable", dnt: true, timezone: "", language: "", cpu: "", memory: "", screenW: 1440, screenH: 900, webglVendor: "", webglRenderer: "", mac: "", deviceName: "", statusId: "", folderId: "f2", ...R0, ...FP0, passwordProtected: false, running: false },
];

const base = profiles[1];
profiles = [
  ...profiles,
  { ...base, id: "a4", name: "fb-ads-uk-02", tags: "ads,fb", notes: "BM verified", notesColor: "blue", mainWebsite: "facebook", engine: "mullvad", proxyId: "p1", statusId: "s1", folderId: "", running: false, lastStart: "26.11 09:41", passwordProtected: false },
  { ...base, id: "a5", name: "tiktok-shop-us", tags: "tiktok,shop", notes: "", notesColor: "gray", mainWebsite: "tiktok", engine: "chrome", ramCapMb: 0, cpuCapPct: 50, netKbps: 512, proxyId: "", statusId: "s3", folderId: "", running: false, lastStart: "21.11 22:10", passwordProtected: false },
  { ...base, id: "a6", name: "vk-research", tags: "", notes: "read only", notesColor: "gray", mainWebsite: "vk", engine: "brave", ramCapMb: 0, proxyId: "p2", statusId: "", folderId: "f2", running: false, lastStart: undefined, passwordProtected: false },
];
let proxies: Proxy[] = [
  { id: "p1", name: "myx http NY", type: "http", host: "residential.gold.myx.services", port: 10000, login: "user-session-abc", lastCheck: { ok: true, ip: "108.27.72.150", city: "Yonkers", org: "Verizon", when: "28.11 18:55" } },
  { id: "p2", name: "myx socks PA", type: "socks5", host: "residential.gold.myx.services", port: 11000, login: "user-asn-27364", lastCheck: { ok: false, error: "timeout", when: "28.11 18:40" } },
];
let statuses: Status[] = [{ id: "s1", name: "Warming", color: "green" }, { id: "s2", name: "Needs review", color: "orange" }, { id: "s3", name: "Banned", color: "red" }];
let folders: Folder[] = [{ id: "f1", name: "Crypto" }, { id: "f2", name: "Research" }];
const id = () => Math.random().toString(36).slice(2, 10);
const now = () => Math.floor(Date.now() / 1000);
let library: LibraryItem[] = [
  { id: "l1", kind: "bookmarks", name: "Crypto.com exchange", url: "https://crypto.com/exchange", mainWebsite: "crypto", order: 0 },
  { id: "l2", kind: "bookmarks", name: "Crypto.com help", url: "https://help.crypto.com", mainWebsite: "crypto", order: 1 },
  { id: "l3", kind: "bookmarks", name: "Ads manager", url: "https://adsmanager.facebook.com", mainWebsite: "facebook", order: 2 },
  { id: "l4", kind: "bookmarks", name: "Whoer", url: "https://whoer.net", mainWebsite: "all", order: 3 },
  { id: "l5", kind: "homepages", name: "Crypto.com US", url: "https://crypto.com/us", mainWebsite: "crypto", order: 0 },
  { id: "l6", kind: "homepages", name: "Google", url: "https://www.google.com", mainWebsite: "google", order: 1 },
  { id: "l7", kind: "extensions", name: "uBlock Origin", url: "https://chromewebstore.google.com/detail/cjpalhdlnbpafiamejdnhcphjbkeiagm", mainWebsite: "all", order: 0 },
];
let trash: TrashItem[] = [
  { id: "t1", name: "old-crypto-eu", deletedAt: now() - 3600 * 26, dataKept: true },
  { id: "t2", name: "temp-checker", deletedAt: now() - 3600 * 3, dataKept: false },
];
let history: HistoryEvent[] = [
  { id: "h1", ts: now() - 120, kind: "start", profileId: "a1", profileName: "crypto-enus", detail: "Launched (mullvad, direct)" },
  { id: "h2", ts: now() - 900, kind: "proxy_check", profileName: "myx http NY", detail: "OK · Yonkers · Verizon" },
  { id: "h3", ts: now() - 3600, kind: "stop", profileId: "a2", profileName: "myx-http-ny", detail: "Stopped after 42 min" },
  { id: "h4", ts: now() - 7200, kind: "update", profileId: "a2", profileName: "myx-http-ny", detail: "Proxy changed to myx http NY" },
  { id: "h5", ts: now() - 86400, kind: "create", profileId: "a3", profileName: "osint-reader", detail: "Created from template" },
  { id: "h6", ts: now() - 90000, kind: "delete", profileName: "old-crypto-eu", detail: "Moved to trash (data kept)" },
];
let templates: Template[] = [
  { id: "tp1", name: "Windows · en-US 1080p", fields: { platform: "windows", language: "en-US", screenW: 1920, screenH: 1080 } },
  { id: "tp2", name: "Mac M-series · Camoufox", fields: { platform: "macos_arm", engine: "camoufox", cpuArch: "arm64", screenW: 1440, screenH: 900, canvasMode: "noise", webglMode: "noise", audioMode: "noise", mediaDevices: "1/1/1" } },
];
let notifications: NotificationItem[] = [
  { id: "n1", level: "info", title: "Exit re-pinned to us-nyc-wg-003", detail: "Watchdog moved the relay back to New York.", ts: Date.now() / 1000 - 300, read: false },
  { id: "n2", level: "warn", title: "Proxy myx socks PA timed out", detail: "Last check failed after 10 s.", ts: Date.now() / 1000 - 3000, read: false },
  { id: "n3", level: "success", title: "Cookies exported for crypto-enus", ts: Date.now() / 1000 - 86400, read: true },
];
let settings: Settings = {
  watchdog_check: true, watchdog_auto_repin_relay: false, watchdog_auto_repin_proxy: false, one_profile_at_a_time: false, theme: "dark", vpn_provider: "off",
  ram_cap_mb: 0, cpu_cap_pct: 0, net_kbps: 0, encrypt_profiles: false,
  watchdog_expected_city: "New York", watchdog_pin: "us-nyc-wg-003",
  mcp_enabled: false, mcp_port: 28772, mcp_token: "a".repeat(64),
  quick_presets: [{ id: "default", name: "Default", fields: {} }], quick_preset_id: "default",
};
const engines: EngineInfo[] = [
  { id: "mullvad", label: "Mullvad Browser (managed)", family: "firefox", available: true, managed: true, provisioned: true, version: "16.0.3", sizeBytes: 283_000_000, path: "C:/Users/you/AppData/Roaming/com.antysnake.app/engines/mullvad/16.0.3/mullvadbrowser.exe" },
  { id: "camoufox", label: "Camoufox (managed, spoofed)", family: "firefox", available: true, managed: true, provisioned: false, version: "159.0-beta.43", sizeBytes: 0 },
  { id: "chrome", label: "Google Chrome (managed)", family: "chromium", available: true, managed: true, provisioned: true, version: "158.0.8127.88", sizeBytes: 531_000_000 },
  { id: "chromium", label: "Chromium (managed)", family: "chromium", available: true, managed: true, provisioned: false, version: "r1758218", sizeBytes: 0 },
  { id: "brave", label: "Brave (managed)", family: "chromium", available: true, managed: true, provisioned: false, version: "1.100.59", sizeBytes: 0 },
  { id: "firefox", label: "Firefox (managed)", family: "firefox", available: true, managed: true, provisioned: false, version: "161.0", sizeBytes: 0 },
  { id: "custom", label: "Custom executable…", family: "firefox", available: true, managed: false, provisioned: false, sizeBytes: 0 },
];
let rdp: RdpServer[] = [
  { id: "r1", name: "NY workstation", host: "203.0.113.24", port: 3389, username: "Administrator", tags: "crypto,us", notes: "Windows Server 2022 · residential ISP", hasPassword: true, lastOpen: "28.11 17:40" },
  { id: "r2", name: "Hetzner jump box", host: "rdp.example.net", port: 3390, username: "ops", tags: "infra", notes: "", hasPassword: false },
];
const rdpPublic = (r: RdpServer & { password?: string }) => { const { password: _pw, ...rest } = r; return rest as RdpServer; };
const relays: Relay[] = [
  ["us-nyc-wg-001", "New York, NY", "USA"], ["us-nyc-wg-002", "New York, NY", "USA"], ["us-nyc-wg-003", "New York, NY", "USA"],
  ["us-chi-wg-101", "Chicago, IL", "USA"], ["us-lax-wg-201", "Los Angeles, CA", "USA"], ["us-mia-wg-001", "Miami, FL", "USA"],
  ["ca-tor-wg-101", "Toronto", "Canada"], ["gb-lon-wg-001", "London", "UK"], ["de-fra-wg-005", "Frankfurt", "Germany"],
  ["nl-ams-wg-002", "Amsterdam", "Netherlands"], ["se-sto-wg-004", "Stockholm", "Sweden"], ["jp-tyo-wg-201", "Tokyo", "Japan"],
].map(([host, city, country]) => ({ host, city, country }));

const listeners: Record<string, ((e: { payload: any }) => void)[]> = {};
const emit = (name: string, payload: any) => (listeners[name] || []).forEach((cb) => cb({ payload }));

export const mock = {
  async call<R>(cmd: string, args?: Record<string, unknown>): Promise<R> {
    const a = (args || {}) as any;
    switch (cmd) {
      case "profiles_list": return JSON.parse(JSON.stringify(profiles)) as R;
      case "profiles_create": {
        const p: Profile = { ...R0, ...FP0, ...a.data, id: Math.random().toString(36).slice(2, 10), running: false, passwordProtected: false };
        profiles = [p, ...profiles]; return p as R;
      }
      case "profiles_update": {
        profiles = profiles.map((p) => p.id === a.id ? { ...p, ...a.data } : p);
        return profiles.find((p) => p.id === a.id) as R;
      }
      case "profiles_delete": {
        // The shell rejects anything but a boolean here, so the preview does too.
        if (a.data !== undefined && typeof a.data !== "boolean") throw new Error("invalid args `data` for command `profiles_delete`: expected a boolean");
        const gone = profiles.find((p) => p.id === a.id); profiles = profiles.filter((p) => p.id !== a.id); if (gone && !a.purge) trash = [{ id: gone.id, name: gone.name, deletedAt: now(), dataKept: !a.data }, ...trash]; return { ok: true } as R; }
      case "profiles_duplicate": {
        const src = profiles.find((p) => p.id === a.id)!;
        const c = { ...src, id: Math.random().toString(36).slice(2, 10), name: src.name + " copy", running: false, passwordProtected: false };
        profiles = [c, ...profiles]; return c as R;
      }
      case "profiles_start": profiles = profiles.map((p) => p.id === a.id ? { ...p, running: true, lastStart: "now" } : p); return { ok: true } as R;
      case "profiles_stop": profiles = profiles.map((p) => p.id === a.id ? { ...p, running: false } : p); return { ok: true } as R;
      case "profiles_stop_all": profiles = profiles.map((p) => ({ ...p, running: false })); return { stopped: 1, failed: 0 } as R;
      case "profiles_password": {
        profiles = profiles.map((p) => p.id === a.id ? { ...p, passwordProtected: !!a.password } : p);
        return profiles.find((p) => p.id === a.id) as R;
      }
      case "profiles_log": return "direct launch (mullvad): ['mullvadbrowser.exe', '-no-remote', '-profile', '...']\nlibraries (crypto): 1 homepage(s), 0 bookmark(s)\n" as R;
      case "profiles_size": return 136212596 as R;
      case "proxies_list": return JSON.parse(JSON.stringify(proxies)) as R;
      case "proxies_create": { const p = { ...a.data, id: Math.random().toString(36).slice(2, 10) } as Proxy; proxies = [p, ...proxies]; return p as R; }
      case "proxies_update": proxies = proxies.map((p) => p.id === a.id ? { ...p, ...a.data } : p); return proxies.find((p) => p.id === a.id) as R;
      case "proxies_delete": proxies = proxies.filter((p) => p.id !== a.id); return { ok: true } as R;
      case "proxies_check": {
        const dead = proxies.find((p) => p.id === a.id)?.type === "socks5";
        const res = dead ? { ok: false, error: "timeout", when: "now" } : { ok: true, ip: "108.27.72.150", city: "Yonkers", org: "Verizon", when: "now" };
        proxies = proxies.map((p) => p.id === a.id ? { ...p, lastCheck: res } : p);
        return res as R;
      }
      case "proxies_repin": return { ok: true, ip: "203.0.113.7" } as R;
      case "rdp_list": return rdp.map(rdpPublic) as R;
      case "rdp_create": {
        const { password, ...data } = a.data ?? {};
        const r = { port: 3389, tags: "", notes: "", username: "", ...data, id: id(), hasPassword: Boolean(password) } as RdpServer;
        rdp = [...rdp, r];
        return r as R;
      }
      case "rdp_update": {
        const { password, ...data } = a.data ?? {};
        rdp = rdp.map((r) => (r.id === a.id ? { ...r, ...data, hasPassword: password === undefined ? r.hasPassword : Boolean(password) } : r));
        return rdpPublic(rdp.find((r) => r.id === a.id)!) as R;
      }
      case "rdp_delete": rdp = rdp.filter((r) => r.id !== a.id); return { ok: true } as R;
      case "rdp_open": rdp = rdp.map((r) => (r.id === a.id ? { ...r, lastOpen: "now" } : r)); return { ok: true } as R;
      case "rdp_check": return (rdp.find((r) => r.id === a.id)?.port === 3389 ? { ok: true, ms: 42 } : { ok: false, error: "timeout" }) as R;
      case "statuses_list": return JSON.parse(JSON.stringify(statuses)) as R;
      case "statuses_create": { const s = { ...a.data, id: Math.random().toString(36).slice(2, 10) } as Status; statuses = [...statuses, s]; return s as R; }
      case "statuses_update": statuses = statuses.map((s) => s.id === a.id ? { ...s, ...a.data } : s); return statuses.find((s) => s.id === a.id) as R;
      case "statuses_delete": statuses = statuses.filter((s) => s.id !== a.id); return { ok: true } as R;
      case "folders_list": return JSON.parse(JSON.stringify(folders)) as R;
      case "folders_create": { const f = { ...a.data, id: Math.random().toString(36).slice(2, 10) } as Folder; folders = [...folders, f]; return f as R; }
      case "folders_delete": folders = folders.filter((f) => f.id !== a.id); return { ok: true } as R;
      case "settings_get": return settings as R;
      case "mcp_status": return { enabled: settings.mcp_enabled, running: settings.mcp_enabled, port: settings.mcp_port, endpoint: `http://127.0.0.1:${settings.mcp_port}/mcp`, token: settings.mcp_token, lastError: "" } as R;
      case "quick_preset_list": return { presets: settings.quick_presets, selectedId: settings.quick_preset_id } as R;
      case "quick_preset_select": settings.quick_preset_id = a.id; return settings as R;
      case "quick_preset_rename": { const p = settings.quick_presets.find((x) => x.id === a.id); if (p) p.name = a.name; return settings as R; }
      case "quick_preset_delete": settings.quick_presets = settings.quick_presets.filter((x) => x.id !== a.id); return settings as R;
      case "quick_preset_create": { const p = { id: id(), name: "Preset copy", fields: { ...(settings.quick_presets.find((x) => x.id === settings.quick_preset_id)?.fields ?? {}) } }; settings.quick_presets.push(p); return settings as R; }
      case "quick_preset_save": { const src = profiles.find((p) => p.id === a.profileId); settings.quick_presets.push({ id: id(), name: a.name, fields: src ? { engine: src.engine, platform: src.platform } : {} }); return settings as R; }
      case "profiles_quick_create": { const p = { ...profiles[0], id: id(), name: a.name || "Quick profile" } as Profile; profiles = [p, ...profiles]; return p as R; }
      case "mcp_regenerate_token": settings.mcp_token = Math.random().toString(16).slice(2).padEnd(64, "0").slice(0, 64); return { ok: true, token: settings.mcp_token } as R;
      case "settings_set": settings = { ...settings, [a.key]: a.value }; return settings as R;
      case "clear_everything": profiles = []; proxies = []; folders = []; trash = []; templates = []; notifications = []; return { ok: true } as R;
      case "watchdog_state": return { provider: settings.vpn_provider, ip: "23.162.8.125", city: "New York, NY", healthy: true, stale: false, mismatch: false, expected: settings.watchdog_expected_city, autoRepin: settings.watchdog_auto_repin_relay, autoRepinProxy: settings.watchdog_auto_repin_proxy, check: settings.watchdog_check, lastRepin: "28.11 18:57" } as R;
      case "engines_list": return JSON.parse(JSON.stringify(engines)) as R;
      case "engines_provision": {
        const engine = engines.find((item) => item.id === a.engine);
        if (engine) { engine.provisioned = true; engine.sizeBytes = engine.sizeBytes || 420_000_000; }
        return JSON.parse(JSON.stringify(engine)) as R;
      }
      case "engines_import_pack": return { imported: 2, skipped: 1, errors: ["homepages/old.zip: not the pinned version"] } as R;
      case "relays_list": return JSON.parse(JSON.stringify(relays)) as R;
      case "profiles_import": {
        const file = String(a.file ?? "");
        const res: ImportSummary = a.source === "generic" && !/\.(csv|json)$/i.test(file)
          ? { imported: 0, skipped: 0, errors: ["Unsupported file: expected .csv or .json"] }
          : { imported: 4, skipped: 1, errors: ["Row 6: proxy “socks5://bad” has no port — skipped"] };
        if (!a.dryRun && res.imported) {
          for (let i = 0; i < res.imported; i++) {
            const p = { ...profiles[profiles.length - 1], id: id(), name: `${a.source}-import-${i + 1}`, running: false, passwordProtected: false };
            profiles = [...profiles, p];
          }
          emit("profiles-changed", null);
        }
        return res as R;
      }
      case "watchdog_repin": return { ok: true, output: "Relay constraints updated" } as R;
      case "notifications_list": return JSON.parse(JSON.stringify(notifications)) as R;
      case "notifications_read": notifications = notifications.map((n) => (!a.id || n.id === a.id ? { ...n, read: true } : n)); return { ok: true } as R;
      case "notifications_dismiss": notifications = notifications.filter((n) => n.id !== a.id); return { ok: true } as R;
      case "templates_list": return JSON.parse(JSON.stringify(templates)) as R;
      case "templates_delete": templates = templates.filter((t) => t.id !== a.id); return { ok: true } as R;
      case "profiles_save_template": {
        const src = profiles.find((p) => p.id === a.id) as unknown as Record<string, unknown> | undefined;
        const keys = ["platform", "engine", "customExe", "userAgent", "timezone", "language", "cpu", "memory", "screenW", "screenH", "webglVendor", "webglRenderer", "webrtc", "dnt", "canvasMode", "webglMode", "webgpuMode", "clientRectsMode", "audioMode", "mediaDevices", "geolocation", "latitude", "longitude", "cpuArch"];
        const t = { id: id(), name: a.name, fields: Object.fromEntries(keys.filter((k) => src && k in src).map((k) => [k, src![k]])) }; templates = [...templates, t]; return t as R; }
      case "profiles_from_template": { const p = { ...profiles[0], id: id(), name: a.name, running: false, passwordProtected: false }; profiles = [p, ...profiles]; return p as R; }
      case "profiles_apply_template": return profiles.find((p) => p.id === a.id) as R;
      case "trash_list": return JSON.parse(JSON.stringify(trash)) as R;
      case "trash_restore": { const t = trash.find((x) => x.id === a.id); trash = trash.filter((x) => x.id !== a.id); const p = { ...profiles[0], id: a.id, name: t?.name ?? "restored", running: false }; profiles = [...profiles, p]; return p as R; }
      case "trash_purge": trash = trash.filter((x) => x.id !== a.id); return { ok: true } as R;
      case "history_list": {
        const limit = a.limit ?? 100;
        if (!Number.isInteger(limit) || limit < 1 || limit > 200) throw new Error("limit must be 1-200");
        return history.filter((h) => !a.profile || h.profileId === a.profile).slice(0, limit) as R;
      }
      case "history_clear": history = []; return { ok: true } as R;
      case "library_list": return library.filter((l) => l.kind === a.kind).sort((x, y) => x.order - y.order) as R;
      case "library_create": { const l = { ...a.data, id: id(), kind: a.kind, order: library.length } as LibraryItem; library = [...library, l]; return l as R; }
      case "library_update": library = library.map((l) => (l.id === a.id ? { ...l, ...a.data } : l)); return library.find((l) => l.id === a.id) as R;
      case "library_delete": library = library.filter((l) => l.id !== a.id); return { ok: true } as R;
      case "library_match": {
        const pick = (kind: string) => library.filter((l) => l.kind === kind && (l.mainWebsite === "all" || l.mainWebsite === a.mainWebsite));
        return { bookmarks: pick("bookmarks"), homepages: pick("homepages"), extensions: pick("extensions") } as R;
      }
      case "cookies_backups": return [{ file: "crypto-enus-2026-11-27.json", bytes: 48211, mtime: now() - 86400 }] as R;
      case "cookies_export": return { file: "export.json", bytes: 48000, mtime: now() } as R;
      case "cookies_import": return { ok: true } as R;
      case "link_pending": return null as R;
      case "link_preview": return {
        source: "inline", sourceHost: "inline link", name: "Linked profile", engine: "firefox", platform: "windows",
        proxyCount: 1, proxyHosts: ["1.2.3.4"], cookieCount: 2, storageCount: 1, downloadBytes: 2048, filename: null,
      } as R;
      case "link_accept": {
        const created = { ...profiles[0], id: id(), name: "Linked profile", tags: "link" } as Profile;
        profiles = [created, ...profiles];
        return created as R;
      }
      case "archive_list": return [{ dir: "C:/Users/you/Archives", file: "crypto-enus.antysnake.zip", bytes: 136212596, mtime: now() - 7200, profileName: "crypto-enus" }] as R;
      case "archive_export": return { dir: "C:/Users/you/Archives", file: "export.zip", bytes: 1000, mtime: now() } as R;
      case "profiles_open_folder": return undefined as R;
      case "app_info": return { version: "0.2.1", dataDir: "C:/Users/you/AppData/Roaming/com.antysnake.app" } as R;
      default: return undefined as R;
    }
  },
  listen<P>(name: string, cb: (p: P) => void) {
    (listeners[name] ||= []).push((e) => cb(e.payload as P));
    return Promise.resolve(() => {});
  },
  emit,
};
