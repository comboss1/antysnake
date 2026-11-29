import * as React from "react";
import {
  LuActivity,
  LuArchive,
  LuCirclePlus,
  LuCookie,
  LuHistory,
  LuPencil,
  LuPlay,
  LuRotateCcw,
  LuSquare,
  LuTrash2,
  LuUpload,
  LuWifi,
} from "react-icons/lu";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import { KindLabel, PageAction, TickingCount } from "@/components/entity-page";
import { LoadingButton } from "@/components/loading-button";
import { ManagedDataTable } from "@/components/managed-data-table";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
import { Input } from "@/components/ui/input";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { errorText, formatBytes, formatDateTime, timeAgo } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { ArchiveItem, HistoryEvent } from "@/types";

const KIND_META: Record<string, { label: string; icon: React.ComponentType<{ className?: string }> }> = {
  start: { label: "Launched", icon: LuPlay },
  stop: { label: "Stopped", icon: LuSquare },
  create: { label: "Created", icon: LuCirclePlus },
  update: { label: "Changed", icon: LuPencil },
  delete: { label: "Deleted", icon: LuTrash2 },
  restore: { label: "Restored", icon: LuRotateCcw },
  proxy_check: { label: "Proxy check", icon: LuWifi },
  cookies: { label: "Cookies", icon: LuCookie },
  archive: { label: "Archive", icon: LuArchive },
};

function kindMeta(kind: string) {
  return KIND_META[kind] ?? { label: kind.replace(/_/g, " "), icon: LuActivity };
}

export function HistoryPage({ onOpenProfile }: { onOpenProfile: (id: string) => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = React.useState<HistoryEvent[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [confirmClear, setConfirmClear] = React.useState(false);
  const [clearing, setClearing] = React.useState(false);
  const load = React.useCallback(async () => {
    try {
      // history_list accepts at most 200 events per request.
      setRows((await api.history(undefined, 200)) ?? []);
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setLoading(false);
    }
  }, []);
  React.useEffect(() => {
    void load();
  }, [load]);
  const kinds = Array.from(new Set(rows.map((r) => r.kind)));
  const items = rows.map((r) => ({ ...r, name: r.profileName ?? "" }));

  return (
    <SubPage slot="history">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs value="all" className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              <AnimatedTabsTrigger value="all">
                <span>Events</span>
                <TickingCount value={rows.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            <PageAction
              icon={<LuTrash2 className="size-4" />}
              label="Clear history"
              disabled={rows.length === 0 || clearing}
              onClick={() => setConfirmClear(true)}
            />
          </div>
          <div className="mt-4 flex min-h-0 flex-1 flex-col">
            <ManagedDataTable
              rows={items}
              loading={loading}
              search={(r) => `${r.profileName ?? ""} ${r.detail} ${r.kind}`}
              facets={[
                {
                  id: "kind",
                  label: "Event",
                  options: kinds.map((k) => ({
                    value: k,
                    label: kindMeta(k).label,
                    count: rows.filter((r) => r.kind === k).length,
                  })),
                },
              ]}
              filter={(r, values) => !values.kind?.length || values.kind.includes(r.kind)}
              columns={[
                {
                  id: "when",
                  size: 150,
                  header: "When",
                  cell: (r) => (
                    <span className="block truncate text-xs text-muted-foreground tabular-nums" title={formatDateTime(r.ts)}>
                      {timeAgo(r.ts)}
                    </span>
                  ),
                },
                {
                  id: "kind",
                  size: 150,
                  header: "Event",
                  cell: (r) => {
                    const meta = kindMeta(r.kind);
                    return <KindLabel icon={<meta.icon />}>{meta.label}</KindLabel>;
                  },
                },
                {
                  id: "profile",
                  size: 200,
                  header: t("profiles.table.profile", { defaultValue: "Profile" }),
                  cell: (r) => {
                    const profileId = r.profileId;
                    return profileId ? (
                      <button
                        type="button"
                        onClick={() => onOpenProfile(profileId)}
                        className="-ml-2 flex h-6 max-w-full min-w-0 cursor-pointer items-center rounded-md px-2 text-sm font-medium transition-colors duration-100 hover:bg-foreground/8"
                      >
                        <span className="truncate">{r.profileName || profileId}</span>
                      </button>
                    ) : (
                      <span className="block truncate text-sm text-muted-foreground">{r.profileName ?? "—"}</span>
                    );
                  },
                },
                {
                  id: "detail",
                  header: "Detail",
                  cell: (r) => <span className="block truncate text-sm">{r.detail}</span>,
                },
              ]}
              empty={
                <EntityEmptyState
                  entity="history"
                  icon={LuHistory}
                  title="No history yet"
                  description="Launches, stops, edits and proxy checks are listed here."
                />
              }
            />
          </div>
        </AnimatedTabs>
      </div>
      <DeleteConfirmationDialog
        isOpen={confirmClear}
        isLoading={clearing}
        onClose={() => setConfirmClear(false)}
        onConfirm={async () => {
          setClearing(true);
          try {
            await api.clearHistory();
            await load();
          } catch (error) {
            showErrorToast(errorText(error));
          } finally {
            setClearing(false);
            setConfirmClear(false);
          }
        }}
        title="Clear history?"
        description="Every event is removed. Profiles are not touched."
        confirmButtonText="Clear history"
      />
    </SubPage>
  );
}

export function ArchivesPage({ onImported }: { onImported: () => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = React.useState<ArchiveItem[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [file, setFile] = React.useState("");
  const [importing, setImporting] = React.useState(false);
  const load = React.useCallback(async () => {
    try {
      setRows((await api.archives()) ?? []);
    } catch {
      setRows([]);
    } finally {
      setLoading(false);
    }
  }, []);
  React.useEffect(() => {
    void load();
  }, [load]);
  const importArchive = async (path: string) => {
    setImporting(true);
    try {
      const profile = await api.importArchive(path);
      showSuccessToast(`Imported ${profile?.name ?? "profile"}`);
      setFile("");
      onImported();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setImporting(false);
    }
  };
  const items = rows.map((r) => ({ ...r, id: `${r.dir}/${r.file}`, name: r.profileName ?? r.file }));

  return (
    <SubPage slot="archives">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs value="all" className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              <AnimatedTabsTrigger value="all">
                <span>Archives</span>
                <TickingCount value={rows.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            <form
              className="flex items-center gap-1.5"
              onSubmit={(e) => {
                e.preventDefault();
                if (file.trim()) void importArchive(file.trim());
              }}
            >
              <Input
                variant="soft"
                value={file}
                onChange={(e) => setFile(e.target.value)}
                placeholder="Path to a .zip archive"
                className="h-8 w-64 font-mono text-xs md:text-xs"
              />
              <LoadingButton type="submit" size="sm" className="h-8 gap-1.5" isLoading={importing} disabled={!file.trim()}>
                <LuUpload className="size-3.5" />
                {t("common.buttons.import")}
              </LoadingButton>
            </form>
          </div>
          <div className="mt-4 flex min-h-0 flex-1 flex-col">
            <ManagedDataTable
              rows={items}
              loading={loading}
              search={(r) => `${r.file} ${r.profileName ?? ""}`}
              columns={[
                {
                  id: "file",
                  header: "File",
                  cell: (r) => (
                    <span className="flex min-w-0 items-center gap-2">
                      <LuArchive className="size-3.5 shrink-0 text-muted-foreground" />
                      <span className="truncate font-mono text-xs">{r.file}</span>
                    </span>
                  ),
                },
                {
                  id: "profile",
                  size: 180,
                  header: "Profile",
                  cell: (r) => <span className="block truncate text-sm">{r.profileName ?? "—"}</span>,
                },
                {
                  id: "size",
                  size: 100,
                  header: "Size",
                  cell: (r) => <span className="text-sm text-muted-foreground tabular-nums">{formatBytes(r.bytes)}</span>,
                },
                {
                  id: "when",
                  size: 120,
                  header: "Created",
                  cell: (r) => <span className="text-xs text-muted-foreground">{timeAgo(r.mtime)}</span>,
                },
                {
                  id: "actions",
                  size: 96,
                  header: <span className="sr-only">{t("common.labels.actions")}</span>,
                  cell: (r) => (
                    <div className="flex justify-end">
                      <LoadingButton
                        variant="soft"
                        size="sm"
                        isLoading={importing}
                        className="row-reveal h-7 rounded-lg text-xs"
                        onClick={() => void importArchive(`${r.dir}/${r.file}`)}
                      >
                        {t("common.buttons.import")}
                      </LoadingButton>
                    </div>
                  ),
                },
              ]}
              empty={
                <EntityEmptyState
                  entity="archives"
                  icon={LuArchive}
                  title="No archives yet"
                  description="Export a profile from its details to keep a portable copy here."
                />
              }
            />
          </div>
        </AnimatedTabs>
      </div>
    </SubPage>
  );
}
