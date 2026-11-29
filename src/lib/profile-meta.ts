import { MAIN_SITE_GROUPS, MAIN_SITE_IDS, siteLabel } from "@/lib/sites";
import { ENGINE_INFO, type Engine, type Profile } from "@/types";

/**
 * Data colors for statuses and notes, picked to stay readable on light and
 * dark themes (Donut's STATUS_COLORS). Stored values may be one of these
 * names or any CSS color.
 */
export const NAMED_COLORS: Record<string, string> = {
  green: "#22c55e",
  lime: "#84cc16",
  yellow: "#eab308",
  orange: "#f97316",
  red: "#ef4444",
  pink: "#ec4899",
  purple: "#a855f7",
  blue: "#3b82f6",
  cyan: "#06b6d4",
  gray: "#94a3b8",
};

export const COLOR_NAMES = Object.keys(NAMED_COLORS);

export function resolveColor(color: string | undefined | null): string {
  if (!color) return NAMED_COLORS.gray;
  return NAMED_COLORS[color] ?? color;
}

/** Flat catalog (General, Social, Crypto exchanges), for filters and bulk edits. */
export const MAIN_WEBSITES: { value: string; label: string }[] = MAIN_SITE_GROUPS.flatMap((g) =>
  g.items.map((i) => ({ value: i.id, label: i.label })),
);

export function isCatalogSite(value: string | undefined): boolean {
  return !!value && MAIN_SITE_IDS.includes(value);
}

/** Catalog label, or the stored host for a site picked through "Other…". */
export function mainWebsiteLabel(value: string | undefined): string {
  if (!value || value === "none") return "None";
  if (value === "other") return "Other";
  return siteLabel(value);
}

/** The host a free homepage URL points to, used as the site of an "Other…" pick. */
export function hostOf(url: string): string {
  const raw = url.trim();
  if (!raw) return "";
  try {
    return new URL(/^[a-z]+:\/\//i.test(raw) ? raw : `https://${raw}`).hostname.replace(/^www\./, "");
  } catch {
    return raw;
  }
}

export const ENGINES = (Object.keys(ENGINE_INFO) as Engine[]).map((value) => ({
  value,
  label: ENGINE_INFO[value].label,
}));

export function engineLabel(engine: string): string {
  if (engine === "custom") return "Custom executable";
  return ENGINE_INFO[engine as Engine]?.label ?? engine;
}

export function engineFamily(engine: string | undefined) {
  return ENGINE_INFO[(engine ?? "mullvad") as Engine]?.family ?? "firefox";
}

/** "windows" and "macos" keep their old ids: they read as Windows 10 and Intel Macs. */
export const PLATFORMS = [
  { value: "windows", label: "Windows 10" },
  { value: "windows11", label: "Windows 11" },
  { value: "macos_arm", label: "macOS (Apple Silicon)" },
  { value: "macos", label: "macOS (Intel)" },
  { value: "linux", label: "Linux" },
  { value: "android", label: "Android" },
];

export function platformLabel(platform: string | undefined): string {
  return PLATFORMS.find((p) => p.value === platform)?.label ?? platform ?? "Windows 10";
}

export const WEBRTC_MODES = [
  { value: "auto", label: "Auto (match proxy)" },
  { value: "disable_udp", label: "Disable UDP" },
  { value: "disable", label: "Disable entirely" },
];

/** The first free "Profile N", counting on from the number of profiles. */
export function nextProfileName(names: readonly string[]): string {
  const taken = new Set(names);
  let n = names.length + 1;
  while (taken.has(`Profile ${n}`)) n++;
  return `Profile ${n}`;
}

export function parseTags(tags: string | undefined | null): string[] {
  return (tags ?? "")
    .split(",")
    .map((tag) => tag.trim())
    .filter(Boolean);
}

export function joinTags(tags: string[]): string {
  return tags.join(",");
}

/** Unix seconds (or ms) as "5 min ago", "3 h ago", "2 d ago". */
export function timeAgo(ts: number, now = Date.now() / 1000): string {
  const seconds = ts > 1e12 ? ts / 1000 : ts;
  const diff = Math.max(0, now - seconds);
  if (diff < 60) return "Just now";
  if (diff < 3600) return `${Math.floor(diff / 60)} min ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} h ago`;
  if (diff < 86400 * 30) return `${Math.floor(diff / 86400)} d ago`;
  return new Date(seconds * 1000).toLocaleDateString();
}

export function formatDateTime(ts: number): string {
  const seconds = ts > 1e12 ? ts / 1000 : ts;
  return new Date(seconds * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const exponent = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** exponent;
  return `${value.toFixed(value >= 10 || exponent === 0 ? 0 : 1)} ${units[exponent]}`;
}

export function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

/** The fields a new profile starts with. */
export function blankProfile(): Partial<Profile> {
  return {
    name: "",
    tags: "",
    notes: "",
    notesColor: "gray",
    notesStyle: "text",
    mainWebsite: "none",
    platform: "windows",
    engine: "mullvad",
    launchMode: "direct",
    homepage: "",
    proxyId: "",
    persistCookies: true,
    webrtc: "auto",
    dnt: false,
    timezone: "",
    language: "",
    cpu: "",
    memory: "",
    screenW: 1920,
    screenH: 1080,
    webglVendor: "",
    webglRenderer: "",
    mac: "",
    deviceName: "",
    statusId: "",
    folderId: "",
    ramCapMb: 0,
    cpuCapPct: 0,
    netKbps: 0,
    userAgent: "",
    canvasMode: "noise",
    webglMode: "noise",
    webgpuMode: "real",
    clientRectsMode: "noise",
    audioMode: "noise",
    mediaDevices: "2/2/1",
    geolocation: "auto",
    latitude: "",
    longitude: "",
    cpuArch: "x86_64",
  };
}
