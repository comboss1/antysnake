import {
  LuCheck,
  LuCopy,
  LuFolder,
  LuFolderInput,
  LuFolderOpen,
  LuInfo,
  LuLayoutTemplate,
  LuPencil,
  LuPlay,
  LuSquare,
  LuSquareStack,
  LuTag,
  LuTrash2,
  LuZap,
} from "react-icons/lu";
import { ProfileStatusChip } from "@/components/profile-statuses-dialog";
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuLabel,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
} from "@/components/ui/context-menu";
import { useTranslation } from "@/i18n";
import { keyToken } from "@/lib/shortcuts";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { Folder, Profile as BrowserProfile, Status } from "@/types";

export interface RowMenuActions {
  isRunning: boolean;
  /** Launch or stop is possible right now. */
  canToggleRun: boolean;
  canRename: boolean;
  canTrash: boolean;
  onToggleRun: () => void;
  onOpenDetails: () => void;
  onRename: () => void;
  onDuplicate?: () => void;
  onMoveToGroup?: () => void;
  onOpenFolder?: () => void;
  onSaveTemplate?: () => void;
  onSaveQuickPreset?: () => void;
  onTrash?: () => void;
}

/** The right-click menu of one profile row. */
export function RowContextMenuContent({
  profile,
  actions,
  statuses,
  folders,
  onSetStatus,
  onSetFolder,
  onCloseAutoFocus,
}: {
  profile: BrowserProfile;
  actions: RowMenuActions;
  statuses: Status[];
  folders: Folder[];
  onSetStatus: (statusId: string) => void;
  onSetFolder: (folderId: string) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const { t } = useTranslation();
  const mod = keyToken("mod").glyph;
  const enter = keyToken("enter").glyph;

  const copyId = async () => {
    try {
      await navigator.clipboard.writeText(profile.id);
      showSuccessToast(t("toasts.success.copied"));
    } catch {
      showErrorToast(t("toasts.error.copyFailed"));
    }
  };

  return (
    <ContextMenuContent
      data-slot="profile-row-menu"
      data-profile-id={profile.id}
      className="min-w-52"
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <ContextMenuLabel className="max-w-64">{profile.name}</ContextMenuLabel>
      <ContextMenuItem disabled={!actions.canToggleRun} onSelect={actions.onToggleRun}>
        {actions.isRunning ? <LuSquare className="fill-current" /> : <LuPlay className="fill-current" />}
        {actions.isRunning ? t("profiles.actions.stop") : t("profiles.actions.launch")}
        <ContextMenuShortcut>{`${mod}${enter}`}</ContextMenuShortcut>
      </ContextMenuItem>
      <ContextMenuItem onSelect={actions.onOpenDetails}>
        <LuInfo />
        {t("profileTable.menu.openDetails")}
      </ContextMenuItem>
      <ContextMenuItem disabled={!actions.canRename} onSelect={actions.onRename}>
        <LuPencil />
        {t("profileTable.menu.rename")}
        <ContextMenuShortcut>F2</ContextMenuShortcut>
      </ContextMenuItem>
      {actions.onDuplicate && (
        <ContextMenuItem onSelect={actions.onDuplicate}>
          <LuSquareStack />
          {t("profileInfo.duplicate")}
        </ContextMenuItem>
      )}
      <ContextMenuSub>
        <ContextMenuSubTrigger>
          <LuTag />
          {t("profileStatuses.column")}
        </ContextMenuSubTrigger>
        <ContextMenuSubContent className="min-w-44">
          <ContextMenuItem onSelect={() => onSetStatus("")}>
            <LuCheck className={profile.statusId ? "opacity-0" : ""} />
            {t("profileStatuses.none")}
          </ContextMenuItem>
          {statuses.map((status) => (
            <ContextMenuItem key={status.id} onSelect={() => onSetStatus(status.id)}>
              <LuCheck className={profile.statusId === status.id ? "" : "opacity-0"} />
              <ProfileStatusChip status={status} />
            </ContextMenuItem>
          ))}
        </ContextMenuSubContent>
      </ContextMenuSub>
      <ContextMenuSub>
        <ContextMenuSubTrigger>
          <LuFolderInput />
          {t("profileTable.menu.moveToGroup")}
        </ContextMenuSubTrigger>
        <ContextMenuSubContent className="min-w-44">
          <ContextMenuItem onSelect={() => onSetFolder("")}>
            <LuCheck className={profile.folderId ? "opacity-0" : ""} />
            {t("groups.noGroup")}
          </ContextMenuItem>
          {folders.map((folder) => (
            <ContextMenuItem key={folder.id} onSelect={() => onSetFolder(folder.id)}>
              <LuCheck className={profile.folderId === folder.id ? "" : "opacity-0"} />
              <LuFolder className="text-muted-foreground" />
              {folder.name}
            </ContextMenuItem>
          ))}
        </ContextMenuSubContent>
      </ContextMenuSub>
      <ContextMenuItem onSelect={() => void copyId()}>
        <LuCopy />
        {t("profileTable.menu.copyId")}
      </ContextMenuItem>
      <ContextMenuSeparator />
      {actions.onOpenFolder && (
        <ContextMenuItem onSelect={actions.onOpenFolder}>
          <LuFolderOpen />
          Open data folder
        </ContextMenuItem>
      )}
      {actions.onSaveTemplate && (
        <ContextMenuItem onSelect={actions.onSaveTemplate}>
          <LuLayoutTemplate />
          Save as template
        </ContextMenuItem>
      )}
      {actions.onSaveQuickPreset && (
        <ContextMenuItem onSelect={actions.onSaveQuickPreset}>
          <LuZap />
          Save as quick preset
        </ContextMenuItem>
      )}
      {actions.onTrash && (
        <>
          <ContextMenuSeparator />
          <ContextMenuItem
            variant="destructive"
            disabled={!actions.canTrash}
            onSelect={actions.onTrash}
          >
            <LuTrash2 />
            {t("profileTable.menu.moveToTrash")}
            <ContextMenuShortcut>{keyToken("backspace").glyph}</ContextMenuShortcut>
          </ContextMenuItem>
        </>
      )}
    </ContextMenuContent>
  );
}
