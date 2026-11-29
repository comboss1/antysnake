/**
 * Option lists and generators for the Dolphin-style fingerprint fields:
 * mode dropdowns, screen presets, media-device presets, and the reroll
 * buttons (desktop name, user agent).
 */
import { engineFamily } from "@/lib/profile-meta";
import type { Profile } from "@/types";

export const SPOOF_MODES = [
  { value: "noise", label: "Noise" },
  { value: "real", label: "Real" },
  { value: "off", label: "Off" },
];

export const WEBGPU_MODES = [
  { value: "real", label: "Real" },
  { value: "off", label: "Off" },
];

export const GEOLOCATION_MODES = [
  { value: "auto", label: "Auto (exit IP)" },
  { value: "manual", label: "Manual" },
];

export const CPU_ARCHS = [
  { value: "x86_64", label: "x86-64" },
  { value: "x86", label: "x86" },
  { value: "arm64", label: "ARM64" },
];

export const CUSTOM = "custom";

export const SCREEN_PRESETS = [
  { w: 1920, h: 1080 },
  { w: 2560, h: 1440 },
  { w: 1366, h: 768 },
  { w: 1440, h: 900 },
  { w: 1536, h: 864 },
  { w: 3840, h: 2160 },
];

export function screenPreset(w: number | undefined, h: number | undefined): string {
  return SCREEN_PRESETS.some((p) => p.w === w && p.h === h) ? `${w}x${h}` : CUSTOM;
}

export const MEDIA_PRESETS = ["2/2/1", "1/1/1", "3/3/2", "1/1/0", "0/0/0"];

export function mediaParts(value: string | undefined): [number, number, number] {
  const parts = (value ?? "").split("/").map((n) => Math.max(0, Math.min(16, Number.parseInt(n, 10) || 0)));
  return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0];
}

/** Hint under a noise/real/off field: what the selected engine does with it. */
export function spoofHint(engine: string | undefined): string {
  if (!engine || engine === "mullvad") return "Stock on Mullvad Browser";
  if (engine === "camoufox") return "Spoofed on Camoufox";
  if (engineFamily(engine) === "chromium") return "Stored; not applied on Chromium";
  return "Noise turns on resistFingerprinting";
}

/** The CPU architecture a platform normally reports. */
export function archFor(platform: string | undefined): Profile["cpuArch"] {
  return platform === "macos_arm" || platform === "android" ? "arm64" : "x86_64";
}

const ALNUM = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

function randomChars(length: number, alphabet = ALNUM) {
  const bytes = new Uint8Array(length);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => alphabet[b % alphabet.length]).join("");
}

function pick<T>(items: readonly T[]): T {
  return items[Math.floor(Math.random() * items.length)];
}

/** "DESKTOP-A7XK2F": a stock Windows computer name. */
export function randomDesktopName() {
  return `DESKTOP-${randomChars(6)}`;
}

/** A device name in the style the platform would use out of the box. */
export function randomDeviceName(platform: string | undefined) {
  if (platform === "macos" || platform === "macos_arm") {
    return `${pick(["MacBook-Pro", "MacBook-Air", "iMac", "Mac-mini"])}-${randomChars(4)}`;
  }
  if (platform === "linux") return `${pick(["ubuntu", "debian", "fedora", "archlinux"])}-${randomChars(4).toLowerCase()}`;
  if (platform === "android") return pick(["Pixel 8", "Pixel 7a", "SM-S918B", "SM-A546B", "2201117TG"]);
  return randomDesktopName();
}

/** Vendor OUIs seen on real desktop NICs (Intel, Realtek, Dell, HP, Apple, ASUS, Lenovo, TP-Link). */
const MAC_OUIS = [
  "4C:03:1E", "3C:A9:F4", "A4:BB:6D", "F4:8E:38", "00:E0:4C", "00:1B:21", "18:DB:F2", "F8:BC:12",
  "B4:2E:99", "3C:52:82", "70:85:C2", "AC:DE:48", "F0:18:98", "8C:85:90", "04:D9:F5", "2C:4D:54",
  "E8:6A:64", "98:FA:9B", "50:C2:E8", "C8:3A:35",
] as const;

/** "4C:03:1E:1A:3E:7B": a known vendor prefix plus three random bytes. */
export function randomMac() {
  return `${pick(MAC_OUIS)}:${randomChars(6, "0123456789ABCDEF").match(/../g)!.join(":")}`;
}

const DAY = 86_400_000;

/** Current stable major, counted from a known release on the four-week train. */
function currentMajor(base: number, released: string, now = Date.now()) {
  return base + Math.max(0, Math.floor((now - Date.parse(released)) / (28 * DAY)));
}

/** A current, realistic user agent for the platform and engine family. */
export function randomUserAgent(platform: string | undefined, engine: string | undefined) {
  const chromium = engineFamily(engine) === "chromium";
  if (chromium) {
    const v = currentMajor(142, "2025-10-28") - pick([0, 0, 1, 2]);
    const tail = `AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${v}.0.0.0`;
    switch (platform) {
      case "macos":
      case "macos_arm":
        return `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ${tail} Safari/537.36`;
      case "linux":
        return `Mozilla/5.0 (X11; Linux x86_64) ${tail} Safari/537.36`;
      case "android":
        return `Mozilla/5.0 (Linux; Android 10; K) ${tail} Mobile Safari/537.36`;
      default:
        return `Mozilla/5.0 (Windows NT 10.0; Win64; x64) ${tail} Safari/537.36`;
    }
  }
  const v = currentMajor(145, "2025-11-11") - pick([0, 0, 1, 2]);
  switch (platform) {
    case "macos":
    case "macos_arm":
      return `Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:${v}.0) Gecko/20100101 Firefox/${v}.0`;
    case "linux":
      return `Mozilla/5.0 (X11; Linux x86_64; rv:${v}.0) Gecko/20100101 Firefox/${v}.0`;
    case "android":
      return `Mozilla/5.0 (Android ${pick([13, 14, 15])}; Mobile; rv:${v}.0) Gecko/${v}.0 Firefox/${v}.0`;
    default:
      return `Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:${v}.0) Gecko/20100101 Firefox/${v}.0`;
  }
}
