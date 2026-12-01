/**
 * The small one-question dialogs: duplicate (Donut's CloneProfileDialog),
 * move to folder, save as template, launch password and about.
 */
import * as React from "react";
import { LuCheck, LuDownload, LuFolder } from "react-icons/lu";
import { AppLogo } from "@/components/icons/app-logo";
import { LoadingButton } from "@/components/loading-button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RippleButton } from "@/components/ui/ripple";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import { cn } from "@/lib/utils";
import type { Folder, Profile } from "@/types";

export function CloneProfileDialog({
  profile,
  onClose,
  onClone,
}: {
  profile: Profile | null;
  onClose: () => void;
  onClone: (profile: Profile, name: string, withData: boolean) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [name, setName] = React.useState("");
  const [withData, setWithData] = React.useState(false);
  const [isLoading, setIsLoading] = React.useState(false);
  React.useEffect(() => {
    if (profile) {
      setName(`${profile.name} copy`);
      setWithData(false);
    }
  }, [profile]);
  const handleClone = async () => {
    if (!profile || !name.trim()) return;
    setIsLoading(true);
    try {
      if (await onClone(profile, name.trim(), withData)) onClose();
    } finally {
      setIsLoading(false);
    }
  };
  return (
    <Dialog open={profile !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("profileInfo.clone.title")}</DialogTitle>
          <DialogDescription>{t("profileInfo.clone.description")}</DialogDescription>
        </DialogHeader>
        <Input
          value={name}
          autoFocus
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void handleClone();
          }}
          placeholder={t("profileInfo.clone.namePlaceholder")}
          disabled={isLoading}
        />
        <Label className="flex cursor-pointer items-start gap-2.5 rounded-lg bg-foreground/5 px-3 py-2.5 font-normal">
          <Checkbox checked={withData} onCheckedChange={(c) => setWithData(c === true)} className="mt-0.5" />
          <span className="flex flex-col gap-0.5">
            <span className="text-sm font-medium">Copy browsing data</span>
            <span className="text-xs text-muted-foreground">Cookies, history and site storage come along.</span>
          </span>
        </Label>
        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isLoading}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton onClick={() => void handleClone()} isLoading={isLoading} disabled={!name.trim()}>
            {t("profileInfo.clone.button")}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function MoveToFolderDialog({
  profiles,
  folders,
  onClose,
  onMove,
}: {
  profiles: Profile[];
  folders: Folder[];
  onClose: () => void;
  onMove: (folderId: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [choice, setChoice] = React.useState("");
  const [isLoading, setIsLoading] = React.useState(false);
  const open = profiles.length > 0;
  React.useEffect(() => {
    if (open) setChoice(profiles.length === 1 ? profiles[0].folderId : "");
  }, [open, profiles]);
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-sm">
        <DialogHeader>
          <DialogTitle>{t("profileTable.menu.moveToGroup")}</DialogTitle>
          <DialogDescription>
            {profiles.length === 1 ? profiles[0].name : `${profiles.length} profiles`}
          </DialogDescription>
        </DialogHeader>
        <div className="flex max-h-72 flex-col gap-0.5 overflow-y-auto">
          {[{ id: "", name: t("groups.noGroup") }, ...folders].map((folder) => (
            <button
              key={folder.id || "__none__"}
              type="button"
              onClick={() => setChoice(folder.id)}
              className={cn(
                "flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm transition-colors duration-100 hover:bg-foreground/5",
                choice === folder.id && "bg-foreground/8",
              )}
            >
              <LuCheck className={cn("size-4", choice === folder.id ? "opacity-100" : "opacity-0")} />
              {folder.id && <LuFolder className="size-3.5 text-muted-foreground" />}
              {folder.name}
            </button>
          ))}
        </div>
        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isLoading}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton
            isLoading={isLoading}
            onClick={async () => {
              setIsLoading(true);
              try {
                await onMove(choice);
                onClose();
              } finally {
                setIsLoading(false);
              }
            }}
          >
            Move
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function SaveTemplateDialog({
  profile,
  onClose,
  onSave,
}: {
  profile: Profile | null;
  onClose: () => void;
  onSave: (profile: Profile, name: string) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [name, setName] = React.useState("");
  const [isLoading, setIsLoading] = React.useState(false);
  React.useEffect(() => {
    if (profile) setName(`${profile.name} template`);
  }, [profile]);
  const save = async () => {
    if (!profile || !name.trim()) return;
    setIsLoading(true);
    try {
      if (await onSave(profile, name.trim())) onClose();
    } finally {
      setIsLoading(false);
    }
  };
  return (
    <Dialog open={profile !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Save as template</DialogTitle>
          <DialogDescription>
            New profiles can start from this profile's fingerprint, network and launch settings.
          </DialogDescription>
        </DialogHeader>
        <Input
          autoFocus
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void save();
          }}
          placeholder="Template name"
        />
        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isLoading}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton isLoading={isLoading} disabled={!name.trim()} onClick={() => void save()}>
            {t("common.buttons.save")}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function LaunchPasswordDialog({
  profile,
  onClose,
  onSubmit,
}: {
  profile: Profile | null;
  onClose: () => void;
  onSubmit: (profile: Profile, password: string) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [password, setPassword] = React.useState("");
  const [error, setError] = React.useState(false);
  const [isLoading, setIsLoading] = React.useState(false);
  React.useEffect(() => {
    setPassword("");
    setError(false);
  }, [profile]);
  const submit = async () => {
    if (!profile || !password) return;
    setIsLoading(true);
    try {
      if (await onSubmit(profile, password)) onClose();
      else setError(true);
    } finally {
      setIsLoading(false);
    }
  };
  return (
    <Dialog open={profile !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{t("profilePassword.unlock.title", { defaultValue: "Unlock profile" })}</DialogTitle>
          <DialogDescription>{profile?.name}</DialogDescription>
        </DialogHeader>
        <Input
          type="password"
          autoFocus
          value={password}
          aria-invalid={error || undefined}
          onChange={(e) => {
            setPassword(e.target.value);
            setError(false);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") void submit();
          }}
          placeholder={t("profilePassword.fields.password")}
        />
        {error && <p className="text-xs text-destructive-text">Wrong password.</p>}
        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isLoading}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton isLoading={isLoading} disabled={!password} onClick={() => void submit()}>
            {t("profiles.actions.launch")}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function AboutDialog({
  isOpen,
  onClose,
  info,
}: {
  isOpen: boolean;
  onClose: () => void;
  info: { version: string; dataDir: string } | null;
}) {
  const [busy, setBusy] = React.useState(false);
  const exportDiagnostics = async () => {
    setBusy(true);
    try {
      const path = await api.exportDiagnostics();
      showSuccessToast(`Diagnostics saved: ${path}`);
    } catch (error) {
      showErrorToast(String(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-w-sm">
        <div className="flex flex-col items-center gap-3 pt-2 text-center">
          <span className="grid size-14 place-items-center">
            <AppLogo className="size-14 rounded-2xl" />
          </span>
          <DialogHeader className="items-center pr-0 text-center">
            <DialogTitle>AntySnake</DialogTitle>
            <DialogDescription>Version {info?.version ?? "—"}</DialogDescription>
          </DialogHeader>
          <p className="w-full truncate rounded-lg bg-foreground/5 px-3 py-2 font-mono text-[11px] text-muted-foreground" title={info?.dataDir}>
            {info?.dataDir ?? "—"}
          </p>
          <RippleButton variant="outline" size="sm" className="w-full gap-2" disabled={busy} onClick={() => void exportDiagnostics()}>
            <LuDownload className="size-4" />
            {busy ? "Bundling…" : "Export diagnostics"}
          </RippleButton>
          <p className="text-xs text-muted-foreground">
            AGPL-3.0. Interface based on Donut Browser.
          </p>
        </div>
      </DialogContent>
    </Dialog>
  );
}
