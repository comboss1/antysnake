/**
 * The profile table, ported from Donut Browser's ProfilesDataTable (AGPL-3.0):
 * same columns, cell controls, row shapes, context menu and bulk bar, without
 * TanStack Table and the cloud/agent/sync features AntySnake does not have.
 */
import { AnimatePresence, motion } from "motion/react";
import * as React from "react";
import {
  LuArrowDown,
  LuArrowUp,
  LuArrowUpDown,
  LuCheck,
  LuCopy,
  LuCpu,
  LuFolderInput,
  LuGauge,
  LuMemoryStick,
  LuInfo,
  LuLock,
  LuPencilLine,
  LuPlay,
  LuSquare,
  LuTag,
  LuTrash2,
} from "react-icons/lu";
import { EngineIcon } from "@/components/icons/engine-icon";
import type { ResourceGlobals } from "@/components/profile-form-sections";
import {
  DataTableActionBar,
  DataTableActionBarAction,
  DataTableActionBarSelection,
} from "@/components/data-table-action-bar";
import { ProxyCheckPill } from "@/components/proxy-check-pill";
import { LaunchControl, LiveDot } from "@/components/profile-table/launch-control";
import {
  type ProfilesEmptyKind,
  ProfilesEmptyState,
} from "@/components/profile-table/empty-states";
import {
  type RowMenuActions,
  RowContextMenuContent,
} from "@/components/profile-table/row-context-menu";
import { ProfileStatusChip } from "@/components/profile-statuses-dialog";
import {
  DATA_TABLE_CLASSES,
  type FilterFacet,
  TableFilterControls,
  type TableFilterValues,
  TableRowCheckbox,
  TableSelectHeader,
} from "@/components/table-controls";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/components/ui/command";
import { ContextMenu, ContextMenuTrigger } from "@/components/ui/context-menu";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { Input } from "@/components/ui/input";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { MOTION_EASE_OUT, MOTION_SPRING_POSITION } from "@/lib/motion";
import {
  COLOR_NAMES,
  ENGINES,
  engineFamily,
  engineLabel,
  hostOf,
  isCatalogSite,
  MAIN_WEBSITES,
  mainWebsiteLabel,
  parseTags,
  resolveColor,
} from "@/lib/profile-meta";
import { MAIN_SITE_GROUPS } from "@/lib/sites";
import { cn } from "@/lib/utils";
import { showErrorToast } from "@/lib/toast-utils";
import type { Folder, Profile, Proxy, Status } from "@/types";

const ROW_HEIGHT = 36;
const SELECT_COLUMN_WIDTH = 60;

type SortState = { id: "name" | "created" | "launched"; desc: boolean };

export interface ProfileTableActions {
  onLaunch: (profile: Profile) => Promise<unknown> | void;
  onStop: (profile: Profile) => Promise<unknown> | void;
  onOpenDetails: (profile: Profile) => void;
  onDuplicate: (profile: Profile) => void;
  onTrash: (profiles: Profile[]) => void;
  onUpdate: (profile: Profile, patch: Partial<Profile>) => Promise<unknown>;
  onBulkEdit: (profiles: Profile[]) => void;
  onMoveToFolder: (profiles: Profile[]) => void;
  onManageStatuses: () => void;
  onCreateProfile: () => void;
  onClearSearch: () => void;
  onStopAll: () => void;
  onOpenFolder: (profile: Profile) => void;
  onSaveTemplate: (profile: Profile) => void;
  onSaveQuickPreset: (profile: Profile) => void;
}

/**
 * An unset value in a row. A faint dash keeps a long table calm; the label
 * stays for screen readers, and an editable cell names its action while the
 * pointer is over it.
 */
function EmptyCellValue({ label, hint }: { label: string; hint?: string | null }) {
  return (
    <span className="flex min-w-0 flex-1 truncate text-sm text-muted-foreground">
      <span aria-hidden="true" className={cn("opacity-50", hint && "group-hover/cell:hidden")}>
        —
      </span>
      {hint && (
        <span aria-hidden="true" className="hidden truncate group-hover/cell:inline">
          {hint}
        </span>
      )}
      <span className="sr-only">{label}</span>
    </span>
  );
}

function CellLabel({ text }: { text: string }) {
  return <span className="sr-only">{`${text}: `}</span>;
}

const CELL_BUTTON = cn(
  "group/cell flex h-6 w-full min-w-0 cursor-pointer items-center rounded-md px-2 text-left text-sm transition-colors duration-100 hover:bg-foreground/8 disabled:cursor-not-allowed disabled:opacity-60",
  FOCUS_RING,
);

/** The limits a profile runs under: its own override, else the global default. */
function effectiveLimits(profile: Profile, globals?: ResourceGlobals | null) {
  const ram = profile.ramCapMb || globals?.ramCapMb || 0;
  const cpu = profile.cpuCapPct || globals?.cpuCapPct || 0;
  const net = engineFamily(profile.engine) === "chromium" ? profile.netKbps || globals?.netKbps || 0 : 0;
  return { ram, cpu, net, any: ram > 0 || cpu > 0 || net > 0 };
}

function ResourceChip({ profile, globals }: { profile: Profile; globals?: ResourceGlobals | null }) {
  const limits = effectiveLimits(profile, globals);
  if (!limits.any) return null;
  const own = profile.ramCapMb > 0 || profile.cpuCapPct > 0 || profile.netKbps > 0;
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span
          data-slot="resource-chip"
          aria-label="Resource limits apply"
          className="inline-flex h-4 shrink-0 items-center gap-1 rounded-sm bg-foreground/8 px-1 text-muted-foreground"
        >
          {limits.ram > 0 && <LuMemoryStick className="size-2.5" aria-hidden="true" />}
          {limits.cpu > 0 && <LuCpu className="size-2.5" aria-hidden="true" />}
          {limits.net > 0 && <LuGauge className="size-2.5" aria-hidden="true" />}
        </span>
      </TooltipTrigger>
      <TooltipContent>
        <p className="font-medium">{own ? "Profile limits" : "Global limits"}</p>
        <p>RAM: {limits.ram > 0 ? `${limits.ram} MB` : "Off"}</p>
        <p>CPU: {limits.cpu > 0 ? `${limits.cpu}%` : "Off"}</p>
        <p>Network: {limits.net > 0 ? `${limits.net} KB/s` : "Off"}</p>
      </TooltipContent>
    </Tooltip>
  );
}

/** The text that truncates with a tooltip only when it overflows. */
function OverflowTooltipText({ text, className }: { text: string; className?: string }) {
  const ref = React.useRef<HTMLSpanElement>(null);
  const [overflowing, setOverflowing] = React.useState(false);
  return (
    <Tooltip
      onOpenChange={(open) => {
        const el = ref.current;
        if (open && el) setOverflowing(el.scrollWidth > el.clientWidth);
      }}
    >
      <TooltipTrigger asChild>
        <span ref={ref} className={cn("block max-w-full min-w-0 truncate", className)}>
          {text}
        </span>
      </TooltipTrigger>
      {overflowing && <TooltipContent>{text}</TooltipContent>}
    </Tooltip>
  );
}

// Inline status dropdown. A status is a label, so it stays editable while
// the profile runs.
function StatusCell({
  profile,
  statuses,
  onPick,
  onManage,
}: {
  profile: Profile;
  statuses: Status[];
  onPick: (statusId: string) => Promise<unknown>;
  onManage: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = React.useState(false);
  const [isSaving, setIsSaving] = React.useState(false);
  const current = statuses.find((s) => s.id === profile.statusId) ?? null;
  const pick = async (statusId: string) => {
    setIsSaving(true);
    try {
      await onPick(statusId);
    } finally {
      setIsSaving(false);
      setOpen(false);
    }
  };
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" data-slot="profile-status-cell" disabled={isSaving} className={CELL_BUTTON}>
          <CellLabel text={t("profileTable.aria.status", { name: profile.name })} />
          {current ? (
            <ProfileStatusChip status={current} />
          ) : (
            <EmptyCellValue label={t("profileStatuses.none")} hint={t("profileStatuses.column")} />
          )}
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-52 p-0" align="start">
        <Command>
          {statuses.length > 8 && <CommandInput placeholder={t("profileStatuses.search")} />}
          <CommandList>
            <CommandEmpty>{t("profileStatuses.noMatch")}</CommandEmpty>
            <CommandGroup>
              <CommandItem value="__none__" onSelect={() => void pick("")}>
                {current === null && <LuCheck className="mr-2 size-3.5" />}
                <span className={current === null ? "" : "ml-5"}>{t("profileStatuses.none")}</span>
              </CommandItem>
              {statuses.map((status) => (
                <CommandItem
                  key={status.id}
                  value={`${status.name} ${status.id}`}
                  onSelect={() => void pick(status.id)}
                >
                  {current?.id === status.id && <LuCheck className="mr-2 size-3.5" />}
                  <span className={current?.id === status.id ? "min-w-0" : "ml-5 min-w-0"}>
                    <ProfileStatusChip status={status} />
                  </span>
                </CommandItem>
              ))}
            </CommandGroup>
            <CommandSeparator />
            <CommandGroup>
              <CommandItem
                value="__manage__"
                onSelect={() => {
                  setOpen(false);
                  onManage();
                }}
              >
                <span className="ml-5">{t("profileStatuses.manage")}</span>
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

const TAG_CLASS = "bg-foreground/8 text-foreground/80";

function TagsCell({
  profile,
  allTags,
  onSave,
}: {
  profile: Profile;
  allTags: string[];
  onSave: (tags: string[]) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const tags = parseTags(profile.tags);
  const [open, setOpen] = React.useState(false);
  const [draft, setDraft] = React.useState("");
  const visibleCount = 2;
  const hiddenCount = Math.max(0, tags.length - visibleCount);
  const toggle = (tag: string) => {
    const next = tags.includes(tag) ? tags.filter((x) => x !== tag) : [...tags, tag];
    void onSave(next);
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setDraft("");
      }}
    >
      <Tooltip>
        <TooltipTrigger asChild>
          <PopoverTrigger asChild>
            <button type="button" className={cn(CELL_BUTTON, "gap-1 overflow-hidden")}>
              <CellLabel text={t("profileTable.aria.tags", { name: profile.name })} />
              {tags.slice(0, visibleCount).map((tag) => (
                <Badge key={tag} variant="soft" className={`min-w-0 shrink truncate border-transparent px-2 py-0 text-xs ${TAG_CLASS}`}>
                  {tag}
                </Badge>
              ))}
              {tags.length === 0 && (
                <EmptyCellValue
                  hint={t("profileTable.addTagsPlaceholder")}
                  label={t("profileTable.noTags")}
                />
              )}
              {hiddenCount > 0 && (
                <Badge variant="soft" className="shrink-0 px-1.5 py-0 text-xs text-muted-foreground">
                  +{hiddenCount}
                </Badge>
              )}
            </button>
          </PopoverTrigger>
        </TooltipTrigger>
        {hiddenCount > 0 && (
          <TooltipContent className="max-w-[320px]">
            <div className="flex flex-wrap gap-1">
              {tags.map((tag) => (
                <Badge key={tag} variant="soft" className={`min-w-0 shrink truncate border-transparent px-2 py-0 text-xs ${TAG_CLASS}`}>
                  {tag}
                </Badge>
              ))}
            </div>
          </TooltipContent>
        )}
      </Tooltip>
      <PopoverContent className="w-60 p-0" align="start">
        <Command>
          <CommandInput
            placeholder={t("profileTable.addTagsPlaceholder")}
            value={draft}
            onValueChange={setDraft}
            onKeyDown={(event) => {
              const value = draft.trim().replace(/,/g, "");
              if (event.key === "Enter" && value && !allTags.includes(value)) {
                event.preventDefault();
                void onSave([...tags, value]);
                setDraft("");
              }
            }}
          />
          <CommandList>
            <CommandEmpty>
              {draft.trim() ? `Press Enter to add “${draft.trim()}”` : t("tables.noOptions")}
            </CommandEmpty>
            <CommandGroup>
              {Array.from(new Set([...tags, ...allTags])).map((tag) => (
                <CommandItem key={tag} value={tag} onSelect={() => toggle(tag)}>
                  <span
                    className={cn(
                      "grid size-4 place-items-center rounded-[4px] border border-foreground/25 transition-colors duration-100",
                      tags.includes(tag) && "border-primary bg-primary text-primary-foreground",
                    )}
                  >
                    {tags.includes(tag) && <LuCheck className="size-3" />}
                  </span>
                  <span className="flex-1 truncate">{tag}</span>
                </CommandItem>
              ))}
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

function NoteCell({
  profile,
  onSave,
}: {
  profile: Profile;
  onSave: (patch: Partial<Profile>) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = React.useState(false);
  const [value, setValue] = React.useState(profile.notes);
  const [color, setColor] = React.useState(profile.notesColor || "gray");
  React.useEffect(() => {
    if (!open) {
      setValue(profile.notes);
      setColor(profile.notesColor || "gray");
    }
  }, [open, profile.notes, profile.notesColor]);
  const save = () => {
    if (value !== profile.notes || color !== profile.notesColor)
      void onSave({ notes: value.trim(), notesColor: color });
    setOpen(false);
  };
  return (
    <Popover open={open} onOpenChange={(next) => (next ? setOpen(true) : save())}>
      <Tooltip>
        <TooltipTrigger asChild>
          <PopoverTrigger asChild>
            <button type="button" className={cn(CELL_BUTTON, "gap-1.5")}>
              <CellLabel text={t("profileTable.aria.note", { name: profile.name })} />
              {profile.notes ? (
                <>
                  <span
                    aria-hidden="true"
                    className="size-2 shrink-0 rounded-full"
                    style={{ backgroundColor: resolveColor(profile.notesColor) }}
                  />
                  <span
                    className={cn(
                      "block w-full truncate text-sm",
                      profile.notesStyle === "bold" && "font-semibold",
                      profile.notesStyle === "italic" && "italic",
                    )}
                  >
                    {profile.notes}
                  </span>
                </>
              ) : (
                <EmptyCellValue hint={t("profiles.note.placeholder")} label={t("profiles.note.empty")} />
              )}
            </button>
          </PopoverTrigger>
        </TooltipTrigger>
        {profile.notes.length > 24 && (
          <TooltipContent className="max-w-[320px]">
            <p className="wrap-break-word whitespace-pre-wrap">{profile.notes}</p>
          </TooltipContent>
        )}
      </Tooltip>
      <PopoverContent className="w-72 p-2" align="start">
        <Textarea
          variant="soft"
          autoFocus
          rows={3}
          value={value}
          placeholder={t("profiles.note.placeholder")}
          onChange={(event) => setValue(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.shiftKey) {
              event.preventDefault();
              save();
            }
          }}
          className="min-h-16 text-sm"
        />
        <div className="mt-2 flex items-center gap-1">
          {COLOR_NAMES.map((name) => (
            <button
              key={name}
              type="button"
              aria-label={name}
              aria-pressed={color === name}
              onClick={() => setColor(name)}
              className={cn(
                "grid size-6 cursor-pointer place-items-center rounded-md transition-colors duration-100 hover:bg-foreground/8",
                color === name && "bg-foreground/12",
              )}
            >
              <span className="size-2.5 rounded-full" style={{ backgroundColor: resolveColor(name) }} />
            </button>
          ))}
        </div>
      </PopoverContent>
    </Popover>
  );
}

function ProxyCell({
  profile,
  proxies,
  disabled,
  onPick,
}: {
  profile: Profile;
  proxies: Proxy[];
  disabled: boolean;
  onPick: (proxyId: string) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = React.useState(false);
  const proxy = proxies.find((p) => p.id === profile.proxyId) ?? null;
  const displayName = proxy ? proxy.name : t("profiles.table.none");
  return (
    <div className="flex min-w-0 items-center gap-2 overflow-hidden">
      <Popover open={open} onOpenChange={setOpen}>
        <Tooltip>
          <TooltipTrigger asChild>
            <PopoverTrigger asChild>
              <button
                type="button"
                disabled={disabled}
                aria-label={t("profileTable.aria.proxy", { name: profile.name, value: displayName })}
                className={cn(
                  "group/cell flex h-6 max-w-full min-w-0 items-center gap-1.5 rounded-md border-none bg-transparent px-2 py-1 text-left transition-colors duration-100",
                  FOCUS_RING,
                  disabled ? "cursor-not-allowed opacity-60" : "cursor-pointer hover:bg-foreground/8",
                )}
              >
                {proxy ? (
                  <>
                    <span className={cn("size-1.5 shrink-0 rounded-full", proxy.lastCheck ? (proxy.lastCheck.ok ? "bg-success" : "bg-destructive") : "bg-muted-foreground/40")} />
                    <span className={cn("min-w-0 truncate text-sm", proxy.lastCheck && !proxy.lastCheck.ok && "text-destructive-text")}>{displayName}</span>
                  </>
                ) : (
                  <EmptyCellValue label={displayName} hint={disabled ? null : "Direct"} />
                )}
              </button>
            </PopoverTrigger>
          </TooltipTrigger>
          {disabled && <TooltipContent>Stop the profile to change its proxy</TooltipContent>}
        </Tooltip>
        <PopoverContent className="w-[240px] p-0" align="end" sideOffset={8}>
          <Command>
            <CommandInput placeholder={t("createProfile.proxy.search")} />
            <CommandList>
              <CommandEmpty>{t("createProfile.proxy.notFound")}</CommandEmpty>
              <CommandGroup>
                <CommandItem
                  value="__none__"
                  onSelect={() => {
                    setOpen(false);
                    void onPick("");
                  }}
                >
                  <LuCheck className={cn("mr-2 size-3.5", proxy ? "opacity-0" : "opacity-100")} />
                  {t("createProfile.proxy.noProxy")}
                </CommandItem>
                {proxies.map((p) => (
                  <CommandItem
                    key={p.id}
                    value={`${p.name} ${p.host}`}
                    onSelect={() => {
                      setOpen(false);
                      void onPick(p.id);
                    }}
                  >
                    <LuCheck className={cn("mr-2 size-3.5", proxy?.id === p.id ? "opacity-100" : "opacity-0")} />
                    <span className="min-w-0 flex-1 truncate">{p.name}</span>
                    <span className="text-[11px] text-muted-foreground uppercase">{p.type}</span>
                  </CommandItem>
                ))}
              </CommandGroup>
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>
      {proxy && !disabled && <ProxyCheckPill proxy={proxy} compact />}
    </div>
  );
}

function MainWebsiteCell({
  profile,
  disabled,
  onPick,
}: {
  profile: Profile;
  disabled: boolean;
  onPick: (patch: Partial<Profile>) => Promise<unknown>;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = React.useState(false);
  const [custom, setCustom] = React.useState<string | null>(null);
  const set = profile.mainWebsite && profile.mainWebsite !== "none";
  const other = !!set && !isCatalogSite(profile.mainWebsite);
  const commitCustom = () => {
    const url = (custom ?? "").trim();
    setOpen(false);
    setCustom(null);
    if (url) void onPick({ homepage: url, mainWebsite: hostOf(url) || "other" });
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) setCustom(null);
      }}
    >
      <PopoverTrigger asChild>
        <button type="button" disabled={disabled} className={CELL_BUTTON}>
          <CellLabel text={`Main website for ${profile.name}`} />
          {set ? (
            <span className={cn("truncate", other && "font-mono text-xs")}>{mainWebsiteLabel(profile.mainWebsite)}</span>
          ) : (
            <EmptyCellValue label={t("profiles.table.none")} hint="Pick a site" />
          )}
        </button>
      </PopoverTrigger>
      <PopoverContent className="w-56 p-0" align="start">
        {custom !== null ? (
          <div className="p-2">
            <Input
              autoFocus
              variant="soft"
              value={custom}
              placeholder="https://example.com"
              spellCheck={false}
              onChange={(e) => setCustom(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitCustom();
                else if (e.key === "Escape") setCustom(null);
              }}
              className="h-8 font-mono text-xs md:text-xs"
            />
            <p className="mt-1.5 px-1 text-[11px] text-muted-foreground">Press Enter to use this homepage.</p>
          </div>
        ) : (
          <Command>
            <CommandInput placeholder="Search sites" />
            <CommandList>
              <CommandEmpty>No match</CommandEmpty>
              {MAIN_SITE_GROUPS.map((group) => (
                <CommandGroup key={group.group} heading={group.group}>
                  {group.items.map((site) => (
                    <CommandItem
                      key={site.id}
                      value={`${site.label} ${site.id}`}
                      onSelect={() => {
                        setOpen(false);
                        void onPick({ mainWebsite: site.id });
                      }}
                    >
                      <LuCheck
                        className={cn(
                          "mr-2 size-3.5",
                          (profile.mainWebsite || "none") === site.id ? "opacity-100" : "opacity-0",
                        )}
                      />
                      {site.label}
                    </CommandItem>
                  ))}
                </CommandGroup>
              ))}
              <CommandSeparator />
              <CommandGroup>
                <CommandItem value="other custom url" onSelect={() => setCustom(profile.homepage ?? "")}>
                  <LuCheck className={cn("mr-2 size-3.5", other ? "opacity-100" : "opacity-0")} />
                  Other…
                </CommandItem>
              </CommandGroup>
            </CommandList>
          </Command>
        )}
      </PopoverContent>
    </Popover>
  );
}

function SortHeader({
  sort,
  onSort,
}: {
  sort: SortState;
  onSort: (sort: SortState) => void;
}) {
  const { t } = useTranslation();
  const isActive = (id: SortState["id"], desc: boolean) => sort.id === id && sort.desc === desc;
  const options: Array<{ id: SortState["id"]; desc: boolean; label: string }> = [
    { id: "name", desc: false, label: t("profiles.sort.nameAsc") },
    { id: "name", desc: true, label: t("profiles.sort.nameDesc") },
    { id: "launched", desc: true, label: "Recently launched" },
    { id: "created", desc: true, label: t("profiles.sort.newest") },
    { id: "created", desc: false, label: t("profiles.sort.oldest") },
  ];
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="subtle"
          className="-ml-1.5 h-6 justify-start gap-1 rounded-md px-1.5 text-left text-xs font-medium"
        >
          {t("common.labels.name")}
          {isActive("name", false) ? (
            <LuArrowUp className="size-3" />
          ) : isActive("name", true) ? (
            <LuArrowDown className="size-3" />
          ) : (
            <LuArrowUpDown className="size-3 opacity-60" />
          )}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start">
        {options.map((option) => (
          <DropdownMenuItem key={`${option.id}-${option.desc}`} onClick={() => onSort(option)}>
            {isActive(option.id, option.desc) ? (
              <LuCheck className="mr-2 size-3.5" />
            ) : (
              <span className="mr-2 size-3.5" />
            )}
            {option.label}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** "28.11 19:02" (the backend's stamp) or "now", shown as it comes. */
function LaunchedCell({ profile }: { profile: Profile }) {
  const { t } = useTranslation();
  const raw = profile.lastStart;
  const m = raw ? /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})/.exec(raw) : null;
  const short = m ? `${m[2]}-${m[3]} ${m[4]}:${m[5]}` : raw;
  return (
    <span className="block truncate text-xs text-muted-foreground tabular-nums" title={raw ?? undefined}>
      {short ?? t("profileInfo.values.never")}
    </span>
  );
}

function launchedKey(value?: string) {
  if (!value) return 0;
  if (value === "now") return Number.MAX_SAFE_INTEGER;
  const match = /^(\d{1,2})\.(\d{1,2})\s+(\d{1,2}):(\d{2})/.exec(value);
  if (!match) return 1;
  const [, d, m, h, min] = match.map(Number);
  return ((m * 31 + d) * 24 + h) * 60 + min;
}

const COLUMNS = [
  { id: "select", width: SELECT_COLUMN_WIDTH },
  { id: "actions", width: 44 },
  { id: "name" },
  { id: "launched", width: 96, label: "profileInfo.fields.lastLaunched" },
  { id: "state", width: 96, label: "profileStatuses.column" },
  { id: "tags", width: 150, label: "profileTable.tagsHeader" },
  { id: "note", width: 182, label: "profileTable.noteHeader" },
  { id: "site", width: 120, label: "Main website" },
  { id: "proxy", width: 196, label: "profiles.table.proxy" },
  { id: "settings", width: 40 },
] as const;

export function ProfilesDataTable({
  profiles,
  allProfiles,
  proxies,
  statuses,
  folders,
  isLoading,
  emptyKind,
  launching,
  stopping,
  actions,
  resourceGlobals,
}: {
  profiles: Profile[];
  allProfiles: Profile[];
  proxies: Proxy[];
  statuses: Status[];
  folders: Folder[];
  isLoading: boolean;
  emptyKind: ProfilesEmptyKind;
  launching: Set<string>;
  stopping: Set<string>;
  actions: ProfileTableActions;
  resourceGlobals?: ResourceGlobals | null;
}) {
  const { t } = useTranslation();
  const motionAllowed = useMotionAllowed();
  const [sort, setSort] = React.useState<SortState>({ id: "name", desc: false });
  const [selection, setSelection] = React.useState<Set<string>>(new Set());
  const [filters, setFilters] = React.useState<TableFilterValues>({});
  const [menuProfileId, setMenuProfileId] = React.useState<string | null>(null);
  const [renaming, setRenaming] = React.useState<string | null>(null);
  const [renameValue, setRenameValue] = React.useState("");
  const anchor = React.useRef<string | null>(null);

  const allTags = React.useMemo(
    () => Array.from(new Set(allProfiles.flatMap((p) => parseTags(p.tags)))).sort(),
    [allProfiles],
  );

  const facets = React.useMemo<FilterFacet[]>(() => {
    const count = (fn: (p: Profile) => boolean) => profiles.filter(fn).length;
    return [
      {
        id: "state",
        label: t("profileStatuses.column"),
        options: statuses.map((s) => ({
          value: s.id,
          label: s.name,
          count: count((p) => p.statusId === s.id),
        })),
      },
      {
        id: "site",
        label: "Main website",
        options: [
          ...MAIN_WEBSITES.filter((m) => m.value !== "none").map((m) => ({
            value: m.value,
            label: m.label,
            count: count((p) => p.mainWebsite === m.value),
          })),
          ...Array.from(new Set(profiles.map((p) => p.mainWebsite)))
            .filter((site) => site && site !== "none" && !isCatalogSite(site))
            .map((site) => ({ value: site, label: mainWebsiteLabel(site), count: count((p) => p.mainWebsite === site) })),
        ].filter((o) => o.count > 0),
      },
      {
        id: "engine",
        label: "Engine",
        options: ENGINES.map((e) => ({
          value: e.value,
          label: engineLabel(e.value),
          count: count((p) => p.engine === e.value),
        })).filter((o) => o.count > 0),
      },
      {
        id: "tags",
        label: t("profileTable.tagsHeader"),
        options: allTags.map((tag) => ({
          value: tag,
          label: tag,
          count: count((p) => parseTags(p.tags).includes(tag)),
        })),
      },
      {
        id: "run",
        label: "Run state",
        options: [
          { value: "running", label: t("common.status.running"), count: count((p) => p.running) },
          { value: "stopped", label: "Stopped", count: count((p) => !p.running) },
        ],
      },
    ].filter((facet) => facet.options.length > 0);
  }, [profiles, statuses, allTags, t]);

  const rows = React.useMemo(() => {
    const has = (id: string, value: string) =>
      !filters[id]?.length || filters[id].includes(value);
    const filtered = profiles.filter(
      (p) =>
        has("state", p.statusId) &&
        has("site", p.mainWebsite) &&
        has("engine", p.engine) &&
        has("run", p.running ? "running" : "stopped") &&
        (!filters.tags?.length || parseTags(p.tags).some((tag) => filters.tags.includes(tag))),
    );
    const order = allProfiles.map((p) => p.id);
    const sorted = [...filtered].sort((a, b) => {
      const sign = sort.desc ? -1 : 1;
      if (sort.id === "name")
        return sign * a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });
      if (sort.id === "launched") return sign * (launchedKey(a.lastStart) - launchedKey(b.lastStart));
      // The backend lists newest first.
      return sign * (order.indexOf(b.id) - order.indexOf(a.id));
    });
    return sorted;
  }, [profiles, allProfiles, filters, sort]);

  // Drop selections whose rows are gone.
  React.useEffect(() => {
    setSelection((prev) => {
      const ids = new Set(allProfiles.map((p) => p.id));
      const next = new Set([...prev].filter((id) => ids.has(id)));
      return next.size === prev.size ? prev : next;
    });
  }, [allProfiles]);

  const selectedProfiles = allProfiles.filter((p) => selection.has(p.id));
  const hiddenSelected = selectedProfiles.filter((p) => !rows.some((r) => r.id === p.id)).length;
  const selectedVisible = rows.filter((r) => selection.has(r.id)).length;
  const filtersActive = Object.values(filters).some((v) => v.length > 0);

  const toggleRow = (id: string, shiftKey: boolean) => {
    setSelection((prev) => {
      const next = new Set(prev);
      const on = !prev.has(id);
      if (shiftKey && anchor.current) {
        const ids = rows.map((r) => r.id);
        const from = ids.indexOf(anchor.current);
        const to = ids.indexOf(id);
        if (from >= 0 && to >= 0) {
          for (const rowId of ids.slice(Math.min(from, to), Math.max(from, to) + 1)) {
            if (on) next.add(rowId);
            else next.delete(rowId);
          }
          return next;
        }
      }
      if (on) next.add(id);
      else next.delete(id);
      return next;
    });
    if (!shiftKey) anchor.current = id;
  };

  const runState = (p: Profile) => ({
    isLaunching: launching.has(p.id),
    isStopping: stopping.has(p.id),
    isRunning: p.running,
  });

  const toggleRun = (p: Profile) => {
    const s = runState(p);
    if (s.isLaunching || s.isStopping) return;
    if (s.isRunning) void actions.onStop(p);
    else void actions.onLaunch(p);
  };

  const commitRename = (p: Profile) => {
    const next = renameValue.trim();
    setRenaming(null);
    if (next && next !== p.name) void actions.onUpdate(p, { name: next });
  };

  const menuProfile = allProfiles.find((p) => p.id === menuProfileId) ?? null;
  const menuActions: RowMenuActions | null = menuProfile
    ? {
        isRunning: menuProfile.running,
        canToggleRun: !launching.has(menuProfile.id) && !stopping.has(menuProfile.id),
        canRename: !menuProfile.running,
        canTrash: !menuProfile.running,
        onToggleRun: () => toggleRun(menuProfile),
        onOpenDetails: () => actions.onOpenDetails(menuProfile),
        onRename: () => {
          setRenameValue(menuProfile.name);
          setRenaming(menuProfile.id);
        },
        onDuplicate: () => actions.onDuplicate(menuProfile),
        onMoveToGroup: () => actions.onMoveToFolder([menuProfile]),
        onOpenFolder: () => actions.onOpenFolder(menuProfile),
        onSaveTemplate: () => actions.onSaveTemplate(menuProfile),
        onSaveQuickPreset: () => actions.onSaveQuickPreset(menuProfile),
        onTrash: () => actions.onTrash([menuProfile]),
      }
    : null;

  const noProfiles = !isLoading && allProfiles.length === 0;
  const runningCount = allProfiles.filter((p) => p.running).length;
  const columnCount = COLUMNS.length;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col" data-slot="profile-table">
      <div className="mb-3 flex shrink-0 flex-wrap items-start justify-between gap-2" hidden={noProfiles}>
        <TableFilterControls
          query=""
          onQueryChange={() => {}}
          values={filters}
          onValuesChange={setFilters}
          facets={facets}
          count={rows.length}
          total={allProfiles.length}
          onReset={() => {
            setFilters({});
            actions.onClearSearch();
          }}
          showSearch={false}
        />
        <div className="flex items-center gap-1.5">
          {runningCount > 0 && (
            <Button
              variant="soft"
              size="sm"
              className="h-8 gap-1.5 rounded-lg px-2.5 text-xs"
              onClick={actions.onStopAll}
            >
              <LuSquare className="size-3 fill-current" />
              Stop all
              <span className="text-muted-foreground tabular-nums">{runningCount}</span>
            </Button>
          )}
        </div>
      </div>

      {noProfiles ? (
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <ProfilesEmptyState kind="onboarding" onCreateProfile={actions.onCreateProfile} />
        </div>
      ) : (
        <div data-slot="table-surface" className="table-surface flex min-h-0 min-w-0 flex-1 flex-col rounded-xl bg-card p-1 ring-1 ring-border">
        <div
          className={cn(
            "scroll-fade relative min-h-0 min-w-0 flex-1 overflow-auto",
            selection.size > 0 && "pb-[calc(var(--table-action-bar-height,56px)+32px)]",
          )}
          style={{ "--scroll-fade-top-offset": "32px" } as React.CSSProperties}
        >
          <Table
            role="grid"
            aria-label={t("profiles.title")}
            className={DATA_TABLE_CLASSES.table}
            style={{ minWidth: 980 }}
            containerClassName="overflow-visible"
          >
            <TableHeader className={cn(DATA_TABLE_CLASSES.header, "overflow-visible")}>
              <TableRow className={cn(DATA_TABLE_CLASSES.headerRow, "overflow-visible")}>
                {COLUMNS.map((column) => (
                  <TableHead
                    key={column.id}
                    role="columnheader"
                    className={cn(
                      DATA_TABLE_CLASSES.head,
                      ["state", "tags", "note", "site", "proxy"].includes(column.id) && "pl-4",
                    )}
                    style={{ width: "width" in column ? column.width : undefined }}
                  >
                    {column.id === "select" ? (
                      <TableSelectHeader
                        total={rows.length}
                        selected={selectedVisible}
                        withIcon
                        onChange={(checked) =>
                          setSelection((prev) => {
                            const next = new Set(prev);
                            for (const r of rows) {
                              if (checked) next.add(r.id);
                              else next.delete(r.id);
                            }
                            return next;
                          })
                        }
                      />
                    ) : column.id === "name" ? (
                      <SortHeader sort={sort} onSort={setSort} />
                    ) : "label" in column ? (
                      t(column.label)
                    ) : null}
                  </TableHead>
                ))}
              </TableRow>
            </TableHeader>
            <ContextMenu
              onOpenChange={(open) => {
                if (!open) window.setTimeout(() => setMenuProfileId(null), 150);
              }}
            >
              <ContextMenuTrigger asChild>
                <TableBody
                  className="overflow-visible"
                  onContextMenu={(event) => {
                    const rowId = (event.target as HTMLElement).closest<HTMLElement>(
                      "[data-table-row]",
                    )?.dataset.tableRow;
                    if (!rowId) {
                      event.preventDefault();
                      return;
                    }
                    setMenuProfileId(rowId);
                  }}
                >
                  {rows.length === 0 ? (
                    isLoading ? (
                      Array.from({ length: 8 }, (_, i) => (
                        <TableRow
                          key={`skeleton-${i}`}
                          className={DATA_TABLE_CLASSES.row}
                          style={{ height: `${ROW_HEIGHT}px` }}
                        >
                          <TableCell colSpan={columnCount} className="py-0">
                            <div className="flex items-center gap-3">
                              <Skeleton className="size-7 shrink-0 rounded-md" />
                              <Skeleton className="h-3" style={{ width: `${30 + ((i * 17) % 40)}%` }} />
                              <div className="flex-1" />
                              <Skeleton className="h-3 w-16" />
                              <Skeleton className="h-3 w-10" />
                            </div>
                          </TableCell>
                        </TableRow>
                      ))
                    ) : (
                      <TableRow className={DATA_TABLE_CLASSES.row}>
                        <TableCell colSpan={columnCount} className="py-16">
                          <ProfilesEmptyState
                            kind={filtersActive ? "filtered" : emptyKind}
                            onCreateProfile={actions.onCreateProfile}
                            onClearFilters={() => {
                              setFilters({});
                              actions.onClearSearch();
                            }}
                          />
                        </TableCell>
                      </TableRow>
                    )
                  ) : (
                    <AnimatePresence mode="popLayout" initial={false}>
                      {rows.map((profile, index) => {
                        const selected = selection.has(profile.id);
                        const run = runState(profile);
                        const status = statuses.find((s) => s.id === profile.statusId);
                        return (
                          <motion.tr
                            key={profile.id}
                            data-slot="table-row"
                            role="row"
                            aria-rowindex={index + 2}
                            aria-selected={selected}
                            data-table-row={profile.id}
                            data-profile-id={profile.id}
                            data-inspected={menuProfileId === profile.id ? "true" : undefined}
                            data-state={selected ? "selected" : undefined}
                            style={{ height: `${ROW_HEIGHT}px` }}
                            className={cn(
                              "transition-colors",
                              DATA_TABLE_CLASSES.row,
                              "overflow-visible",
                              profile.running && "row-run",
                            )}
                            layout={motionAllowed ? "position" : false}
                            initial={motionAllowed ? { opacity: 0.6, y: 4 } : false}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{ opacity: 0 }}
                            transition={{
                              duration: 0.2,
                              delay: motionAllowed ? Math.min(index * 0.015, 0.15) : 0,
                              ease: MOTION_EASE_OUT,
                              layout: MOTION_SPRING_POSITION,
                            }}
                            onDoubleClick={(event) => {
                              const target = event.target as HTMLElement;
                              const control = target.closest(
                                'button, a, input, textarea, [role="checkbox"], [role="combobox"], [role="button"]',
                              );
                              if (control && !control.hasAttribute("data-row-name")) return;
                              window.getSelection()?.removeAllRanges();
                              toggleRun(profile);
                            }}
                          >
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <TableRowCheckbox
                                name={profile.name}
                                checked={selected}
                                onToggle={(shift) => toggleRow(profile.id, shift)}
                                icon={
                                  <Tooltip>
                                    <TooltipTrigger asChild>
                                      <span className="flex text-muted-foreground">
                                        <EngineIcon engine={profile.engine} className="size-4" />
                                      </span>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                      {engineLabel(profile.engine)} ·{" "}
                                      {profile.launchMode === "playwright" ? "Automation" : "Direct"}
                                    </TooltipContent>
                                  </Tooltip>
                                }
                              />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <div className="flex items-center gap-2">
                                <LaunchControl
                                  profileId={profile.id}
                                  profileName={profile.name}
                                  isRunning={run.isRunning}
                                  isLaunching={run.isLaunching}
                                  isStopping={run.isStopping}
                                  canLaunch
                                  isFollower={false}
                                  tooltip={
                                    run.isRunning
                                      ? t("profiles.actions.stop")
                                      : profile.passwordProtected
                                        ? "Launch (asks for the password)"
                                        : t("profiles.actions.launch")
                                  }
                                  onLaunch={() => void actions.onLaunch(profile)}
                                  onStop={() => void actions.onStop(profile)}
                                />
                              </div>
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              {renaming === profile.id ? (
                                <Input
                                  autoFocus
                                  aria-label={t("profileTable.aria.rename", { name: profile.name })}
                                  value={renameValue}
                                  onChange={(e) => setRenameValue(e.target.value)}
                                  onKeyDown={(e) => {
                                    if (e.key === "Enter") commitRename(profile);
                                    else if (e.key === "Escape") setRenaming(null);
                                  }}
                                  onBlur={() => commitRename(profile)}
                                  className="h-6 w-full max-w-full min-w-0 border-0 px-2 py-1 text-sm leading-none font-medium shadow-none focus-visible:ring-0"
                                />
                              ) : (
                                <div className="-ml-1 flex max-w-full min-w-0 items-center gap-0.5">
                                  <button
                                    type="button"
                                    data-row-name
                                    className={cn(
                                      "mr-auto flex h-6 max-w-full min-w-0 cursor-pointer items-center gap-1.5 overflow-hidden rounded-md border-none bg-transparent px-2 py-1 text-left transition-colors duration-100 hover:bg-foreground/8",
                                      FOCUS_RING,
                                    )}
                                    onClick={() => actions.onOpenDetails(profile)}
                                  >
                                    <OverflowTooltipText
                                      text={profile.name}
                                      className="text-left leading-none font-medium"
                                    />
                                    {run.isRunning && <LiveDot />}
                                  </button>
                                  <ResourceChip profile={profile} globals={resourceGlobals} />
                                  {profile.passwordProtected && (
                                    <Tooltip>
                                      <TooltipTrigger asChild>
                                        <span>
                                          <LuLock className="size-3 text-muted-foreground" />
                                        </span>
                                      </TooltipTrigger>
                                      <TooltipContent>{t("profileInfo.badges.locked")}</TooltipContent>
                                    </Tooltip>
                                  )}
                                </div>
                              )}
                            </TableCell>
                            <TableCell className={DATA_TABLE_CLASSES.cell}>
                              <LaunchedCell profile={profile} />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <StatusCell
                                profile={profile}
                                statuses={statuses}
                                onPick={(statusId) => actions.onUpdate(profile, { statusId })}
                                onManage={actions.onManageStatuses}
                              />
                              {status ? null : null}
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <TagsCell
                                profile={profile}
                                allTags={allTags}
                                onSave={(tags) => actions.onUpdate(profile, { tags: tags.join(",") })}
                              />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <NoteCell profile={profile} onSave={(patch) => actions.onUpdate(profile, patch)} />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <MainWebsiteCell
                                profile={profile}
                                disabled={profile.running}
                                onPick={(patch) => actions.onUpdate(profile, patch)}
                              />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <ProxyCell
                                profile={profile}
                                proxies={proxies}
                                disabled={profile.running || run.isLaunching}
                                onPick={(proxyId) => actions.onUpdate(profile, { proxyId })}
                              />
                            </TableCell>
                            <TableCell className={cn(DATA_TABLE_CLASSES.cell, "overflow-visible")}>
                              <div className="flex h-9 w-full items-center justify-end">
                                <Button
                                  variant="subtle"
                                  className="size-7 rounded-md p-0"
                                  data-slot="profile-inspect-trigger"
                                  data-profile-id={profile.id}
                                  onClick={() => actions.onOpenDetails(profile)}
                                >
                                  <span className="sr-only">
                                    {t("profileTable.aria.details", { name: profile.name })}
                                  </span>
                                  <LuInfo className="size-4" />
                                </Button>
                              </div>
                            </TableCell>
                          </motion.tr>
                        );
                      })}
                    </AnimatePresence>
                  )}
                </TableBody>
              </ContextMenuTrigger>
              {menuProfile && menuActions && (
                <RowContextMenuContent
                  profile={menuProfile}
                  actions={menuActions}
                  statuses={statuses}
                  folders={folders}
                  onSetStatus={(statusId) => void actions.onUpdate(menuProfile, { statusId })}
                  onSetFolder={(folderId) => void actions.onUpdate(menuProfile, { folderId })}
                />
              )}
            </ContextMenu>
          </Table>
        </div>
        </div>
      )}

      <DataTableActionBar
        table={{
          selected: selection.size,
          hidden: hiddenSelected,
          clear: () => setSelection(new Set()),
        }}
      >
        <DataTableActionBarSelection
          table={{
            selected: selection.size,
            hidden: hiddenSelected,
            clear: () => setSelection(new Set()),
          }}
        />
        <DataTableActionBarAction
          tooltip={t("profiles.actions.launch")}
          onClick={() => {
            for (const p of selectedProfiles) if (!p.running) void actions.onLaunch(p);
          }}
        >
          <LuPlay className="fill-current" />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip={t("profiles.actions.stop")}
          onClick={() => {
            for (const p of selectedProfiles) if (p.running) void actions.onStop(p);
          }}
        >
          <LuSquare className="fill-current" />
        </DataTableActionBarAction>
        <DataTableActionBarAction tooltip="Edit fields" onClick={() => actions.onBulkEdit(selectedProfiles)}>
          <LuPencilLine />
        </DataTableActionBarAction>
        <DataTableActionBarAction tooltip="Move to folder" onClick={() => actions.onMoveToFolder(selectedProfiles)}>
          <LuFolderInput />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip="Set tags"
          onClick={() => actions.onBulkEdit(selectedProfiles)}
        >
          <LuTag />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip={t("profileInfo.duplicate")}
          onClick={() => {
            for (const p of selectedProfiles) actions.onDuplicate(p);
          }}
        >
          <LuCopy />
        </DataTableActionBarAction>
        <DataTableActionBarAction
          tooltip={t("profileTable.menu.moveToTrash")}
          onClick={() => {
            const nonRunning = selectedProfiles.filter((p) => !p.running);
            console.debug("[trash] bulk bar:", selectedProfiles.length, "selected,", nonRunning.length, "not running");
            if (nonRunning.length === 0) {
              showErrorToast(
                selectedProfiles.length > 0
                  ? "All selected profiles are running — stop them first"
                  : "No profiles selected",
              );
              return;
            }
            if (nonRunning.length < selectedProfiles.length) {
              showErrorToast(`${selectedProfiles.length - nonRunning.length} running profile(s) skipped — stop them first`);
            }
            actions.onTrash(nonRunning);
          }}
          variant="destructive"
          className="bg-destructive/12 text-destructive-text hover:bg-destructive/20"
        >
          <LuTrash2 />
        </DataTableActionBarAction>
      </DataTableActionBar>
    </div>
  );
}
