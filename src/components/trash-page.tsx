import { motion } from "motion/react";
import * as React from "react";
import { LuRotateCcw, LuTrash2 } from "react-icons/lu";
import {
  DataTableActionBar,
  DataTableActionBarAction,
  DataTableActionBarSelection,
} from "@/components/data-table-action-bar";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import { KindLabel, PageAction, RowAction, RowActions, TickingCount } from "@/components/entity-page";
import { ManagedDataTable } from "@/components/managed-data-table";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { MOTION_DURATION, MOTION_EASE_OUT } from "@/lib/motion";
import { errorText, timeAgo } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { TrashItem } from "@/types";

const RETENTION_DAYS = 30;

/** How much of the retention window is left, as a draining ring. */
function RetentionRing({ deletedAt }: { deletedAt: number }) {
  const animate = useMotionAllowed();
  const age = Date.now() / 1000 - deletedAt;
  const left = Math.max(0, 1 - age / (RETENTION_DAYS * 86400));
  const warning = left < 0.2;
  return (
    <svg
      data-slot="trash-retention-ring"
      viewBox="0 0 16 16"
      className="size-3.5 shrink-0 -rotate-90"
      fill="none"
      strokeWidth={2}
      strokeLinecap="round"
      aria-hidden="true"
    >
      <circle cx={8} cy={8} r={6} className="stroke-border" />
      <motion.circle
        cx={8}
        cy={8}
        r={6}
        className={warning ? "stroke-warning-text" : "stroke-foreground"}
        initial={animate ? { pathLength: 1 } : false}
        animate={{ pathLength: left }}
        transition={{ duration: animate ? MOTION_DURATION.draw : 0, ease: MOTION_EASE_OUT }}
      />
    </svg>
  );
}

export function TrashPage({ onRestored }: { onRestored: () => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = React.useState<TrashItem[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [selection, setSelection] = React.useState<Set<string>>(new Set());
  const [toPurge, setToPurge] = React.useState<TrashItem[]>([]);
  const [isPurging, setIsPurging] = React.useState(false);

  const reload = React.useCallback(async () => {
    try {
      setRows((await api.trash()) ?? []);
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setLoading(false);
    }
  }, []);
  React.useEffect(() => {
    void reload();
  }, [reload]);

  const restore = async (items: TrashItem[]) => {
    try {
      for (const item of items) await api.restore(item.id);
      showSuccessToast(items.length === 1 ? `Restored ${items[0].name}` : `Restored ${items.length} profiles`);
      setSelection(new Set());
      await reload();
      onRestored();
    } catch (error) {
      showErrorToast(errorText(error));
    }
  };
  const purge = async () => {
    setIsPurging(true);
    try {
      for (const item of toPurge) await api.purge(item.id);
      setSelection(new Set());
      await reload();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setIsPurging(false);
      setToPurge([]);
    }
  };

  return (
    <SubPage slot="trash">
      <div data-slot="trash-page" className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs value="all" className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList hidden={rows.length === 0} aria-label="Kind">
              <AnimatedTabsTrigger value="all">
                <span>{t("profiles.title")}</span>
                <TickingCount value={rows.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            <PageAction
              className="ml-auto"
              icon={<LuTrash2 className="size-4" />}
              label={t("trash.emptyTrash")}
              disabled={rows.length === 0 || loading}
              onClick={() => setToPurge(rows)}
            />
          </div>
          {rows.length > 0 && (
            <p className="mt-2 shrink-0 text-xs text-muted-foreground">
              Deleted profiles wait here for {RETENTION_DAYS} days. Restore brings back the profile and, where it was kept, its data.
            </p>
          )}
          <div className="mt-4 flex min-h-0 flex-1 flex-col">
            <ManagedDataTable
              rows={rows}
              loading={loading}
              selection={selection}
              onSelectionChange={setSelection}
              search={(r) => r.name}
              columns={[
                {
                  id: "name",
                  header: t("common.labels.name"),
                  cell: (r) => <span className="block truncate font-medium">{r.name}</span>,
                },
                {
                  id: "data",
                  size: 140,
                  header: "Data",
                  cell: (r) => <KindLabel>{r.dataKept ? "Kept" : "Profile only"}</KindLabel>,
                },
                {
                  id: "deleted",
                  size: 160,
                  header: "Deleted",
                  cell: (r) => (
                    <span className="flex items-center gap-2 text-sm text-muted-foreground">
                      <RetentionRing deletedAt={r.deletedAt} />
                      {timeAgo(r.deletedAt)}
                    </span>
                  ),
                },
                {
                  id: "actions",
                  size: 76,
                  header: <span className="sr-only">{t("common.labels.actions")}</span>,
                  cell: (r) => (
                    <RowActions>
                      <RowAction label={t("trash.restore")} icon={<LuRotateCcw />} onClick={() => void restore([r])} />
                      <RowAction
                        label={t("trash.deleteForever")}
                        icon={<LuTrash2 />}
                        tone="destructive"
                        onClick={() => setToPurge([r])}
                      />
                    </RowActions>
                  ),
                },
              ]}
              empty={
                <EntityEmptyState entity="trash" icon={LuTrash2} title={t("trash.empty")} description={t("trash.emptyHint")} />
              }
            />
          </div>
        </AnimatedTabs>
      </div>

      <DataTableActionBar table={{ selected: selection.size, clear: () => setSelection(new Set()) }}>
        <DataTableActionBarSelection table={{ selected: selection.size, clear: () => setSelection(new Set()) }} />
        <DataTableActionBarAction
          tooltip={t("trash.restore")}
          onClick={() => void restore(rows.filter((r) => selection.has(r.id)))}
        >
          <LuRotateCcw />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip={t("trash.deleteForever")}
          onClick={() => setToPurge(rows.filter((r) => selection.has(r.id)))}
          variant="destructive"
          className="bg-destructive/12 text-destructive-text hover:bg-destructive/20"
        >
          <LuTrash2 />
        </DataTableActionBarAction>
      </DataTableActionBar>

      <DeleteConfirmationDialog
        isOpen={toPurge.length > 0}
        onClose={() => !isPurging && setToPurge([])}
        onConfirm={purge}
        title={t("trash.confirmDeleteForeverTitle")}
        description={
          toPurge.length === 1
            ? t("trash.confirmDeleteForeverDescription", { name: toPurge[0].name })
            : t("trash.confirmEmptyDescription", { count: toPurge.length })
        }
        confirmButtonText={t("trash.deleteForever")}
        isLoading={isPurging}
      />
    </SubPage>
  );
}
