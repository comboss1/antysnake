import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { ENGINE_INFO, type Engine, type EngineInfo } from "@/types";

let cache: EngineInfo[] | null = null;
let pending: Promise<EngineInfo[]> | null = null;

function load() {
  pending ??= api
    .engines()
    .then((list) => {
      cache = list ?? [];
      return cache;
    })
    .catch(() => {
      pending = null;
      return [] as EngineInfo[];
    });
  return pending;
}

export interface EngineOption {
  id: Engine;
  label: string;
  family: EngineInfo["family"];
  /** Unknown until the backend answers; treated as available meanwhile. */
  available: boolean;
  managed: boolean;
  provisioned: boolean;
  version?: string;
  sizeBytes: number;
  path?: string;
}

/** Every engine the app knows, with the backend's availability report. */
export function useEngines(): EngineOption[] {
  const [list, setList] = useState<EngineInfo[] | null>(cache);
  useEffect(() => {
    if (cache) return;
    let alive = true;
    void load().then((l) => alive && setList(l));
    return () => {
      alive = false;
    };
  }, []);
  return (Object.keys(ENGINE_INFO) as Engine[]).map((id) => {
    const info = list?.find((e) => e.id === id);
    return {
      id,
      label: ENGINE_INFO[id].label,
      family: ENGINE_INFO[id].family,
      available: id === "custom" ? true : list ? (info?.available ?? false) : true,
      managed: info?.managed ?? id === "mullvad",
      provisioned: info?.provisioned ?? false,
      version: info?.version,
      sizeBytes: info?.sizeBytes ?? 0,
      path: info?.path,
    };
  });
}
