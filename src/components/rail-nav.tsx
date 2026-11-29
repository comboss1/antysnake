import { motion } from "motion/react";
import {
  LuArchive,
  LuEllipsis,
  LuFolderTree,
  LuHistory,
  LuInfo,
  LuLibrary,
  LuMonitor,
  LuSettings,
  LuTrash2,
  LuUser,
  LuWifi,
} from "react-icons/lu";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { MOTION_SPRING_POSITION } from "@/lib/motion";
import { cn } from "@/lib/utils";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "./ui/dropdown-menu";
import { FOCUS_RING } from "./ui/focus-ring";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

export type AppPage =
  | "profiles"
  | "proxies"
  | "rdp"
  | "libraries"
  | "groups"
  | "history"
  | "archives"
  | "trash"
  | "settings";

type PageIcon = React.ComponentType<{ className?: string }>;

/** The icon each page wears in the rail and in the header title. */
export const PAGE_ICONS: Record<AppPage, PageIcon> = {
  profiles: LuUser,
  proxies: LuWifi,
  rdp: LuMonitor,
  libraries: LuLibrary,
  groups: LuFolderTree,
  history: LuHistory,
  archives: LuArchive,
  trash: LuTrash2,
  settings: LuSettings,
};

export const PAGE_TITLES: Record<AppPage, string> = {
  profiles: "Profiles",
  proxies: "Proxies",
  rdp: "RDP servers",
  libraries: "Libraries",
  groups: "Folders and statuses",
  history: "History",
  archives: "Archives",
  trash: "Trash",
  settings: "Settings",
};

/** Rail order, top to bottom: page transitions move in this direction. */
const PAGE_ORDER: AppPage[] = [
  "profiles",
  "proxies",
  "rdp",
  "libraries",
  "groups",
  "history",
  "archives",
  "trash",
  "settings",
];

/** +1 when `to` is further down the rail than `from`, -1 when it is above. */
export function pageDirection(from: AppPage, to: AppPage): 1 | -1 {
  return PAGE_ORDER.indexOf(to) >= PAGE_ORDER.indexOf(from) ? 1 : -1;
}

// Under 460 px of height the rail packs tighter, so every item stays on screen.
const RAIL_BUTTON = cn(
  "relative grid size-9 shrink-0 cursor-pointer place-items-center rounded-lg transition-colors duration-100 [@media(max-height:460px)]:size-7",
  FOCUS_RING,
);

/**
 * The active item's pill, shared between the rail items so the whole pill
 * glides to the next page, its 2px bar with it.
 */
function ActivePill() {
  const animate = useMotionAllowed();
  return (
    <motion.span
      aria-hidden="true"
      initial={false}
      layoutId={animate ? "rail-active-pill" : undefined}
      transition={animate ? MOTION_SPRING_POSITION : { duration: 0 }}
      data-slot="rail-active-pill"
      className="pointer-events-none absolute inset-0 rounded-lg bg-foreground/8"
    >
      <span className="absolute inset-y-1.5 left-[-7px] w-[2px] rounded-full bg-foreground" />
    </motion.span>
  );
}

function RunningDot({ running }: { running: boolean }) {
  if (!running) return null;
  return (
    <span
      aria-hidden="true"
      className="absolute top-1 right-1 size-2 rounded-full bg-success ring-2 ring-background"
    />
  );
}

const TOP_ITEMS: AppPage[] = ["profiles", "proxies", "rdp", "libraries", "groups", "history"];

const MORE_PAGES: Array<{ page: AppPage; label: string; hint: string }> = [
  { page: "archives", label: "Archives", hint: "Exported profiles and cookie backups" },
  { page: "trash", label: "Trash", hint: "Restore or purge deleted profiles" },
];

const MORE_ITEM_CLASS =
  "gap-2 px-2 py-1.5 focus:bg-foreground/5 focus:text-foreground";

export function RailNav({
  currentPage,
  onNavigate,
  onOpenAbout,
  runningCount = 0,
}: {
  currentPage: AppPage;
  onNavigate: (page: AppPage) => void;
  onOpenAbout: () => void;
  runningCount?: number;
}) {
  const { t } = useTranslation();

  return (
    <nav className="relative flex w-14 shrink-0 flex-col items-center gap-1.5 border-r border-border bg-background py-2 [@media(max-height:460px)]:gap-0.5 [@media(max-height:460px)]:py-1">
      <div className="flex min-h-0 w-full flex-col items-center gap-1 overflow-y-auto [-ms-overflow-style:none] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden [@media(max-height:460px)]:gap-0.5">
        {TOP_ITEMS.map((page) => {
          const Icon = PAGE_ICONS[page];
          const active = currentPage === page;
          const label =
            page === "profiles" && runningCount > 0
              ? `${PAGE_TITLES[page]} · ${runningCount} running`
              : PAGE_TITLES[page];
          return (
            <Tooltip key={page} delayDuration={300}>
              <TooltipTrigger asChild>
                <button
                  type="button"
                  data-rail-page={page}
                  onClick={() => onNavigate(page)}
                  aria-label={label}
                  aria-current={active ? "page" : undefined}
                  className={cn(
                    RAIL_BUTTON,
                    active
                      ? "text-foreground"
                      : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
                  )}
                >
                  {active && <ActivePill />}
                  <Icon className="relative size-[18px]" />
                  {page === "profiles" && <RunningDot running={runningCount > 0} />}
                </button>
              </TooltipTrigger>
              <TooltipContent side="right">{label}</TooltipContent>
            </Tooltip>
          );
        })}
      </div>

      <div className="flex-1" />

      <DropdownMenu>
        <Tooltip delayDuration={300}>
          <TooltipTrigger asChild>
            <DropdownMenuTrigger asChild>
              <button
                type="button"
                data-rail-page="more"
                aria-label={t("rail.more.label")}
                className={cn(
                  RAIL_BUTTON,
                  MORE_PAGES.some((item) => item.page === currentPage)
                    ? "text-foreground"
                    : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground aria-expanded:bg-foreground/8 aria-expanded:text-foreground",
                )}
              >
                {MORE_PAGES.some((item) => item.page === currentPage) && <ActivePill />}
                <LuEllipsis className="relative size-[18px]" />
              </button>
            </DropdownMenuTrigger>
          </TooltipTrigger>
          <TooltipContent side="right">{t("rail.more.label")}</TooltipContent>
        </Tooltip>
        <DropdownMenuContent
          side="right"
          align="end"
          sideOffset={8}
          aria-label={t("rail.more.label")}
          className="w-56"
        >
          {[
            ...MORE_PAGES.map((item) => ({
              ...item,
              Icon: PAGE_ICONS[item.page],
              run: () => onNavigate(item.page),
            })),
            {
              page: "about",
              label: "About AntySnake",
              hint: "Version, data folder and license",
              Icon: LuInfo,
              run: onOpenAbout,
            },
          ].map(({ page, Icon, label, hint, run }) => (
            <DropdownMenuItem
              key={page}
              data-rail-more={page}
              onSelect={run}
              className={MORE_ITEM_CLASS}
            >
              <span className="grid size-5 shrink-0 place-items-center text-muted-foreground">
                <Icon className="size-3" />
              </span>
              <span className="flex min-w-0 flex-col">
                <span className="truncate text-xs font-medium text-foreground">
                  {label}
                </span>
                <span className="truncate text-[11px] text-muted-foreground">
                  {hint}
                </span>
              </span>
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>

      <Tooltip delayDuration={300}>
        <TooltipTrigger asChild>
          <button
            type="button"
            data-rail-page="settings"
            onClick={() => onNavigate("settings")}
            aria-label={t("rail.settings")}
            aria-current={currentPage === "settings" ? "page" : undefined}
            className={cn(
              RAIL_BUTTON,
              currentPage === "settings"
                ? "text-foreground"
                : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
            )}
          >
            {currentPage === "settings" && <ActivePill />}
            <LuSettings className="relative size-[18px]" />
          </button>
        </TooltipTrigger>
        <TooltipContent side="right">{t("rail.settings")}</TooltipContent>
      </Tooltip>
    </nav>
  );
}
