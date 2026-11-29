import * as React from "react";
import { LuFolder, LuFolderTree, LuPlus, LuTag, LuTrash2 } from "react-icons/lu";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import { PageAction, RowAction, RowActions, TickingCount } from "@/components/entity-page";
import { ManagedDataTable } from "@/components/managed-data-table";
import { ProfileStatusChip, ProfileStatusesDialog } from "@/components/profile-statuses-dialog";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsContent,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { RippleButton } from "@/components/ui/ripple";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast } from "@/lib/toast-utils";
import type { Folder, Profile, Status } from "@/types";

/** Folders and statuses: the two ways the profile list is organized. */
export function GroupsPage({
  folders,
  statuses,
  profiles,
  onChanged,
  onOpenFolder,
}: {
  folders: Folder[];
  statuses: Status[];
  profiles: Profile[];
  onChanged: () => void;
  onOpenFolder: (folderId: string) => void;
}) {
  const { t } = useTranslation();
  const [tab, setTab] = React.useState("folders");
  const [newFolder, setNewFolder] = React.useState("");
  const [deleting, setDeleting] = React.useState<Folder | null>(null);
  const [statusesOpen, setStatusesOpen] = React.useState(false);
  const count = (fn: (p: Profile) => boolean) => profiles.filter(fn).length;

  const addFolder = async () => {
    const name = newFolder.trim();
    if (!name) return;
    try {
      await api.createFolder({ name });
      setNewFolder("");
      onChanged();
    } catch (error) {
      showErrorToast(errorText(error));
    }
  };

  return (
    <SubPage slot="groups">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs value={tab} onValueChange={setTab} className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              <AnimatedTabsTrigger value="folders">
                <span>Folders</span>
                <TickingCount value={folders.length} className="text-xs" />
              </AnimatedTabsTrigger>
              <AnimatedTabsTrigger value="statuses">
                <span>{t("profileStatuses.title")}</span>
                <TickingCount value={statuses.length} className="text-xs" />
              </AnimatedTabsTrigger>
            </AnimatedTabsList>
            {tab === "folders" ? (
              <form
                className="flex items-center gap-1.5"
                onSubmit={(e) => {
                  e.preventDefault();
                  void addFolder();
                }}
              >
                <Input
                  variant="soft"
                  value={newFolder}
                  onChange={(e) => setNewFolder(e.target.value)}
                  placeholder="New folder name"
                  className="h-8 w-48 text-xs md:text-xs"
                />
                <Button type="submit" size="sm" className="h-8 gap-1.5" disabled={!newFolder.trim()}>
                  <LuPlus className="size-3.5" />
                  {t("common.buttons.add")}
                </Button>
              </form>
            ) : (
              <PageAction primary icon={<LuTag className="size-4" />} label={t("profileStatuses.manage")} onClick={() => setStatusesOpen(true)} />
            )}
          </div>

          <AnimatedTabsContent value="folders" className="mt-4 min-h-0 flex-1 flex-col data-[state=active]:flex">
            <ManagedDataTable
              rows={folders}
              search={(f) => f.name}
              columns={[
                {
                  id: "name",
                  header: t("common.labels.name"),
                  cell: (f) => (
                    <button
                      type="button"
                      onClick={() => onOpenFolder(f.id)}
                      className="flex h-6 min-w-0 cursor-pointer items-center gap-2 rounded-md px-2 -ml-2 transition-colors duration-100 hover:bg-foreground/8"
                    >
                      <LuFolder className="size-3.5 shrink-0 text-muted-foreground" />
                      <span className="truncate font-medium">{f.name}</span>
                    </button>
                  ),
                },
                {
                  id: "profiles",
                  size: 120,
                  header: t("profiles.title"),
                  cell: (f) => <span className="text-sm text-muted-foreground tabular-nums">{count((p) => p.folderId === f.id)}</span>,
                },
                {
                  id: "running",
                  size: 120,
                  header: t("common.status.running"),
                  cell: (f) => (
                    <span className="text-sm text-muted-foreground tabular-nums">
                      {count((p) => p.folderId === f.id && p.running)}
                    </span>
                  ),
                },
                {
                  id: "actions",
                  size: 52,
                  header: <span className="sr-only">{t("common.labels.actions")}</span>,
                  cell: (f) => (
                    <RowActions>
                      <RowAction label={t("common.buttons.delete")} icon={<LuTrash2 />} tone="destructive" onClick={() => setDeleting(f)} />
                    </RowActions>
                  ),
                },
              ]}
              empty={
                <EntityEmptyState
                  entity="folders"
                  icon={LuFolderTree}
                  title="No folders yet"
                  description="Folders appear as tabs above the profile list."
                />
              }
            />
          </AnimatedTabsContent>

          <AnimatedTabsContent value="statuses" className="mt-4 min-h-0 flex-1 flex-col data-[state=active]:flex">
            <ManagedDataTable
              rows={statuses}
              search={(s) => s.name}
              columns={[
                {
                  id: "name",
                  header: t("common.labels.name"),
                  cell: (s) => <ProfileStatusChip status={s} />,
                },
                {
                  id: "profiles",
                  size: 120,
                  header: t("profiles.title"),
                  cell: (s) => <span className="text-sm text-muted-foreground tabular-nums">{count((p) => p.statusId === s.id)}</span>,
                },
              ]}
              empty={
                <EntityEmptyState entity="statuses" icon={LuTag} title={t("profileStatuses.empty")} description={t("profileStatuses.description")}>
                  <RippleButton size="sm" className="gap-2" onClick={() => setStatusesOpen(true)}>
                    <LuPlus className="size-4" />
                    {t("profileStatuses.manage")}
                  </RippleButton>
                </EntityEmptyState>
              }
            />
          </AnimatedTabsContent>
        </AnimatedTabs>
      </div>

      <ProfileStatusesDialog
        isOpen={statusesOpen}
        onClose={() => setStatusesOpen(false)}
        statuses={statuses}
        profiles={profiles}
        onChanged={onChanged}
      />
      <DeleteConfirmationDialog
        isOpen={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={async () => {
          if (!deleting) return;
          try {
            await api.deleteFolder(deleting.id);
            onChanged();
          } catch (error) {
            showErrorToast(errorText(error));
          } finally {
            setDeleting(null);
          }
        }}
        title={`Delete “${deleting?.name ?? ""}”?`}
        description="Its profiles stay and move out of the folder."
        confirmButtonText={t("common.buttons.delete")}
      />
    </SubPage>
  );
}
