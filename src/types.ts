export type Engine = "mullvad" | "camoufox" | "chrome" | "chromium" | "brave" | "firefox" | "custom";
export type EngineFamily = "firefox" | "chromium";
export type VpnProvider = "off" | "mullvad" | "generic";

export interface EngineInfo {
  id: Engine;
  label: string;
  family: EngineFamily;
  available: boolean;
  managed?: boolean;
  provisioned?: boolean;
  version?: string;
  sizeBytes?: number;
  drm?: boolean | null;
  path?: string;
}

export interface Relay {
  host: string;
  city: string;
  country: string;
}

export interface ImportSummary {
  imported: number;
  skipped: number;
  errors: string[];
}

export interface Profile {
  id: string;
  name: string;
  tags: string;
  notes: string;
  notesColor: string;
  notesStyle: string;
  mainWebsite: string;
  platform: string;
  engine: Engine;
  customExe?: string;
  launchMode: "direct" | "playwright";
  homepage: string;
  proxyId: string;
  persistCookies: boolean;
  webrtc: string;
  dnt: boolean;
  timezone: string;
  language: string;
  cpu: string;
  memory: string;
  screenW: number;
  screenH: number;
  webglVendor: string;
  webglRenderer: string;
  mac: string;
  deviceName: string;
  statusId: string;
  folderId: string;
  userAgent?: string;
  ramCapMb: number;
  cpuCapPct: number;
  netKbps: number;
  canvasMode: SpoofMode;
  webglMode: SpoofMode;
  webgpuMode: "real" | "off";
  clientRectsMode: SpoofMode;
  audioMode: SpoofMode;
  /** "mics/speakers/cameras", e.g. "2/2/1". */
  mediaDevices: string;
  geolocation: "auto" | "manual";
  latitude: string;
  longitude: string;
  cpuArch: "x86_64" | "x86" | "arm64";
  passwordProtected: boolean;
  running: boolean;
  lastStart?: string;
}

export type SpoofMode = "noise" | "real" | "off";

export interface Proxy {
  id: string;
  name: string;
  type: "http" | "socks5" | "socks4";
  host: string;
  port: number;
  login: string;
  password?: string;
  changeUrl?: string;
  lastCheck?: { ok: boolean; ip?: string; city?: string; org?: string; error?: string; when: string } | null;
}

export interface Status { id: string; name: string; color: string }
export interface Folder { id: string; name: string }

export interface LibraryItem {
  id: string;
  kind: LibKind;
  name: string;
  url: string;
  mainWebsite: string;
  order: number;
}
export type LibKind = "bookmarks" | "homepages" | "extensions";

export interface Template {
  id: string;
  name: string;
  fields: Record<string, unknown>;
}

export interface TrashItem {
  id: string;
  name: string;
  deletedAt: number;
  dataKept: boolean;
}

export interface HistoryEvent {
  id: string;
  ts: number;
  kind: string;
  profileId?: string;
  profileName?: string;
  detail: string;
}

export interface CookieBackup { file: string; bytes: number; mtime: number }
export interface ArchiveItem { dir: string; file: string; bytes: number; mtime: number; profileName?: string | null }

/** Preview of an antysnake://import deep link. */
export interface LinkSummary {
  source: "inline" | "remote";
  sourceHost: string;
  name: string;
  engine: Engine;
  platform: string;
  proxyCount: number;
  proxyHosts: string[];
  cookieCount: number;
  storageCount: number;
  downloadBytes?: number | null;
  filename?: string | null;
}

export interface Watchdog {
  provider: VpnProvider;
  city: string | null;
  ip: string | null;
  healthy: boolean;
  stale: boolean;
  mismatch: boolean;
  expected: string;
  autoRepin: boolean;
  autoRepinProxy: boolean;
  check: boolean;
  lastRepin?: string | null;
}

export interface QuickPreset {
  id: string;
  name: string;
  fields: Partial<Profile>;
}

export interface Settings {
  watchdog_check: boolean;
  watchdog_auto_repin_relay: boolean;
  watchdog_auto_repin_proxy: boolean;
  one_profile_at_a_time: boolean;
  theme: "dark" | "light";
  vpn_provider: VpnProvider;
  ram_cap_mb: number;
  cpu_cap_pct: number;
  net_kbps: number;
  encrypt_profiles: boolean;
  watchdog_expected_city: string;
  watchdog_pin: string;
  mcp_enabled: boolean;
  mcp_port: number;
  mcp_token: string;
  quick_presets: QuickPreset[];
  quick_preset_id: string;
}

export interface McpStatus {
  enabled: boolean;
  running: boolean;
  port: number;
  endpoint: string;
  token: string;
  lastError: string;
}

export interface NotificationItem {
  id: string;
  level: "info" | "warn" | "error" | "success";
  title: string;
  detail?: string;
  ts: number;
  read: boolean;
}

export interface ProfileTemplate {
  platform?: string;
  engine?: Engine;
  userAgent?: string;
  timezone?: string;
  language?: string;
  cpu?: string;
  memory?: string;
  screenW?: number;
  screenH?: number;
  webglVendor?: string;
  webglRenderer?: string;
  webrtc?: string;
  dnt?: boolean;
}

export const ENGINE_INFO: Record<Engine, { label: string; family: EngineFamily }> = {
  mullvad: { label: "Mullvad Browser (managed)", family: "firefox" },
  camoufox: { label: "Camoufox (managed, spoofed)", family: "firefox" },
  chrome: { label: "Google Chrome (managed)", family: "chromium" },
  chromium: { label: "Chromium (managed)", family: "chromium" },
  brave: { label: "Brave (managed)", family: "chromium" },
  firefox: { label: "Firefox (managed)", family: "firefox" },
  custom: { label: "Custom executable…", family: "firefox" },
};

export interface RdpServer {
  id: string;
  name: string;
  host: string;
  port: number;
  username: string;
  tags: string;
  notes: string;
  hasPassword: boolean;
  lastOpen?: string;
}
