import { ENGINE_INFO } from "../types";

export type Engine = "mullvad" | "camoufox" | "chrome" | "edge" | "brave" | "firefox" | "custom";
export type EngineFamily = "firefox" | "chromium";
export type VpnProvider = "mullvad" | "generic";

export interface EngineInfo {
  id: Engine;
  label: string;
  family: EngineFamily;
  available: boolean;
  managed?: boolean;
  provisioned?: boolean;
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

export { ENGINE_INFO };
