import { useCallback, useEffect, useMemo, useState } from "react";
import { BulkEditDialog } from "@/components/bulk-edit-dialog";
import { CreateProfileDialog, type CreateProfileRequest } from "@/components/create-profile-dialog";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { ALL_FILTER_ID, HomeHeader } from "@/components/home-header";
import { HistoryPage, ArchivesPage } from "@/components/history-page";
import { LibrariesPage } from "@/components/libraries-page";
import { LinkImportDialog } from "@/components/link-import-dialog";
import { ProxyManagementPage } from "@/components/proxy-management-page";
import { GroupsPage } from "@/components/groups-page";
import { ProfileInfoDialog } from "@/components/profile-info-dialog";
import { ProfileStatusesDialog } from "@/components/profile-statuses-dialog";
import { ProfilesDataTable } from "@/components/profile-data-table";
import { PAGE_TITLES, RailNav, pageDirection, type AppPage } from "@/components/rail-nav";
import { RdpPage } from "@/components/rdp-page";
import { SettingsPage } from "@/components/settings-page";
import { AboutDialog } from "@/components/small-dialogs";
import { TrashPage } from "@/components/trash-page";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { useAppData } from "@/hooks/use-app-data";
import { api, onEvent } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { LinkSummary, Profile } from "@/types";

export default function Page() {
  const data = useAppData();
  const [page, setPage] = useState<AppPage>("profiles");
  const [prevPage, setPrevPage] = useState<AppPage>("profiles");
  const [search, setSearch] = useState("");
  const [group, setGroup] = useState(ALL_FILTER_ID);
  const [launching, setLaunching] = useState<Set<string>>(new Set());
  const [stopping, setStopping] = useState<Set<string>>(new Set());
  const [createOpen, setCreateOpen] = useState(false);
  const [info, setInfo] = useState<Profile | null>(null);
  const [bulk, setBulk] = useState<Profile[]>([]);
  const [statuses, setStatuses] = useState(false);
  const [trashIds, setTrashIds] = useState<Profile[]>([]);
  const [withData, setWithData] = useState(true);
  const [deleting, setDeleting] = useState(false);
  const [quickCreating, setQuickCreating] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [appInfo, setAppInfo] = useState<{ version: string; dataDir: string } | null>(null);
  const [linkUrl, setLinkUrl] = useState<string | null>(null);
  const [linkPreview, setLinkPreview] = useState<LinkSummary | null>(null);
  const [linkLoading, setLinkLoading] = useState(false);
  const [linkAccepting, setLinkAccepting] = useState(false);
  const [linkError, setLinkError] = useState<string | null>(null);
  const resourceGlobals = useMemo(
    () =>
      data.settings
        ? {
            ramCapMb: data.settings.ram_cap_mb ?? 0,
            cpuCapPct: data.settings.cpu_cap_pct ?? 0,
            netKbps: data.settings.net_kbps ?? 0,
          }
        : null,
    [data.settings],
  );

  useEffect(() => { void data.refreshAll(); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Deep links: the cold-start URL waits in the backend until this first read; later
  // launches arrive as `link-open` after single-instance forwards them.
  useEffect(() => {
    let live = true;
    const receive = async (raw?: string | null) => {
      if (raw) void api.linkPending(); // clear the cold-start slot for reloads
      const url = raw ?? (await api.linkPending().catch(() => null));
      if (!live || !url) return;
      setLinkUrl(url);
      setLinkPreview(null);
      setLinkError(null);
      setLinkLoading(true);
      try {
        const preview = await api.linkPreview(url);
        if (live) setLinkPreview(preview);
      } catch (e) {
        if (live) setLinkError(errorText(e));
      } finally {
        if (live) setLinkLoading(false);
      }
    };
    // Register first, then read the cold-start slot: a link arriving between mount and
    // listener setup is either caught by the event or found in the pending slot.
    const off = onEvent<string>("link-open", (url) => void receive(url));
    void receive();
    return () => {
      live = false;
      void off.then((fn) => fn()).catch(() => {});
    };
  }, []);

  const closeLink = useCallback(() => {
    if (linkAccepting) return;
    setLinkUrl(null);
    setLinkPreview(null);
    setLinkError(null);
  }, [linkAccepting]);

  const acceptLink = useCallback(async () => {
    if (!linkUrl || !linkPreview) return;
    setLinkAccepting(true);
    try {
      const created = await api.linkAccept(linkUrl);
      setLinkUrl(null);
      setLinkPreview(null);
      setLinkError(null);
      await Promise.all([data.refreshProfiles(), data.refreshProxies()]);
      setInfo(created);
    } catch (e) {
      const message = errorText(e);
      setLinkError(message);
      showErrorToast(message);
    } finally {
      setLinkAccepting(false);
    }
  }, [linkUrl, linkPreview, data]);

  const navigate = useCallback((next: AppPage) => {
    setPrevPage(page);
    setPage(next);
  }, [page]);

  // HomeHeader renders the "All" chip itself; pass folders only.
  const groups = useMemo(
    () => [
      ...data.folders.map((f) => ({ id: f.id, name: f.name, count: data.profiles.filter((p) => p.folderId === f.id).length })),
      { id: "none", name: "No folder", count: data.profiles.filter((p) => !p.folderId).length },
    ],
    [data.folders, data.profiles],
  );

  const visible = useMemo(() => {
    let list = data.profiles;
    if (group === "none") list = list.filter((p) => !p.folderId);
    else if (group !== ALL_FILTER_ID) list = list.filter((p) => p.folderId === group);
    const q = search.trim().toLowerCase();
    if (q) list = list.filter((p) => `${p.name} ${p.tags} ${p.notes}`.toLowerCase().includes(q));
    return list;
  }, [data.profiles, group, search]);

  const emptyKind = data.profiles.length === 0 ? "onboarding" : group !== ALL_FILTER_ID ? "group" : "filtered";

  /* ----- actions ----- */
  const launch = useCallback(async (p: Profile) => {
    const wd = data.watchdog;
    // Provider off means no watchdog tracking at all, so stale/empty state proves nothing.
    // Only warn on fresh watchdog data with a real drift/leak verdict.
    if (!p.proxyId && wd && wd.provider !== "off" && !wd.stale && (wd.mismatch || !wd.healthy)) {
      // The dialog plugin replaces window.confirm with an async version in the
      // shell, so the answer must be awaited (a bare Promise is always truthy).
      const where = wd.expected ? ` (expected ${wd.expected})` : "";
      const go = await Promise.resolve(window.confirm(`VPN exit looks wrong${where} — continue anyway?`));
      if (!go) return;
    }
    let password: string | undefined;
    if (p.passwordProtected) {
      const v = window.prompt(`Password for "${p.name}":`);
      if (v === null) return;
      password = v;
    }
    setLaunching((s) => new Set(s).add(p.id));
    try {
      await api.startProfile(p.id, password);
      showSuccessToast(`Launching “${p.name}”`);
    } catch (e) {
      showErrorToast(errorText(e));
    } finally {
      setLaunching((s) => { const n = new Set(s); n.delete(p.id); return n; });
      void data.refreshProfiles();
    }
  }, [data]);

  const stop = useCallback(async (p: Profile) => {
    setStopping((s) => new Set(s).add(p.id));
    try {
      await api.stopProfile(p.id);
    } catch (e) {
      showErrorToast(errorText(e));
    } finally {
      setStopping((s) => { const n = new Set(s); n.delete(p.id); return n; });
      void data.refreshProfiles();
    }
  }, [data]);

  const update = useCallback(async (p: Profile, patch: Partial<Profile>) => {
    const next = await api.updateProfile(p.id, patch);
    setInfo((prev) => (prev && prev.id === p.id ? { ...prev, ...next } : prev));
    await data.refreshProfiles();
  }, [data]);

  const askTrash = (list: Profile[]) => {
    console.debug("[trash] asked for", list.map((p) => p.id));
    if (list.length === 0) return;
    setTrashIds(list);
    setWithData(true);
  };

  // Each profile is trashed on its own, so one failure does not stop the rest.
  const confirmTrash = async () => {
    const list = trashIds;
    console.debug("[trash] confirmed", list.length, "profile(s), with data:", withData);
    setDeleting(true);
    const failed: string[] = [];
    let done = 0;
    for (const p of list) {
      try {
        await api.deleteProfile(p.id, withData);
        done++;
      } catch (e) {
        console.error("[trash] could not trash", p.id, e);
        failed.push(`${p.name}: ${errorText(e)}`);
      }
    }
    setDeleting(false);
    setTrashIds([]);
    await data.refreshProfiles();
    if (done > 0) showSuccessToast(done > 1 ? `${done} profiles moved to trash` : "Profile moved to trash");
    if (failed.length > 0) showErrorToast(failed.length > 1 ? `${failed.length} profiles were not trashed — ${failed[0]}` : failed[0]);
  };

  const create = async (req: CreateProfileRequest) => {
    try {
      const p = await api.createProfile(req.data as Partial<Profile>);
      if (req.password) await api.setPassword(p.id, req.password);
      showSuccessToast(`Created “${p.name}”`);
      await data.refreshProfiles();
      return true;
    } catch (e) {
      showErrorToast(errorText(e));
      return false;
    }
  };

  /** One click, no dialog: the selected quick preset with the next free "Profile N". */
  const quickCreate = async () => {
    if (quickCreating) return;
    setQuickCreating(true);
    try {
      const folderId = group !== ALL_FILTER_ID && group !== "none" ? group : "";
      const p = await api.quickCreateProfile(undefined, folderId);
      showSuccessToast(`Created “${p?.name ?? "profile"}”`);
      await data.refreshProfiles();
    } catch (e) {
      showErrorToast(errorText(e));
    } finally {
      setQuickCreating(false);
    }
  };

  const saveQuickPreset = async (p: Profile) => {
    const name = window.prompt("Quick preset name:", `${p.name} preset`);
    if (!name) return;
    try {
      await api.saveQuickPreset(p.id, name);
      await data.refreshSettings();
      showSuccessToast("Quick preset saved");
    } catch (e) {
      showErrorToast(errorText(e));
    }
  };

  const saveTemplate = async (p: Profile) => {
    const name = window.prompt("Template name:", `${p.name} template`);
    if (!name) return;
    try {
      await api.saveAsTemplate(p.id, name);
      await data.refreshMeta();
      showSuccessToast("Template saved");
    } catch (e) {
      showErrorToast(errorText(e));
    }
  };

  const moveToFolder = async (list: Profile[]) => {
    const names = data.folders.map((f) => f.name).join(", ") || "—";
    const answer = window.prompt(`Move ${list.length} profile(s) to folder (${names}):`);
    if (!answer) return;
    const folder = data.folders.find((f) => f.name.toLowerCase() === answer.toLowerCase());
    if (!folder) return showErrorToast("Folder not found");
    try {
      for (const p of list) await api.updateProfile(p.id, { folderId: folder.id });
      await data.refreshProfiles();
    } catch (e) {
      showErrorToast(errorText(e));
    }
  };

  const quickPresetName = data.settings?.quick_presets.find((p) => p.id === data.settings?.quick_preset_id)?.name ?? "Default";

  return (
    <div className="flex h-dvh w-full flex-col overflow-hidden bg-background text-foreground">
      <HomeHeader
          page={page}
          pageDirection={pageDirection(prevPage, page)}
          pageTitle={page === "profiles" ? undefined : PAGE_TITLES[page]}
          onCreateProfile={() => setCreateOpen(true)}
          onQuickCreate={() => void quickCreate()}
          quickCreating={quickCreating}
          quickPresetName={quickPresetName}
          onHome={() => navigate("profiles")}
          searchQuery={search}
          onSearchQueryChange={setSearch}
          groups={groups}
          totalProfiles={data.profiles.length}
          selectedGroupId={group}
          onGroupSelect={setGroup}
          notifications={data.notifications}
          onNotificationsChanged={data.refreshNotifications}
          watchdog={data.watchdog}
          onRepin={async () => {
            try {
              await api.repin();
              showSuccessToast(data.settings?.watchdog_pin ? `Exit re-pinned to ${data.settings.watchdog_pin}` : "Exit re-pinned");
              await data.refreshSettings();
            } catch (e) {
              showErrorToast(errorText(e));
            }
          }}
        />

      <div className="flex min-h-0 flex-1">
        <RailNav currentPage={page} onNavigate={navigate} onOpenAbout={() => {
          setAboutOpen(true);
          if (!appInfo) api.appInfo().then(setAppInfo, () => setAppInfo(null));
        }} runningCount={data.profiles.filter((p) => p.running).length} />
        <main className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          {page === "profiles" && (
            <>
            <div className="flex min-h-0 min-w-0 flex-1 flex-col px-3 pt-2.5">
              <ProfilesDataTable
                profiles={visible}
                allProfiles={data.profiles}
                proxies={data.proxies}
                statuses={data.statuses}
                folders={data.folders}
                isLoading={data.loading}
                emptyKind={emptyKind}
                resourceGlobals={resourceGlobals}
                launching={launching}
                stopping={stopping}
                actions={{
                  onLaunch: launch,
                  onStop: stop,
                  onOpenDetails: setInfo,
                  onDuplicate: async (p) => { try { await api.duplicateProfile(p.id); await data.refreshProfiles(); } catch (e) { showErrorToast(errorText(e)); } },
                  onTrash: askTrash,
                  onUpdate: update,
                  onBulkEdit: setBulk,
                  onMoveToFolder: moveToFolder,
                  onManageStatuses: () => setStatuses(true),
                  onCreateProfile: () => setCreateOpen(true),
                  onClearSearch: () => { setSearch(""); setGroup(ALL_FILTER_ID); },
                  onStopAll: async () => { const r = await api.stopAll(); if (r.failed) showErrorToast(`Could not stop ${r.failed}`); await data.refreshProfiles(); },
                  onOpenFolder: (p) => void api.openFolder(p.id),
                  onSaveTemplate: saveTemplate,
                  onSaveQuickPreset: saveQuickPreset,
                }}
              />
              </div>
              <footer className="flex h-8 shrink-0 items-center gap-4 border-t border-border px-3 text-[11px] text-muted-foreground">
                <span>Profiles <b className="text-foreground">{data.profiles.length}</b></span>
                <span>Running <b className="text-foreground">{data.profiles.filter((p) => p.running).length}</b></span>
                <span>Protected <b className="text-foreground">{data.profiles.filter((p) => p.passwordProtected).length}</b></span>
                <span className="ml-auto">
                  {data.watchdog?.healthy ? <>{data.watchdog.provider === "generic" ? "VPN" : "Mullvad"} exit <b className="text-foreground">{data.watchdog.ip}</b> · {data.watchdog.city}</> : <span className="text-destructive-text">exit unverified</span>}
                </span>
              </footer>
            </>
          )}
          {page === "proxies" && (
            <ProxyManagementPage proxies={data.proxies} profiles={data.profiles} onChanged={data.refreshProxies} />
          )}
          {page === "rdp" && <RdpPage />}
          {page === "libraries" && <LibrariesPage />}
          {page === "groups" && (
            <GroupsPage folders={data.folders} statuses={data.statuses} profiles={data.profiles}
              onChanged={async () => { await data.refreshMeta(); }} onOpenFolder={(id) => { setGroup(id); navigate("profiles"); }} />
          )}
          {page === "history" && <HistoryPage onOpenProfile={(id) => { const p = data.profiles.find((x) => x.id === id); if (p) setInfo(p); }} />}
          {page === "archives" && <ArchivesPage onImported={data.refreshProfiles} />}
          {page === "trash" && <TrashPage onRestored={data.refreshProfiles} />}
          {page === "settings" && (
            <SettingsPage settings={data.settings} watchdog={data.watchdog} templates={data.templates}
              onChanged={data.refreshSettings}
              onImported={data.refreshProfiles}
              onRepin={async () => {
                try {
                  const r = await api.repin();
                  showSuccessToast(r?.output || "Exit re-pinned");
                } catch (e) {
                  showErrorToast(errorText(e));
                }
                await data.refreshSettings();
              }} />
          )}
        </main>
      </div>

      <CreateProfileDialog
        isOpen={createOpen}
        onClose={() => setCreateOpen(false)}
        onCreate={create}
        proxies={data.proxies}
        statuses={data.statuses}
        folders={data.folders}
        templates={data.templates}
        profileNames={data.profiles.map((p) => p.name)}
        defaultFolderId={group !== ALL_FILTER_ID && group !== "none" ? group : undefined}
        resourceGlobals={resourceGlobals}
      />

      <ProfileInfoDialog
        profile={info}
        isOpen={!!info}
        onClose={() => setInfo(null)}
        proxies={data.proxies}
        statuses={data.statuses}
        folders={data.folders}
        templates={data.templates}
        busy={!!info && (launching.has(info.id) || stopping.has(info.id))}
        onToggleRun={(p) => (p.running ? stop(p) : launch(p))}
        onSave={update}
        onDuplicate={async (p) => { await api.duplicateProfile(p.id); await data.refreshProfiles(); }}
        onSaveTemplate={saveTemplate}
        onTrash={(p) => askTrash([p])}
        resourceGlobals={resourceGlobals}
      />

      <AboutDialog isOpen={aboutOpen} onClose={() => setAboutOpen(false)} info={appInfo} />

      <BulkEditDialog
        isOpen={bulk.length > 0}
        onClose={() => setBulk([])}
        profiles={bulk}
        statuses={data.statuses}
        folders={data.folders}
        proxies={data.proxies}
        onApply={async (updates) => {
          for (const u of updates) await api.updateProfile(u.profile.id, u.patch);
          await data.refreshProfiles();
        }}
      />

      <DeleteConfirmationDialog
        isOpen={trashIds.length > 0}
        onClose={() => setTrashIds([])}
        onConfirm={confirmTrash}
        title={trashIds.length > 1 ? `Trash ${trashIds.length} profiles?` : "Move profile to trash?"}
        description="They can be restored from Trash within 30 days."
        confirmButtonText="Move to trash"
        isLoading={deleting}
        profileIds={trashIds.map((p) => p.id)}
        profiles={trashIds}
      >
        <Label className="flex cursor-pointer items-start gap-2.5 rounded-lg bg-foreground/5 px-3 py-2.5 font-normal">
          <Checkbox checked={withData} disabled={deleting} onCheckedChange={(c) => setWithData(c === true)} className="mt-0.5" />
          <span className="flex flex-col gap-0.5">
            <span className="text-sm font-medium">Move browsing data too</span>
            <span className="text-xs text-muted-foreground">Cookies, history and site storage go to Trash with the profile. Otherwise the data folder stays on disk.</span>
          </span>
        </Label>
      </DeleteConfirmationDialog>

      <ProfileStatusesDialog
        isOpen={statuses}
        onClose={() => setStatuses(false)}
        statuses={data.statuses}
        profiles={data.profiles}
        onChanged={async () => { await data.refreshMeta(); }}
      />

      <LinkImportDialog
        isOpen={!!linkUrl}
        url={linkUrl}
        preview={linkPreview}
        loading={linkLoading}
        accepting={linkAccepting}
        error={linkError}
        onClose={closeLink}
        onAccept={acceptLink}
      />
    </div>
  );
}
