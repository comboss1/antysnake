import * as React from "react";
import { LuActivity, LuPencil, LuPlus, LuRefreshCw, LuTrash2, LuWifi } from "react-icons/lu";
import {
  DataTableActionBar,
  DataTableActionBarAction,
  DataTableActionBarSelection,
} from "@/components/data-table-action-bar";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import { KindLabel, PageAction, RowAction, RowActions, TickingCount } from "@/components/entity-page";
import { ManagedDataTable } from "@/components/managed-data-table";
import { ProxyCheckPill } from "@/components/proxy-check-pill";
import { ProxyFormDialog } from "@/components/proxy-form-dialog";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsContent,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
import { RippleButton } from "@/components/ui/ripple";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { Profile, Proxy } from "@/types";

export function ProxyManagementPage({
  proxies,
  profiles,
  onChanged,
  autoOpenForm = false,
}: {
  proxies: Proxy[];
  profiles: Profile[];
  onChanged: () => void;
  autoOpenForm?: boolean;
}) {
  const { t } = useTranslation();
  const [formOpen, setFormOpen] = React.useState(autoOpenForm);
  const [editing, setEditing] = React.useState<Proxy | null>(null);
  const [deleting, setDeleting] = React.useState<Proxy | null>(null);
  const [selection, setSelection] = React.useState<Set<string>>(new Set());
  const [isDeleting, setIsDeleting] = React.useState(false);

  const usage = React.useMemo(() => {
    const counts: Record<string, number> = {};
    for (const p of profiles) if (p.proxyId) counts[p.proxyId] = (counts[p.proxyId] ?? 0) + 1;
    return counts;
  }, [profiles]);

  const openCreate = () => {
    setEditing(null);
    setFormOpen(true);
  };

  const submit = async (data: Partial<Proxy>, id?: string) => {
    try {
      if (id) await api.updateProxy(id, data);
      else await api.createProxy(data);
      showSuccessToast(id ? "Proxy saved" : "Proxy added");
      onChanged();
      return true;
    } catch (error) {
      showErrorToast(errorText(error));
      return false;
    }
  };

  const remove = async (targets: Proxy[]) => {
    setIsDeleting(true);
    try {
      for (const proxy of targets) await api.deleteProxy(proxy.id);
      showSuccessToast(targets.length === 1 ? "Proxy deleted" : `${targets.length} proxies deleted`);
      setSelection(new Set());
      onChanged();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setIsDeleting(false);
      setDeleting(null);
    }
  };

  const checkSelected = async () => {
    for (const id of selection) await api.checkProxy(id).catch(() => null);
    onChanged();
  };

  const repin = async (proxy: Proxy) => {
    try {
      const result = await api.repinProxy(proxy.id);
      showSuccessToast(result?.ip ? `Re-pinned to ${result.ip}` : "Proxy re-pinned");
      onChanged();
    } catch (error) {
      showErrorToast(errorText(error));
    }
  };

  return (
    <SubPage slot="proxies">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs defaultValue="proxies" className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              <AnimatedTabsTrigger value="proxies">
                <span>{t("proxies.management.tabProxies")}</span>
                <TickingCount value={proxies.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            <div className="flex items-center gap-2">
              <PageAction
                icon={<LuActivity className="size-4" />}
                label="Check all"
                disabled={proxies.length === 0}
                onClick={async () => {
                  for (const p of proxies) await api.checkProxy(p.id).catch(() => null);
                  onChanged();
                }}
              />
              <PageAction
                primary
                data-slot="new-proxy"
                icon={<LuPlus className="size-4" />}
                label={t("proxies.management.newProxy")}
                onClick={openCreate}
              />
            </div>
          </div>

          <AnimatedTabsContent value="proxies" className="mt-4 min-h-0 flex-1 flex-col data-[state=active]:flex">
            <ManagedDataTable
              rows={proxies}
              selection={selection}
              onSelectionChange={setSelection}
              search={(p) => `${p.name} ${p.host} ${p.login}`}
              facets={[
                {
                  id: "type",
                  label: t("proxies.management.protocolCol"),
                  options: (["http", "socks5", "socks4"] as const).map((type) => ({
                    value: type,
                    label: type.toUpperCase(),
                    count: proxies.filter((p) => p.type === type).length,
                  })),
                },
                {
                  id: "check",
                  label: t("common.labels.status"),
                  options: [
                    { value: "ok", label: "Working", count: proxies.filter((p) => p.lastCheck?.ok).length },
                    { value: "failed", label: "Failed", count: proxies.filter((p) => p.lastCheck && !p.lastCheck.ok).length },
                    { value: "idle", label: "Not checked", count: proxies.filter((p) => !p.lastCheck).length },
                  ],
                },
              ]}
              filter={(p, values) =>
                (!values.type?.length || values.type.includes(p.type)) &&
                (!values.check?.length ||
                  values.check.includes(!p.lastCheck ? "idle" : p.lastCheck.ok ? "ok" : "failed"))
              }
              columns={[
                {
                  id: "name",
                  header: t("common.labels.name"),
                  cell: (p) => <span className="block truncate font-medium">{p.name}</span>,
                },
                {
                  id: "protocol",
                  size: 110,
                  header: t("proxies.management.protocolCol"),
                  cell: (p) => <KindLabel>{p.type.toUpperCase()}</KindLabel>,
                },
                {
                  id: "hostPort",
                  size: 280,
                  header: t("proxies.management.hostPort"),
                  cell: (p) => (
                    <span className="block truncate font-mono text-xs text-muted-foreground">
                      {p.host}:{p.port}
                    </span>
                  ),
                },
                {
                  id: "login",
                  size: 170,
                  header: t("proxies.form.username"),
                  cell: (p) =>
                    p.login ? (
                      <span className="block truncate font-mono text-xs text-muted-foreground">{p.login}</span>
                    ) : (
                      <span className="text-sm text-muted-foreground opacity-50">—</span>
                    ),
                },
                {
                  id: "check",
                  size: 150,
                  header: t("common.labels.status"),
                  cell: (p) => <ProxyCheckPill proxy={p} onChecked={onChanged} />,
                },
                {
                  id: "usage",
                  size: 72,
                  header: t("proxies.management.usage"),
                  cell: (p) => (
                    <span className="text-sm text-muted-foreground tabular-nums">{usage[p.id] ?? 0}</span>
                  ),
                },
                {
                  id: "actions",
                  size: 76,
                  header: <span className="sr-only">{t("common.labels.actions")}</span>,
                  cell: (p) => (
                    <RowActions>
                      {p.changeUrl && (
                        <RowAction
                          label="Re-pin IP"
                          icon={<LuRefreshCw />}
                          onClick={() => void repin(p)}
                        />
                      )}
                      <RowAction
                        label={t("proxies.management.editProxy")}
                        icon={<LuPencil />}
                        onClick={() => {
                          setEditing(p);
                          setFormOpen(true);
                        }}
                      />
                      <RowAction
                        label={t("proxies.management.deleteProxy")}
                        tooltip={
                          usage[p.id] ? t("proxies.management.cannotDelete", { count: usage[p.id] }) : undefined
                        }
                        icon={<LuTrash2 />}
                        tone="destructive"
                        disabled={(usage[p.id] ?? 0) > 0}
                        onClick={() => setDeleting(p)}
                      />
                    </RowActions>
                  ),
                },
              ]}
              empty={
                <EntityEmptyState
                  entity="proxies"
                  icon={LuWifi}
                  title={t("entities.empty.proxies.title")}
                  description={t("entities.empty.proxies.body")}
                >
                  <RippleButton size="sm" className="gap-2" onClick={openCreate}>
                    <LuPlus className="size-4" />
                    {t("proxies.management.newProxy")}
                  </RippleButton>
                </EntityEmptyState>
              }
            />
          </AnimatedTabsContent>
        </AnimatedTabs>
      </div>

      <ProxyFormDialog
        isOpen={formOpen}
        onClose={() => setFormOpen(false)}
        editingProxy={editing}
        onSubmit={submit}
      />
      <DeleteConfirmationDialog
        isOpen={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => (deleting ? remove([deleting]) : undefined)}
        title={t("proxies.management.deleteTitle")}
        description={t("proxies.management.deleteDescription", { name: deleting?.name ?? "" })}
        confirmButtonText={t("common.buttons.delete")}
        isLoading={isDeleting}
      />
      <DataTableActionBar table={{ selected: selection.size, clear: () => setSelection(new Set()) }}>
        <DataTableActionBarSelection table={{ selected: selection.size, clear: () => setSelection(new Set()) }} />
        <DataTableActionBarAction tooltip={t("proxies.management.checkSelected")} onClick={() => void checkSelected()}>
          <LuActivity />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip={t("common.buttons.delete")}
          onClick={() => void remove(proxies.filter((p) => selection.has(p.id) && !usage[p.id]))}
          variant="destructive"
          className="bg-destructive/12 text-destructive-text hover:bg-destructive/20"
        >
          <LuTrash2 />
        </DataTableActionBarAction>
      </DataTableActionBar>
    </SubPage>
  );
}
