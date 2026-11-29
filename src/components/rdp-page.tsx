import * as React from "react";
import { LuActivity, LuCheck, LuCircleDashed, LuKeyRound, LuMonitor, LuPencil, LuPlay, LuPlus, LuTrash2, LuX } from "react-icons/lu";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import {
  type CheckState,
  CheckPill,
  CheckSpinner,
  PageAction,
  RowAction,
  RowActions,
  TickingCount,
} from "@/components/entity-page";
import { ManagedDataTable } from "@/components/managed-data-table";
import { RdpFormDialog, type RdpSubmit } from "@/components/rdp-form-dialog";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsContent,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { RippleButton } from "@/components/ui/ripple";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { api } from "@/lib/api";
import { errorText, parseTags } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { RdpServer } from "@/types";

type CheckResult = { ok: boolean; error?: string; ms?: number; when: number };

const TAG_CLASS = "bg-foreground/8 text-foreground/80";

/** A TCP ping of the server's RDP port, as a pill like a proxy check. */
function RdpCheckPill({
  result,
  checking,
  onCheck,
}: {
  result?: CheckResult;
  checking: boolean;
  onCheck: () => void;
}) {
  const state: CheckState = checking ? "checking" : !result ? "idle" : result.ok ? "ok" : "failed";
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <CheckPill
          state={state}
          resultKey={result?.when}
          aria-busy={checking}
          onClick={onCheck}
          icon={
            state === "checking" ? (
              <CheckSpinner />
            ) : state === "ok" ? (
              <LuCheck className="text-success-text" />
            ) : state === "failed" ? (
              <LuX />
            ) : (
              <LuCircleDashed />
            )
          }
        >
          {state === "checking"
            ? "Checking…"
            : state === "ok"
              ? result?.ms != null
                ? `Reachable · ${result.ms} ms`
                : "Reachable"
              : state === "failed"
                ? result?.error || "Unreachable"
                : "Not checked"}
        </CheckPill>
      </TooltipTrigger>
      <TooltipContent>
        <p>{checking ? "Pinging the RDP port…" : result ? "Check again" : "Check this server"}</p>
      </TooltipContent>
    </Tooltip>
  );
}

export function RdpPage({ autoOpenForm = false }: { autoOpenForm?: boolean }) {
  const [servers, setServers] = React.useState<RdpServer[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [formOpen, setFormOpen] = React.useState(autoOpenForm);
  const [editing, setEditing] = React.useState<RdpServer | null>(null);
  const [deleting, setDeleting] = React.useState<RdpServer | null>(null);
  const [isDeleting, setIsDeleting] = React.useState(false);
  const [checks, setChecks] = React.useState<Record<string, CheckResult>>({});
  const [checking, setChecking] = React.useState<Set<string>>(new Set());
  const [connecting, setConnecting] = React.useState<Set<string>>(new Set());

  const load = React.useCallback(async () => {
    try {
      setServers((await api.rdp()) ?? []);
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setLoading(false);
    }
  }, []);

  React.useEffect(() => {
    void load();
  }, [load]);

  const openCreate = () => {
    setEditing(null);
    setFormOpen(true);
  };

  const submit: RdpSubmit = async (data, id) => {
    try {
      if (id) await api.updateRdp(id, data);
      else await api.createRdp(data);
      showSuccessToast(id ? "RDP server saved" : "RDP server added");
      await load();
      return true;
    } catch (error) {
      showErrorToast(errorText(error));
      return false;
    }
  };

  const remove = async (server: RdpServer) => {
    setIsDeleting(true);
    try {
      await api.deleteRdp(server.id);
      showSuccessToast("RDP server deleted");
      await load();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setIsDeleting(false);
      setDeleting(null);
    }
  };

  const connect = async (server: RdpServer) => {
    setConnecting((s) => new Set(s).add(server.id));
    try {
      await api.openRdp(server.id);
      showSuccessToast(`Connecting to ${server.name}…`);
      await load();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setConnecting((s) => {
        const n = new Set(s);
        n.delete(server.id);
        return n;
      });
    }
  };

  const check = async (server: RdpServer) => {
    setChecking((s) => new Set(s).add(server.id));
    try {
      const res = await api.checkRdp(server.id);
      setChecks((c) => ({ ...c, [server.id]: { ...res, when: Date.now() } }));
    } catch (error) {
      setChecks((c) => ({ ...c, [server.id]: { ok: false, error: errorText(error), when: Date.now() } }));
    } finally {
      setChecking((s) => {
        const n = new Set(s);
        n.delete(server.id);
        return n;
      });
    }
  };

  return (
    <SubPage slot="rdp">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs defaultValue="rdp" className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              <AnimatedTabsTrigger value="rdp">
                <span>Servers</span>
                <TickingCount value={servers.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            <div className="flex items-center gap-2">
              <PageAction
                icon={<LuActivity className="size-4" />}
                label="Check all"
                disabled={servers.length === 0}
                onClick={() => {
                  for (const s of servers) void check(s);
                }}
              />
              <PageAction
                primary
                data-slot="new-rdp"
                icon={<LuPlus className="size-4" />}
                label="New server"
                onClick={openCreate}
              />
            </div>
          </div>

          <AnimatedTabsContent value="rdp" className="mt-4 min-h-0 flex-1 flex-col data-[state=active]:flex">
            <ManagedDataTable
              rows={servers}
              loading={loading}
              search={(s) => `${s.name} ${s.host} ${s.username} ${s.tags} ${s.notes}`}
              columns={[
                {
                  id: "name",
                  header: "Name",
                  cell: (s) => (
                    <span className="flex min-w-0 flex-col">
                      <span className="block truncate font-medium">{s.name}</span>
                      {s.notes && (
                        <span className="block truncate text-[11px] text-muted-foreground">{s.notes}</span>
                      )}
                    </span>
                  ),
                },
                {
                  id: "server",
                  size: 230,
                  header: "Server",
                  cell: (s) => (
                    <span className="block truncate font-mono text-xs text-muted-foreground">
                      {s.host}:{s.port}
                    </span>
                  ),
                },
                {
                  id: "username",
                  size: 150,
                  header: "Username",
                  cell: (s) =>
                    s.username ? (
                      <span className="flex min-w-0 items-center gap-1.5">
                        <span className="truncate font-mono text-xs text-muted-foreground">{s.username}</span>
                        {s.hasPassword && (
                          <Tooltip>
                            <TooltipTrigger asChild>
                              <span className="inline-flex shrink-0 text-muted-foreground/70" aria-label="Password saved">
                                <LuKeyRound className="size-3" />
                              </span>
                            </TooltipTrigger>
                            <TooltipContent>
                              <p>Password saved</p>
                            </TooltipContent>
                          </Tooltip>
                        )}
                      </span>
                    ) : (
                      <span className="text-sm text-muted-foreground opacity-50">—</span>
                    ),
                },
                {
                  id: "tags",
                  size: 150,
                  header: "Tags",
                  cell: (s) => {
                    const tags = parseTags(s.tags);
                    if (tags.length === 0) return <span className="text-sm text-muted-foreground opacity-50">—</span>;
                    return (
                      <span className="flex min-w-0 items-center gap-1 overflow-hidden">
                        {tags.slice(0, 2).map((tag) => (
                          <Badge
                            key={tag}
                            variant="soft"
                            className={`min-w-0 shrink truncate border-transparent px-2 py-0 text-xs ${TAG_CLASS}`}
                          >
                            {tag}
                          </Badge>
                        ))}
                        {tags.length > 2 && (
                          <Badge variant="soft" className="shrink-0 px-1.5 py-0 text-xs text-muted-foreground">
                            +{tags.length - 2}
                          </Badge>
                        )}
                      </span>
                    );
                  },
                },
                {
                  id: "check",
                  size: 160,
                  header: "Status",
                  cell: (s) => (
                    <RdpCheckPill
                      result={checks[s.id]}
                      checking={checking.has(s.id)}
                      onCheck={() => void check(s)}
                    />
                  ),
                },
                {
                  id: "lastOpen",
                  size: 110,
                  header: "Last opened",
                  cell: (s) =>
                    s.lastOpen ? (
                      <span className="text-xs text-muted-foreground tabular-nums">{s.lastOpen}</span>
                    ) : (
                      <span className="text-sm text-muted-foreground opacity-50">Never</span>
                    ),
                },
                {
                  id: "actions",
                  size: 150,
                  header: <span className="sr-only">Actions</span>,
                  cell: (s) => (
                    <RowActions>
                      <Button
                        type="button"
                        variant="soft"
                        size="sm"
                        data-slot="rdp-connect"
                        aria-label={`Connect to ${s.name}`}
                        aria-busy={connecting.has(s.id)}
                        disabled={connecting.has(s.id)}
                        className="mr-1 h-7 gap-1.5 rounded-md px-2.5 text-xs [&_svg]:size-3"
                        onClick={() => void connect(s)}
                      >
                        {connecting.has(s.id) ? <CheckSpinner /> : <LuPlay />}
                        Connect
                      </Button>
                      <RowAction
                        label="Edit server"
                        icon={<LuPencil />}
                        onClick={() => {
                          setEditing(s);
                          setFormOpen(true);
                        }}
                      />
                      <RowAction
                        label="Delete server"
                        icon={<LuTrash2 />}
                        tone="destructive"
                        onClick={() => setDeleting(s)}
                      />
                    </RowActions>
                  ),
                },
              ]}
              empty={
                <EntityEmptyState
                  entity="rdp"
                  icon={LuMonitor}
                  title="No RDP servers yet"
                  description="Save a remote desktop once, then connect with one click. Passwords stay on this machine."
                >
                  <RippleButton size="sm" className="gap-2" onClick={openCreate}>
                    <LuPlus className="size-4" />
                    New server
                  </RippleButton>
                </EntityEmptyState>
              }
            />
          </AnimatedTabsContent>
        </AnimatedTabs>
      </div>

      <RdpFormDialog
        isOpen={formOpen}
        onClose={() => setFormOpen(false)}
        editingServer={editing}
        onSubmit={submit}
      />
      <DeleteConfirmationDialog
        isOpen={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => (deleting ? remove(deleting) : undefined)}
        title="Delete RDP server?"
        description={`“${deleting?.name ?? ""}” and its saved password will be removed.`}
        confirmButtonText="Delete"
        isLoading={isDeleting}
      />
    </SubPage>
  );
}
