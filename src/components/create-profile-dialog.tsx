import { useEffect, useState } from "react";
import {
  LuCheck,
  LuChevronDown,
  LuFingerprint,
  LuGauge,
  LuIdCard,
  LuLayoutTemplate,
  LuLock,
  LuX,
} from "react-icons/lu";
import { LoadingButton } from "@/components/loading-button";
import { Field, optionPill, PillIcon, PillLabel } from "@/components/profile-fields";
import {
  EngineFingerprintFields,
  formatLimit,
  FormSection,
  MainFields,
  NameField,
  ResourceFields,
  type ResourceGlobals,
  SwitchRow,
  type Draft,
} from "@/components/profile-form-sections";
import { Button } from "@/components/ui/button";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { SoftFields } from "@/components/ui/field-variant";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { randomDesktopName } from "@/lib/fingerprint";
import { blankProfile, engineLabel, nextProfileName, platformLabel } from "@/lib/profile-meta";
import { cn } from "@/lib/utils";
import type { Folder, Proxy, Status, Template } from "@/types";

export interface CreateProfileRequest {
  data: Draft;
  password?: string;
  templateId?: string;
}

/** A small menu-pill: a value chosen from a short list. */
function PickerPill<T extends string>({
  icon,
  value,
  on,
  label,
  options,
  onPick,
  disabled,
  animate,
  grow,
  search,
  width = "w-52",
}: {
  icon: React.ReactNode;
  value: T;
  on: boolean;
  label: string;
  options: { value: T; label: string; hint?: string; disabled?: boolean; group?: string; icon?: React.ReactNode }[];
  onPick: (value: T) => void;
  disabled?: boolean;
  animate: boolean;
  grow?: boolean;
  search?: string;
  width?: string;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          role="combobox"
          aria-expanded={open}
          className={cn(optionPill(on), grow ? "grow justify-center" : "shrink-0")}
          disabled={disabled}
        >
          <PillIcon on={on} animate={animate}>
            {icon}
          </PillIcon>
          <PillLabel label={label} animate={animate} />
          <LuChevronDown
            className={cn(
              "-mr-0.5 opacity-60 transition-transform duration-200 motion-reduce:transition-none",
              open && "rotate-180",
            )}
            aria-hidden="true"
          />
        </button>
      </PopoverTrigger>
      <PopoverContent className={cn(width, "p-0")} align="start" sideOffset={6}>
        <Command>
          {search && <CommandInput placeholder={search} />}
          <CommandList>
            <CommandEmpty>No match</CommandEmpty>
            {Array.from(new Set(options.map((o) => o.group ?? ""))).map((group) => (
              <CommandGroup key={group || "__all__"} heading={group || undefined}>
                {options
                  .filter((option) => (option.group ?? "") === group)
                  .map((option) => (
                    <CommandItem
                      key={option.value || "__none__"}
                      value={`${option.label} ${option.value}`}
                      disabled={option.disabled}
                      onSelect={() => {
                        onPick(option.value);
                        setOpen(false);
                      }}
                    >
                      <LuCheck
                        className={cn("size-4 shrink-0", value === option.value ? "opacity-100" : "opacity-0")}
                        aria-hidden="true"
                      />
                      {option.icon}
                      <span className="min-w-0 flex-1 truncate">{option.label}</span>
                      {option.hint && (
                        <span className="text-[11px] text-muted-foreground">{option.hint}</span>
                      )}
                    </CommandItem>
                  ))}
              </CommandGroup>
            ))}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

export function CreateProfileDialog({
  isOpen,
  onClose,
  onCreate,
  proxies,
  statuses,
  folders,
  templates,
  profileNames = [],
  defaultFolderId,
  resourceGlobals,
}: {
  isOpen: boolean;
  onClose: () => void;
  onCreate: (request: CreateProfileRequest) => Promise<boolean>;
  proxies: Proxy[];
  statuses: Status[];
  folders: Folder[];
  templates: Template[];
  /** Names already in use, for the default "Profile N". */
  profileNames?: string[];
  defaultFolderId?: string;
  resourceGlobals?: ResourceGlobals | null;
}) {
  const { t } = useTranslation();
  const animate = useMotionAllowed();
  const [draft, setDraft] = useState<Draft>(blankProfile);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [enablePassword, setEnablePassword] = useState(false);
  const [templateId, setTemplateId] = useState("");
  const [isCreating, setIsCreating] = useState(false);
  // The form remounts on each open so collapsible sections and custom pickers start fresh.
  const [formKey, setFormKey] = useState(0);

  useEffect(() => {
    if (!isOpen) return;
    setDraft({ ...blankProfile(), name: nextProfileName(profileNames), folderId: defaultFolderId ?? "" });
    setPassword("");
    setConfirm("");
    setEnablePassword(false);
    setTemplateId("");
    setFormKey((k) => k + 1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, defaultFolderId]);

  const change = (patch: Draft) => setDraft((d) => ({ ...d, ...patch }));
  const template = templates.find((tp) => tp.id === templateId) ?? null;
  const passwordMismatch = enablePassword && confirm.length > 0 && password !== confirm;
  const canCreate =
    (draft.name ?? "").trim().length > 0 &&
    (draft.engine !== "custom" || (draft.customExe ?? "").trim().length > 0) &&
    (draft.geolocation !== "manual" || ((draft.latitude ?? "") !== "" && (draft.longitude ?? "") !== "")) &&
    (!enablePassword || (password.length >= 4 && password === confirm));

  /** Templates fill their fields in; "No template" puts the previous template's fields back to defaults. */
  const pickTemplate = (id: string) => {
    const next = templates.find((tp) => tp.id === id) ?? null;
    const blank = blankProfile() as Record<string, unknown>;
    const reset = Object.fromEntries(Object.keys(template?.fields ?? {}).map((key) => [key, blank[key]]));
    change({ ...reset, ...(next?.fields as Draft | undefined) });
    setTemplateId(id);
    setFormKey((k) => k + 1);
  };

  const handleCreate = async () => {
    if (!canCreate || isCreating) return;
    setIsCreating(true);
    try {
      const ok = await onCreate({
        data: { ...draft, name: (draft.name ?? "").trim() },
        password: enablePassword ? password : undefined,
        templateId: templateId || undefined,
      });
      if (ok) onClose();
    } finally {
      setIsCreating(false);
    }
  };

  const limits = [
    draft.ramCapMb ? formatLimit(draft.ramCapMb, "MB") : "",
    draft.cpuCapPct ? formatLimit(draft.cpuCapPct, "%") : "",
    draft.netKbps ? formatLimit(draft.netKbps, "KB/s") : "",
  ].filter(Boolean);

  return (
    <Dialog
      open={isOpen}
      onOpenChange={(open) => {
        if (!open && !isCreating) onClose();
      }}
    >
      <DialogContent
        data-slot="create-profile-dialog"
        className="flex max-h-[calc(100dvh-max(1.5rem,6vh)-1.5rem)] w-[calc(100%-2rem)] max-w-[52rem] flex-col gap-0 overflow-hidden rounded-2xl border-0 p-0 shadow-2xl ring-1 ring-foreground/10"
        style={{ top: "max(1.5rem, 6vh)", "--tw-translate-y": "0px" } as React.CSSProperties}
        aria-describedby={undefined}
        dismissible={!isCreating}
        hideClose
      >
        <DialogHeader className="shrink-0 flex-row items-center justify-between gap-2 space-y-0 border-b border-foreground/6 px-6 py-4">
          <DialogTitle className="text-base">{t("createProfile.title")}</DialogTitle>
          <div className="flex shrink-0 items-center gap-1.5">
            {templates.length > 0 && (
              <PickerPill
                icon={<LuLayoutTemplate />}
                value={templateId}
                on={!!template}
                label={template ? template.name : "Template"}
                options={[{ value: "", label: "No template" }, ...templates.map((tp) => ({ value: tp.id, label: tp.name }))]}
                onPick={pickTemplate}
                disabled={isCreating}
                animate={animate}
                width="w-60"
              />
            )}
            <DialogClose
              data-slot="profile-create-close"
              aria-label={t("common.buttons.close")}
              className={cn(optionPill(false), "size-7 justify-center px-0")}
              disabled={isCreating}
            >
              <LuX />
            </DialogClose>
          </div>
        </DialogHeader>

        <SoftFields>
          <div
            key={formKey}
            data-slot="profile-create-fields"
            className="flex min-h-0 flex-col gap-8 overflow-y-auto overscroll-contain px-6 pt-5 pb-6"
          >
            <FormSection title="Main" icon={<LuIdCard />}>
              <div className="grid gap-4">
                <NameField
                  value={draft.name ?? ""}
                  onChange={(name) => change({ name })}
                  onReroll={() => change({ name: randomDesktopName() })}
                  onEnter={() => void handleCreate()}
                  disabled={isCreating}
                  autoFocus
                />
                <MainFields
                  value={draft}
                  onChange={change}
                  statuses={statuses}
                  folders={folders}
                  proxies={proxies}
                  disabled={isCreating}
                />
              </div>
            </FormSection>

            <FormSection
              title="Engine & fingerprint"
              icon={<LuFingerprint />}
              collapsible
              summary={`${platformLabel(draft.platform)} · ${engineLabel(draft.engine ?? "mullvad")}`}
            >
              <EngineFingerprintFields value={draft} onChange={change} disabled={isCreating} />
            </FormSection>

            <FormSection
              title="Resources"
              icon={<LuGauge />}
              collapsible
              defaultOpen={false}
              summary={limits.length ? limits.join(" · ") : "Global defaults"}
            >
              <ResourceFields value={draft} onChange={change} globals={resourceGlobals} disabled={isCreating} />
            </FormSection>

            <FormSection title="Security" icon={<LuLock />}>
              <div className="grid gap-4">
                <SwitchRow
                  id="password-protect"
                  label={t("profilePassword.fields.password")}
                  description="Asked for before every launch. It does not encrypt the data on disk."
                  checked={enablePassword}
                  onChange={(checked) => {
                    setEnablePassword(checked);
                    if (!checked) {
                      setPassword("");
                      setConfirm("");
                    }
                  }}
                  disabled={isCreating}
                />
                {enablePassword && (
                  <div className="grid gap-x-6 gap-y-4 sm:grid-cols-2">
                    <Field label={t("profilePassword.fields.newPassword")} htmlFor="profile-password">
                      <Input
                        id="profile-password"
                        type="password"
                        autoComplete="new-password"
                        value={password}
                        onChange={(e) => setPassword(e.target.value)}
                        disabled={isCreating}
                      />
                    </Field>
                    <Field
                      label={t("profilePassword.fields.confirmPassword")}
                      htmlFor="profile-password-confirm"
                      hint={
                        <span className={cn(passwordMismatch && "text-destructive-text")}>
                          {passwordMismatch ? "The passwords do not match." : "At least 4 characters. Asked for at every launch."}
                        </span>
                      }
                    >
                      <Input
                        id="profile-password-confirm"
                        type="password"
                        autoComplete="new-password"
                        value={confirm}
                        onChange={(e) => setConfirm(e.target.value)}
                        aria-invalid={passwordMismatch || undefined}
                        disabled={isCreating}
                      />
                    </Field>
                  </div>
                )}
              </div>
            </FormSection>
          </div>
        </SoftFields>

        <DialogFooter className="shrink-0 items-center border-t border-foreground/6 px-6 py-4">
          <p className="mr-auto hidden min-w-0 truncate text-xs text-muted-foreground sm:block">
            {platformLabel(draft.platform)} · {engineLabel(draft.engine ?? "mullvad")}
            {draft.proxyId ? ` · ${proxies.find((p) => p.id === draft.proxyId)?.name ?? "proxy"}` : " · VPN exit"}
          </p>
          <div className="ml-auto flex shrink-0 items-center gap-2">
            <Button variant="subtle" onClick={onClose} disabled={isCreating}>
              {t("common.buttons.cancel")}
            </Button>
            <LoadingButton isLoading={isCreating} onClick={() => void handleCreate()} disabled={!canCreate}>
              {t("common.buttons.create")}
            </LoadingButton>
          </div>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
