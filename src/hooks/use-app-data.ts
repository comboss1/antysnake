import { useCallback, useEffect, useState } from "react";
import { api, onEvent } from "@/lib/api";
import type {
  Folder,
  NotificationItem,
  Profile,
  Proxy,
  Settings,
  Status,
  Template,
  Watchdog,
} from "@/types";

export interface AppData {
  profiles: Profile[];
  proxies: Proxy[];
  statuses: Status[];
  folders: Folder[];
  templates: Template[];
  settings: Settings | null;
  notifications: NotificationItem[];
  watchdog: Watchdog | null;
  loading: boolean;
}

const EMPTY: AppData = {
  profiles: [],
  proxies: [],
  statuses: [],
  folders: [],
  templates: [],
  settings: null,
  notifications: [],
  watchdog: null,
  loading: true,
};

/** A command the backend may not have yet resolves to the fallback. */
async function soft<T>(promise: Promise<T>, fallback: T): Promise<T> {
  try {
    const value = await promise;
    return value ?? fallback;
  } catch {
    return fallback;
  }
}

/** Everything the shell shows, loaded once and refreshed after each change. */
export function useAppData() {
  const [data, setData] = useState<AppData>(EMPTY);

  const refreshProfiles = useCallback(async () => {
    const profiles = await soft(api.profiles(), [] as Profile[]);
    setData((d) => ({ ...d, profiles }));
  }, []);
  const refreshProxies = useCallback(async () => {
    const proxies = await soft(api.proxies(), [] as Proxy[]);
    setData((d) => ({ ...d, proxies }));
  }, []);
  const refreshMeta = useCallback(async () => {
    const [statuses, folders, templates] = await Promise.all([
      soft(api.statuses(), [] as Status[]),
      soft(api.folders(), [] as Folder[]),
      soft(api.templates(), [] as Template[]),
    ]);
    setData((d) => ({ ...d, statuses, folders, templates }));
  }, []);
  const refreshNotifications = useCallback(async () => {
    const notifications = await soft(api.notifications(), [] as NotificationItem[]);
    setData((d) => ({ ...d, notifications }));
  }, []);
  const refreshSettings = useCallback(async () => {
    const [settings, watchdog] = await Promise.all([
      soft(api.settings(), null),
      soft(api.watchdog(), null),
    ]);
    setData((d) => ({ ...d, settings, watchdog }));
  }, []);

  const refreshAll = useCallback(async () => {
    await Promise.all([
      refreshProfiles(),
      refreshProxies(),
      refreshMeta(),
      refreshNotifications(),
      refreshSettings(),
    ]);
    setData((d) => ({ ...d, loading: false }));
  }, [refreshProfiles, refreshProxies, refreshMeta, refreshNotifications, refreshSettings]);

  useEffect(() => {
    void refreshAll();
    const unlisten: Array<Promise<() => void>> = [
      onEvent("profiles-changed", () => void refreshProfiles()),
      onEvent("profile-state", () => void refreshProfiles()),
      onEvent("notification", () => void refreshNotifications()),
      onEvent("watchdog", () => void refreshSettings()),
    ];
    const timer = window.setInterval(() => void refreshProfiles(), 5000);
    return () => {
      window.clearInterval(timer);
      for (const p of unlisten) void p.then((off) => off()).catch(() => {});
    };
  }, [refreshAll, refreshProfiles, refreshNotifications, refreshSettings]);

  return {
    ...data,
    setData,
    refreshAll,
    refreshProfiles,
    refreshProxies,
    refreshMeta,
    refreshNotifications,
    refreshSettings,
  };
}

export type AppStore = ReturnType<typeof useAppData>;
