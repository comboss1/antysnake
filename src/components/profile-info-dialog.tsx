/**
 * The profile details panel, after Donut's ProfileInfoDialog: a top bar with
 * run and more actions, a section rail on the left, and a draft that saves
 * through a rising save bar.
 */
import { Dialog as DialogPrimitive } from "radix-ui";
import { motion } from "motion/react";
import * as React from "react";
import {
  LuActivity,
  LuClipboard,
  LuClipboardCheck,
  LuCookie,
  LuDownload,
  LuEllipsis,
  LuFingerprint,
  LuFolderOpen,
  LuHouse,
  LuKey,
  LuLayoutTemplate,
  LuLoaderCircle,
  LuPlay,
  LuSquare,
  LuSquareStack,
  LuTrash2,
  LuUpload,
  LuX,
} from "react-icons/lu";
import { LuGauge } from "react-icons/lu";
import { EngineIcon as EngineMark } from "@/components/icons/engine-icon";
import { DraftSaveBar, useSavedFlash } from "@/components/draft-save-bar";
import { Field } from "@/components/profile-fields";
import {
  EngineFingerprintFields,
  MainFields,
  NameField,
  ResourceFields,
  type ResourceGlobals,
  type Draft,
} from "@/components/profile-form-sections";
import { ProfileStatusChip } from "@/components/profile-statuses-dialog";
import { LoadingButton } from "@/components/loading-button";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { SoftFields } from "@/components/ui/field-variant";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { Input } from "@/components/ui/input";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { randomDesktopName } from "@/lib/fingerprint";
import { MOTION_DURATION, MOTION_EASE_OUT, MOTION_SPRING } from "@/lib/motion";
import {
  engineLabel,
  errorText,
  formatBytes,
  formatDateTime,
  mainWebsiteLabel,
  parseTags,
  platformLabel,
  timeAgo,
} from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import { cn } from "@/lib/utils";
import type {
  CookieBackup,
  Folder,
  HistoryEvent,
  LibKind,
  LibraryItem,
  Profile,
  Proxy,
  Status,
  Template,
} from "@/types";

export type ProfileSection =
  | "overview"
  | "fingerprint"
  | "launch"
  | "resources"
  | "data"
  | "security"
  | "activity";

function InfoCard({
  label,
  value,
  onClick,
  swatch,
}: {
  label: string;
  value: React.ReactNode;
  onClick?: () => void;
  swatch?: string;
}) {
  const body = (
    <>
      <span className="block text-xs text-muted-foreground">{label}</span>
      <span className="mt-0.5 flex min-w-0 items-center gap-1.5 text-sm break-words">
        {swatch && <span className="size-2 shrink-0 rounded-full" style={{ backgroundColor: swatch }} />}
        {value}
      </span>
    </>
  );
  if (onClick)
    return (
      <button
        type="button"
        onClick={onClick}
        className={cn(
          "min-w-0 cursor-pointer rounded-lg bg-foreground/5 px-3 py-2.5 text-left transition-colors hover:bg-foreground/8",
          FOCUS_RING,
        )}
      >
        {body}
      </button>
    );
  return <div className="min-w-0 rounded-lg bg-foreground/5 px-3 py-2.5">{body}</div>;
}

function SectionTitle({ icon, title, children }: { icon: React.ReactNode; title: string; children?: React.ReactNode }) {
  return (
    <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
      <div className="flex items-center gap-2 text-sm font-semibold">
        {icon}
        <h3>{title}</h3>
      </div>
      {children}
    </div>
  );
}

function RunToggleButton({
  isRunning,
  busy,
  onToggle,
}: {
  isRunning: boolean;
  busy: boolean;
  onToggle: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Button
      variant={isRunning ? "soft" : "default"}
      size="sm"
      data-slot="profile-info-run"
      disabled={busy}
      onClick={onToggle}
      className={cn(
        "h-7 gap-1.5 px-2.5 text-xs",
        isRunning && "bg-destructive/12 text-destructive-text hover:bg-destructive/20",
      )}
    >
      {busy ? (
        <LuLoaderCircle className="size-3.5 animate-spin" />
      ) : isRunning ? (
        <LuSquare className="size-3 fill-current" />
      ) : (
        <LuPlay className="size-3 fill-current" />
      )}
      {isRunning ? t("profiles.actions.stop") : t("profiles.actions.launch")}
    </Button>
  );
}

function LibraryList({ kind, items }: { kind: LibKind; items: LibraryItem[] }) {
  const label = { bookmarks: "Bookmarks", homepages: "Homepages", extensions: "Extensions" }[kind];
  return (
    <div className="rounded-lg bg-foreground/5 px-3 py-2.5">
      <p className="flex items-center justify-between text-xs text-muted-foreground">
        <span>{label}</span>
        <span className="tabular-nums">{items.length}</span>
      </p>
      {items.length > 0 ? (
        <ul className="mt-1.5 flex flex-col gap-1">
          {items.map((item) => (
            <li key={item.id} className="flex min-w-0 items-center gap-2 text-sm">
              <span className="min-w-0 flex-1 truncate">{item.name}</span>
              <span className="max-w-[50%] truncate font-mono text-[11px] text-muted-foreground">{item.url}</span>
            </li>
          ))}
        </ul>
      ) : (
        <p className="mt-1 text-sm text-muted-foreground">None for this website</p>
      )}
    </div>
  );
}

export function ProfileInfoDialog({
  profile,
  isOpen,
  onClose,
  proxies,
  statuses,
  folders,
  templates = [],
  busy,
  onToggleRun,
  onSave,
  onDuplicate,
  onSaveTemplate,
  onTrash,
  initialSection = "overview",
  resourceGlobals,
}: {
  profile: Profile | null;
  isOpen: boolean;
  onClose: () => void;
  proxies: Proxy[];
  statuses: Status[];
  folders: Folder[];
  templates?: Template[];
  busy: boolean;
  onToggleRun: (profile: Profile) => void;
  onSave: (profile: Profile, patch: Partial<Profile>) => Promise<unknown>;
  onDuplicate: (profile: Profile) => void;
  onSaveTemplate: (profile: Profile) => void;
  onTrash: (profile: Profile) => void;
  initialSection?: ProfileSection;
  resourceGlobals?: ResourceGlobals | null;
}) {
  const { t } = useTranslation();
  const motionAllowed = useMotionAllowed();
  const contentId = React.useId();
  const [section, setSection] = React.useState<ProfileSection>(initialSection);
  const [draft, setDraft] = React.useState<Draft>({});
  const [saving, setSaving] = React.useState(false);
  const [saveError, setSaveError] = React.useState<string | null>(null);
  const savedFlash = useSavedFlash();
  const [copied, setCopied] = React.useState(false);
  const [formKey, setFormKey] = React.useState(0);
  const lastSection = React.useRef(section);
  const slideFrom = React.useRef(0);

  React.useEffect(() => {
    if (isOpen) {
      setSection(initialSection);
      setDraft({});
      setSaveError(null);
      savedFlash.clear();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, profile?.id, initialSection]);

  if (!profile || !isOpen) return null;

  const merged: Profile = { ...profile, ...draft };
  const dirty = Object.keys(draft).some(
    (key) => draft[key as keyof Profile] !== profile[key as keyof Profile],
  );
  const change = (patch: Draft) => {
    setDraft((d) => ({ ...d, ...patch }));
    setSaveError(null);
  };
  const save = async () => {
    setSaving(true);
    try {
      await onSave(profile, draft);
      setDraft({});
      savedFlash.flash();
    } catch (error) {
      setSaveError(errorText(error));
    } finally {
      setSaving(false);
    }
  };
  const editLocked = profile.running;
  const proxy = proxies.find((p) => p.id === profile.proxyId) ?? null;
  const status = statuses.find((s) => s.id === profile.statusId) ?? null;
  const folder = folders.find((f) => f.id === profile.folderId) ?? null;
  const networkLabel = proxy ? proxy.name : "VPN exit";
  const limited =
    (profile.ramCapMb || resourceGlobals?.ramCapMb || 0) > 0 ||
    (profile.cpuCapPct || resourceGlobals?.cpuCapPct || 0) > 0 ||
    (profile.netKbps || resourceGlobals?.netKbps || 0) > 0;

  const sidebarItems: { id: ProfileSection; icon: React.ReactNode; label: string; badge?: string }[] = [
    { id: "overview", icon: <LuClipboard className="size-3.5" />, label: t("profileInfo.sections.overview") },
    {
      id: "fingerprint",
      icon: <LuFingerprint className="size-3.5" />,
      label: t("profileInfo.sections.fingerprint"),
      badge: platformLabel(profile.platform),
    },
    {
      id: "launch",
      icon: <LuHouse className="size-3.5" />,
      label: "Libraries",
      badge: profile.mainWebsite !== "none" ? mainWebsiteLabel(profile.mainWebsite) : undefined,
    },
    {
      id: "resources",
      icon: <LuGauge className="size-3.5" />,
      label: "Resources",
      badge: limited ? "Limited" : undefined,
    },
    { id: "data", icon: <LuCookie className="size-3.5" />, label: t("profileInfo.sections.data") },
    {
      id: "security",
      icon: <LuKey className="size-3.5" />,
      label: t("profileInfo.sections.security"),
      badge: profile.passwordProtected ? t("profileInfo.badges.locked") : undefined,
    },
    { id: "activity", icon: <LuActivity className="size-3.5" />, label: t("profileInfo.sections.activity") },
  ];
  const order = sidebarItems.map((s) => s.id);
  if (lastSection.current !== section) {
    slideFrom.current = order.indexOf(section) >= order.indexOf(lastSection.current) ? 1 : -1;
    lastSection.current = section;
  }

  const copyId = async () => {
    try {
      await navigator.clipboard.writeText(profile.id);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      showErrorToast(t("toasts.error.copyFailed"));
    }
  };

  const draftBar = (
    <DraftSaveBar
      dirty={dirty}
      saving={saving}
      saved={savedFlash.saved}
      error={saveError}
      canSave={(merged.name ?? "").trim().length > 0}
      onSave={() => void save()}
      onDiscard={() => setDraft({})}
    />
  );
  const lockedNote = editLocked && (
    <p className="mb-3 rounded-lg bg-warning/10 px-3 py-2 text-xs text-warning-text">
      Profile is running — fingerprint and resource fields unlock when it stops; other edits save now and apply on the next launch.
    </p>
  );

  return (
    <DialogPrimitive.Root open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay
          data-slot="dialog-overlay"
          className="fixed inset-0 z-9999 bg-background/50"
        />
        <DialogPrimitive.Content
          aria-describedby={undefined}
          asChild
          onOpenAutoFocus={(event) => event.preventDefault()}
        >
          <motion.div
            data-slot="dialog-content"
            data-profile-id={profile.id}
            initial={motionAllowed ? { scale: 0.97 } : false}
            animate={{ scale: 1 }}
            transition={MOTION_SPRING.page}
            className="@container/profile-info fixed top-1/2 left-1/2 z-10000 flex h-[min(clamp(30rem,80vh,48rem),calc(100vh-3rem))] w-[calc(100%-2rem)] max-w-[60rem] min-w-0 -translate-1/2 flex-col overflow-hidden rounded-lg bg-card text-card-foreground"
          >
            <DialogPrimitive.Title className="sr-only">
              {t("profileInfo.title")}: {profile.name}
            </DialogPrimitive.Title>
            <SoftFields>
              {/* Top bar */}
              <div className="flex min-h-11 shrink-0 items-center gap-1.5 px-3 py-2">
                <p className="min-w-0 flex-1 truncate px-1 text-xs font-semibold" title={profile.name}>
                  {profile.name}
                </p>
                <RunToggleButton isRunning={profile.running} busy={busy} onToggle={() => onToggleRun(profile)} />
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>
                    <Button variant="subtle" size="icon" className="size-7" aria-label="More actions">
                      <LuEllipsis className="size-3.5" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end" className="min-w-48">
                    <DropdownMenuItem onSelect={() => onDuplicate(profile)}>
                      <LuSquareStack />
                      {t("profileInfo.duplicate")}
                    </DropdownMenuItem>
                    <DropdownMenuItem onSelect={() => onSaveTemplate(profile)}>
                      <LuLayoutTemplate />
                      Save as template
                    </DropdownMenuItem>
                    <DropdownMenuSub>
                      <DropdownMenuSubTrigger disabled={editLocked || templates.length === 0}>
                        <LuLayoutTemplate />
                        Apply template
                      </DropdownMenuSubTrigger>
                      <DropdownMenuSubContent className="min-w-52">
                        {templates.map((tp) => (
                          <DropdownMenuItem
                            key={tp.id}
                            onSelect={() => {
                              change(tp.fields as Draft);
                              setSection("fingerprint");
                              setFormKey((k) => k + 1);
                            }}
                          >
                            {tp.name}
                          </DropdownMenuItem>
                        ))}
                      </DropdownMenuSubContent>
                    </DropdownMenuSub>
                    <DropdownMenuItem onSelect={() => void api.openFolder(profile.id).catch(() => {})}>
                      <LuFolderOpen />
                      Open data folder
                    </DropdownMenuItem>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      variant="destructive"
                      disabled={profile.running}
                      onSelect={() => onTrash(profile)}
                    >
                      <LuTrash2 />
                      {t("profileTable.menu.moveToTrash")}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
                <button
                  type="button"
                  data-slot="profile-info-close"
                  aria-label={t("profileInfo.aria.close", { name: profile.name })}
                  onClick={onClose}
                  className={cn(
                    "grid size-7 shrink-0 cursor-pointer place-items-center rounded-md text-muted-foreground transition-colors duration-100 hover:bg-foreground/8 hover:text-foreground",
                    FOCUS_RING,
                  )}
                >
                  <LuX className="size-3.5" />
                </button>
              </div>

              {profile.running && (
                <div className="mx-3 mb-1 flex items-center gap-2 rounded-lg bg-success/10 px-3 py-2 text-xs text-success-text">
                  <span className="size-1.5 rounded-full bg-success" />
                  <span className="flex-1">Running since {profile.lastStart ?? "just now"}</span>
                </div>
              )}

              {/* Body */}
              <div className="flex min-h-0 flex-1 flex-col @[40rem]/profile-info:flex-row">
                <nav
                  aria-label="Profile sections"
                  data-slot="profile-info-sections"
                  className="flex max-h-[40%] shrink-0 flex-wrap gap-1 overflow-y-auto px-3 py-2 @[40rem]/profile-info:max-h-none @[40rem]/profile-info:w-44 @[40rem]/profile-info:flex-col @[40rem]/profile-info:flex-nowrap @[40rem]/profile-info:px-2"
                >
                  {sidebarItems.map((it) => {
                    const active = section === it.id;
                    return (
                      <button
                        key={it.id}
                        type="button"
                        data-slot="profile-info-section"
                        data-section={it.id}
                        aria-current={active ? "location" : undefined}
                        aria-controls={contentId}
                        onClick={() => setSection(it.id)}
                        className={cn(
                          "relative isolate flex min-h-8 max-w-full cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs transition-colors duration-100",
                          FOCUS_RING,
                          active ? "text-foreground" : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
                        )}
                      >
                        {active && (
                          <motion.span
                            aria-hidden="true"
                            layoutId={motionAllowed ? "profile-info-active-section" : undefined}
                            transition={MOTION_SPRING.position}
                            className="absolute inset-0 -z-10 rounded-md bg-foreground/8"
                          />
                        )}
                        <span className="shrink-0">{it.icon}</span>
                        <span className="min-w-0 flex-1 break-words">{it.label}</span>
                        {it.badge && (
                          <span
                            title={it.badge}
                            className={cn(
                              "hidden max-w-[64px] truncate text-[11px] @[40rem]/profile-info:inline",
                              active ? "opacity-80" : "text-muted-foreground",
                            )}
                          >
                            {it.badge}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </nav>

                <div
                  id={contentId}
                  data-slot="profile-info-content"
                  data-section={section}
                  className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto overscroll-contain p-4"
                >
                  <motion.div
                    key={section}
                    initial={motionAllowed && slideFrom.current !== 0 ? { x: 8 * slideFrom.current } : false}
                    animate={{ x: 0 }}
                    transition={{ duration: MOTION_DURATION.base, ease: MOTION_EASE_OUT }}
                    className="flex min-h-full flex-none flex-col"
                  >
                    {section === "overview" && (
                      <div className="flex flex-col gap-3">
                        <div className="flex items-center gap-3">
                          <EngineMark engine={profile.engine} className="size-7 shrink-0 text-foreground" />
                          <div className="min-w-0 flex-1">
                            <p className="truncate text-base font-semibold" title={merged.name}>
                              {merged.name || "Untitled"}
                            </p>
                            <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px]">
                              <span className="font-mono text-muted-foreground">
                                {engineLabel(profile.engine)} · {profile.launchMode === "playwright" ? "Automation" : "Direct"}
                              </span>
                              {parseTags(profile.tags).map((tag) => (
                                <Badge key={tag} variant="soft" className="px-1.5 py-0 text-[11px]">
                                  {tag}
                                </Badge>
                              ))}
                            </div>
                          </div>
                        </div>

                        <div className="flex items-center gap-2 rounded-lg bg-foreground/5 px-3 py-2">
                          <span className="shrink-0 text-xs font-medium text-muted-foreground">
                            {t("profiles.table.profileId")}
                          </span>
                          <span className="min-w-0 flex-1 truncate font-mono text-xs" title={profile.id}>
                            {profile.id}
                          </span>
                          <button
                            type="button"
                            onClick={() => void copyId()}
                            className={cn("shrink-0 cursor-pointer rounded-sm text-muted-foreground transition-colors hover:text-foreground", FOCUS_RING)}
                            aria-label={copied ? t("common.buttons.copied") : t("profileInfo.aria.copyId", { name: profile.name })}
                          >
                            {copied ? <LuClipboardCheck className="size-3.5" /> : <LuClipboard className="size-3.5" />}
                          </button>
                        </div>

                        <div className="grid grid-cols-2 gap-2 @[40rem]/profile-info:grid-cols-4">
                          <InfoCard label={t("profileInfo.fields.proxyVpn")} value={networkLabel} />
                          <InfoCard
                            label="Main website"
                            value={mainWebsiteLabel(profile.mainWebsite)}
                            onClick={() => setSection("launch")}
                          />
                          <InfoCard label={t("profileInfo.fields.lastLaunched")} value={profile.lastStart ?? t("profileInfo.values.never")} />
                          <InfoCard
                            label="Screen"
                            value={`${profile.screenW}×${profile.screenH} · ${platformLabel(profile.platform)}`}
                            onClick={() => setSection("fingerprint")}
                          />
                        </div>

                        <div className="mt-2 grid gap-4">
                          <NameField
                            value={merged.name ?? ""}
                            onChange={(name) => change({ name })}
                            onReroll={() => change({ name: randomDesktopName() })}
                          />
                          <MainFields
                            value={merged}
                            onChange={change}
                            statuses={statuses}
                            folders={folders}
                            proxies={proxies}
                          />
                        </div>
                        {proxy?.lastCheck && (
                          <div className="rounded-lg bg-foreground/5 px-3 py-2.5 text-xs">
                            <p className="text-muted-foreground">Last proxy check · {proxy.lastCheck.when}</p>
                            <p className={cn("mt-0.5 text-sm", proxy.lastCheck.ok ? "text-foreground" : "text-destructive-text")}>
                              {proxy.lastCheck.ok
                                ? `${proxy.lastCheck.ip} · ${[proxy.lastCheck.city, proxy.lastCheck.org].filter(Boolean).join(" · ")}`
                                : proxy.lastCheck.error}
                            </p>
                          </div>
                        )}
                        <div className="mt-auto">{draftBar}</div>
                      </div>
                    )}

                    {section === "fingerprint" && (
                      <div className="flex flex-col">
                        <SectionTitle icon={<LuFingerprint className="size-4" />} title="Engine & fingerprint" />
                        {lockedNote}
                        <EngineFingerprintFields key={formKey} value={merged} onChange={change} disabled={editLocked} />
                        <div className="mt-auto">{draftBar}</div>
                      </div>
                    )}

                    {section === "launch" && (
                      <LaunchSection profile={profile} merged={merged} draftBar={draftBar} />
                    )}

                    {section === "resources" && (
                      <div className="flex flex-col">
                        <SectionTitle icon={<LuGauge className="size-4" />} title="Resources" />
                        {lockedNote}
                        <p className="mb-4 text-xs text-muted-foreground">
                          Per-profile limits. Leave a field empty to inherit the global default from Settings → Resources.
                        </p>
                        <ResourceFields value={merged} onChange={change} globals={resourceGlobals} disabled={editLocked} />
                        <div className="mt-auto">{draftBar}</div>
                      </div>
                    )}

                    {section === "data" && <DataSection profile={profile} />}

                    {section === "security" && <SecuritySection profile={profile} />}

                    {section === "activity" && <ActivitySection profile={profile} />}
                  </motion.div>
                </div>
              </div>
            </SoftFields>
          </motion.div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

function LaunchSection({
  profile,
  merged,
  draftBar,
}: {
  profile: Profile;
  merged: Profile;
  draftBar: React.ReactNode;
}) {
  const [matched, setMatched] = React.useState<Record<LibKind, LibraryItem[]> | null>(null);
  React.useEffect(() => {
    let alive = true;
    api
      .libraryMatch(merged.mainWebsite)
      .then((m) => alive && setMatched(m ?? null))
      .catch(() => alive && setMatched(null));
    return () => {
      alive = false;
    };
  }, [merged.mainWebsite]);
  return (
    <div className="flex flex-col">
      <SectionTitle icon={<LuHouse className="size-4" />} title="Libraries" />
      <p className="mb-2 text-xs font-medium text-muted-foreground">
        Libraries for {mainWebsiteLabel(merged.mainWebsite)}
      </p>
      {matched ? (
        <div className="grid gap-2 @[40rem]/profile-info:grid-cols-3">
          <LibraryList kind="homepages" items={matched.homepages ?? []} />
          <LibraryList kind="bookmarks" items={matched.bookmarks ?? []} />
          <LibraryList kind="extensions" items={matched.extensions ?? []} />
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">Libraries are unavailable.</p>
      )}
      {profile.id && <div className="mt-auto">{draftBar}</div>}
    </div>
  );
}

function DataSection({ profile }: { profile: Profile }) {
  const { t } = useTranslation();
  const [size, setSize] = React.useState<number | null>(null);
  const [backups, setBackups] = React.useState<CookieBackup[]>([]);
  const [busy, setBusy] = React.useState<string | null>(null);
  const [importFile, setImportFile] = React.useState("");
  const load = React.useCallback(() => {
    api.profileSize(profile.id).then(setSize, () => setSize(null));
    api.cookieBackups(profile.id).then((b) => setBackups(b ?? []), () => setBackups([]));
  }, [profile.id]);
  React.useEffect(load, [load]);
  const run = async (key: string, task: () => Promise<unknown>, success: string) => {
    setBusy(key);
    try {
      await task();
      showSuccessToast(success);
      load();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="flex flex-col gap-3">
      <SectionTitle icon={<LuCookie className="size-4" />} title={t("profileInfo.sections.data")} />
      <div className="grid grid-cols-2 gap-2">
        <InfoCard label="Profile size" value={size === null ? "—" : formatBytes(size)} />
        <InfoCard label="Cookies" value={profile.persistCookies ? "Kept between launches" : "Cleared every launch"} />
      </div>
      <div className="flex flex-wrap gap-2">
        <LoadingButton
          variant="soft"
          size="sm"
          isLoading={busy === "export"}
          disabled={profile.running}
          onClick={() => void run("export", () => api.exportCookies(profile.id), "Cookies exported")}
          className="gap-1.5 rounded-lg"
        >
          <LuDownload className="size-3.5" />
          Export cookies
        </LoadingButton>
        <LoadingButton
          variant="soft"
          size="sm"
          isLoading={busy === "archive"}
          disabled={profile.running}
          onClick={() => void run("archive", () => api.exportArchive(profile.id, true), "Profile archived")}
          className="gap-1.5 rounded-lg"
        >
          <LuSquareStack className="size-3.5" />
          Export profile archive
        </LoadingButton>
        <Button
          variant="soft"
          size="sm"
          className="gap-1.5 rounded-lg"
          onClick={() => void api.openFolder(profile.id).catch(() => {})}
        >
          <LuFolderOpen className="size-3.5" />
          Open data folder
        </Button>
      </div>
      <Field label="Import cookies" htmlFor="cookie-import" hint="Path to a Netscape or JSON cookie file.">
        <div className="flex gap-2">
          <Input
            id="cookie-import"
            value={importFile}
            onChange={(e) => setImportFile(e.target.value)}
            placeholder="C:\\cookies.json"
            className="font-mono text-xs md:text-xs"
          />
          <LoadingButton
            size="sm"
            className="h-9"
            isLoading={busy === "import"}
            disabled={!importFile.trim() || profile.running}
            onClick={() => void run("import", () => api.importCookies(profile.id, importFile.trim()), "Cookies imported")}
          >
            <LuUpload className="size-3.5" />
            Import
          </LoadingButton>
        </div>
      </Field>
      <div>
        <p className="mb-1.5 text-xs font-medium text-muted-foreground">Cookie backups</p>
        {backups.length === 0 ? (
          <p className="rounded-lg bg-foreground/5 px-3 py-2.5 text-sm text-muted-foreground">No backups yet</p>
        ) : (
          <ul className="flex flex-col gap-1">
            {backups.map((b) => (
              <li key={b.file} className="flex items-center gap-3 rounded-lg bg-foreground/5 px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 truncate font-mono text-xs">{b.file}</span>
                <span className="text-xs text-muted-foreground tabular-nums">{formatBytes(b.bytes)}</span>
                <span className="text-xs text-muted-foreground">{timeAgo(b.mtime)}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}

function SecuritySection({ profile }: { profile: Profile }) {
  const { t } = useTranslation();
  const [current, setCurrent] = React.useState("");
  const [next, setNext] = React.useState("");
  const [confirm, setConfirm] = React.useState("");
  const [saving, setSaving] = React.useState(false);
  const mismatch = confirm.length > 0 && next !== confirm;
  const submit = async (password: string) => {
    setSaving(true);
    try {
      await api.setPassword(profile.id, password, current || undefined);
      showSuccessToast(password ? "Password set" : "Password removed");
      setCurrent("");
      setNext("");
      setConfirm("");
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setSaving(false);
    }
  };
  return (
    <div className="flex flex-col gap-3">
      <SectionTitle icon={<LuKey className="size-4" />} title={t("profileInfo.sections.security")}>
        <Badge variant="soft" className={cn(profile.passwordProtected && "bg-success/12 text-success-text")}>
          {profile.passwordProtected ? "Password set" : "No password"}
        </Badge>
      </SectionTitle>
      <p className="text-xs text-muted-foreground">
        A password is asked for before the profile launches. It does not encrypt the data on disk.
      </p>
      {profile.passwordProtected && (
        <Field label={t("profilePassword.fields.currentPassword")} htmlFor="pw-current">
          <Input id="pw-current" type="password" value={current} onChange={(e) => setCurrent(e.target.value)} />
        </Field>
      )}
      <div className="grid gap-3 sm:grid-cols-2">
        <Field label={t("profilePassword.fields.newPassword")} htmlFor="pw-new">
          <Input id="pw-new" type="password" autoComplete="new-password" value={next} onChange={(e) => setNext(e.target.value)} />
        </Field>
        <Field label={t("profilePassword.fields.confirmPassword")} htmlFor="pw-confirm">
          <Input
            id="pw-confirm"
            type="password"
            autoComplete="new-password"
            value={confirm}
            aria-invalid={mismatch || undefined}
            onChange={(e) => setConfirm(e.target.value)}
          />
        </Field>
      </div>
      <div className="flex gap-2">
        <LoadingButton
          size="sm"
          isLoading={saving}
          disabled={next.length < 4 || next !== confirm || profile.running}
          onClick={() => void submit(next)}
        >
          {profile.passwordProtected ? "Change password" : "Set password"}
        </LoadingButton>
        {profile.passwordProtected && (
          <Button
            variant="soft"
            size="sm"
            disabled={saving || !current || profile.running}
            onClick={() => void submit("")}
          >
            Remove password
          </Button>
        )}
      </div>
    </div>
  );
}

function ActivitySection({ profile }: { profile: Profile }) {
  const { t } = useTranslation();
  const [events, setEvents] = React.useState<HistoryEvent[] | null>(null);
  const [log, setLog] = React.useState<string>("");
  React.useEffect(() => {
    api.history(profile.id, 50).then((e) => setEvents(e ?? []), () => setEvents([]));
    api.profileLog(profile.id).then((l) => setLog(l ?? ""), () => setLog(""));
  }, [profile.id]);
  return (
    <div className="flex flex-col gap-3">
      <SectionTitle icon={<LuActivity className="size-4" />} title={t("profileInfo.sections.activity")} />
      {events && events.length > 0 ? (
        <ol className="flex flex-col gap-0.5">
          {events.map((event) => (
            <li key={event.id} className="flex items-start gap-3 rounded-lg px-2 py-1.5 hover:bg-foreground/5">
              <span className="mt-1.5 size-1.5 shrink-0 rounded-full bg-muted-foreground" />
              <div className="min-w-0 flex-1">
                <p className="text-sm">{event.detail}</p>
                <p className="text-[11px] text-muted-foreground">
                  {event.kind} · {formatDateTime(event.ts)}
                </p>
              </div>
            </li>
          ))}
        </ol>
      ) : (
        <p className="rounded-lg bg-foreground/5 px-3 py-2.5 text-sm text-muted-foreground">No activity yet</p>
      )}
      <div>
        <p className="mb-1.5 text-xs font-medium text-muted-foreground">Last launch log</p>
        <pre className="max-h-56 overflow-auto rounded-lg bg-foreground/5 p-3 font-mono text-[11px] leading-relaxed whitespace-pre-wrap text-muted-foreground select-text">
          {log || "Empty"}
        </pre>
      </div>
    </div>
  );
}
