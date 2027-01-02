import { motion } from "motion/react";
import { useState } from "react";
import { LuLoaderCircle, LuPlus, LuSearch, LuX, LuZap } from "react-icons/lu";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { MOTION_SPRING, MOTION_SPRING_POSITION } from "@/lib/motion";
import { cn } from "@/lib/utils";
import type { NotificationItem, Watchdog } from "@/types";
import { TickingCount } from "./entity-page";
import { AppLogo } from "./icons/app-logo";
import { NotificationsButton } from "./notifications-panel";
import { type AppPage, PAGE_ICONS } from "./rail-nav";
import { Button } from "./ui/button";
import { FOCUS_RING } from "./ui/focus-ring";
import { Input } from "./ui/input";
import { ScrollStrip } from "./ui/scroll-strip";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
import { WatchdogIndicator } from "./watchdog-indicator";
import { onTitlebarMouseDown, WindowControls } from "./window-drag-area";

export const ALL_FILTER_ID = "__all__";

// The strip scrolls and keeps 2px of padding, so the ring sits on the edge.
const STRIP_BUTTON = cn(
  "relative flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-1 text-xs transition-colors duration-100",
  FOCUS_RING,
  "focus-visible:ring-offset-0",
);

/** The underline under the active folder, shared so it slides between them. */
function GroupUnderline({ animate }: { animate: boolean }) {
  return (
    <motion.span
      aria-hidden="true"
      layoutId={animate ? "group-strip-underline" : undefined}
      initial={false}
      transition={animate ? MOTION_SPRING_POSITION : { duration: 0 }}
      className="absolute inset-x-1 bottom-0 h-0.5 rounded-full bg-foreground"
    />
  );
}

/** Donut's profile search box: a soft field that widens while in use. */
function ProfileSearchInput({
  value,
  onChange,
}: {
  value: string;
  onChange: (value: string) => void;
}) {
  const { t } = useTranslation();
  const [focused, setFocused] = useState(false);
  const expanded = focused || value.length > 0;
  return (
    <div
      data-slot="profile-search"
      data-expanded={expanded || undefined}
      className={cn(
        "group/search relative h-7 shrink-0 rounded-lg transition-[width] duration-200 ease-[var(--ease-out)]",
        expanded ? "w-56 min-[860px]:w-72" : "w-36 min-[860px]:w-48",
      )}
    >
      <span
        aria-hidden="true"
        className="pointer-events-none absolute inset-0 origin-left rounded-lg bg-foreground/5 transition-[background-color,box-shadow] duration-200 ease-out group-focus-within/search:bg-foreground/8 group-focus-within/search:ring-2 group-focus-within/search:ring-foreground/15 group-hover/search:bg-foreground/8 motion-reduce:transition-none"
      />
      <LuSearch className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
      <Input
        id="profile-search-input"
        type="text"
        variant="bare"
        autoComplete="off"
        spellCheck={false}
        placeholder={t("header.searchPlaceholder")}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
        onKeyDown={(event) => {
          if (event.key === "Escape") onChange("");
        }}
        className="relative h-7 pr-7 pl-8 text-xs md:text-xs"
      />
      {value && (
        <button
          type="button"
          aria-label={t("common.buttons.clear")}
          onClick={() => onChange("")}
          className={cn(
            "absolute top-1/2 right-1 grid size-5 -translate-y-1/2 cursor-pointer place-items-center rounded-md text-muted-foreground hover:bg-foreground/8 hover:text-foreground",
            FOCUS_RING,
          )}
        >
          <LuX className="size-3" />
        </button>
      )}
    </div>
  );
}

interface Props {
  onCreateProfile: () => void;
  onQuickCreate: () => void;
  quickCreating?: boolean;
  quickPresetName?: string;
  onHome: () => void;
  searchQuery: string;
  onSearchQueryChange: (query: string) => void;
  groups: { id: string; name: string; count: number }[];
  totalProfiles: number;
  selectedGroupId: string;
  onGroupSelect: (groupId: string) => void;
  pageTitle?: string;
  page: AppPage;
  pageDirection?: 1 | -1;
  notifications: NotificationItem[];
  onNotificationsChanged: () => void;
  watchdog: Watchdog | null;
  onRepin: () => void;
}

/**
 * The app's title bar (the window has no native frame): logo and wordmark,
 * the page's own controls, then the window controls with close last.
 */
export function HomeHeader({
  onCreateProfile,
  onQuickCreate,
  quickCreating = false,
  quickPresetName = "Default",
  onHome,
  searchQuery,
  onSearchQueryChange,
  groups,
  totalProfiles,
  selectedGroupId,
  onGroupSelect,
  pageTitle,
  page,
  pageDirection = 1,
  notifications,
  onNotificationsChanged,
  watchdog,
  onRepin,
}: Props) {
  const { t } = useTranslation();
  const motionAllowed = useMotionAllowed();
  const PageIcon = PAGE_ICONS[page];
  const showProfileToolbar = !pageTitle;
  const [wobbleKey, setWobbleKey] = useState(0);

  return (
    <div
      data-slot="titlebar"
      onMouseDown={onTitlebarMouseDown}
      className="flex h-10 shrink-0 items-center gap-2 border-b border-border bg-card select-none"
    >
      {/* The logo sits over the rail's column, the wordmark beside it. */}
      <div className="-mr-2 flex h-full w-14 shrink-0 items-center justify-center">
        <button
          type="button"
          aria-label="AntySnake · Profiles"
          onClick={() => {
            if (page !== "profiles") onHome();
            else if (motionAllowed) setWobbleKey((k) => k + 1);
          }}
          className={cn("grid size-8 cursor-pointer place-items-center rounded-lg", FOCUS_RING)}
        >
          <span
            key={wobbleKey}
            className={cn("inline-grid place-items-center", wobbleKey > 0 && "animate-[wiggle_0.3s_ease-in-out]")}
          >
            <AppLogo className="size-6" />
          </span>
        </button>
      </div>
      <span className="shrink-0 text-[13px] font-semibold tracking-tight text-foreground">
        AntySnake
      </span>
      <span aria-hidden="true" className="mx-1.5 h-4 w-px shrink-0 bg-border" />

      {pageTitle ? (
        <h1
          data-slot="page-title"
          className="relative flex min-w-0 items-center text-xs font-semibold text-card-foreground"
        >
          <motion.span
            key={pageTitle}
            className="flex min-w-0 items-center gap-2"
            initial={motionAllowed ? { y: pageDirection * 8, opacity: 0.5 } : false}
            animate={{ y: 0, opacity: 1 }}
            transition={MOTION_SPRING.snappy}
          >
            <motion.span
              aria-hidden="true"
              className="grid size-5 shrink-0 place-items-center rounded-md bg-foreground/5 text-muted-foreground"
              initial={motionAllowed ? { scale: 0.8 } : false}
              animate={{ scale: 1 }}
              transition={MOTION_SPRING.snappy}
            >
              <PageIcon className="size-3" />
            </motion.span>
            <span className="truncate">{pageTitle}</span>
          </motion.span>
        </h1>
      ) : null}

      {showProfileToolbar && (
        <ScrollStrip
          data-slot="profile-group-strip"
          className="min-w-0 flex-1"
          stripClassName="gap-3"
          activeKey={selectedGroupId}
          scrollLeftLabel={t("header.scrollGroupsLeft")}
          scrollRightLabel={t("header.scrollGroupsRight")}
        >
          {[{ id: ALL_FILTER_ID, name: t("groups.all"), count: totalProfiles }, ...groups].map(
            (group) => {
              const active = selectedGroupId === group.id;
              return (
                <button
                  key={group.id}
                  type="button"
                  title={group.name}
                  aria-current={active ? "true" : undefined}
                  onClick={() => onGroupSelect(group.id)}
                  className={cn(
                    STRIP_BUTTON,
                    active
                      ? "font-medium text-foreground"
                      : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  {active && <GroupUnderline animate={motionAllowed} />}
                  <span className="max-w-40 truncate">{group.name}</span>
                  <TickingCount
                    value={group.count}
                    className="text-[11px] text-muted-foreground"
                  />
                </button>
              );
            },
          )}
        </ScrollStrip>
      )}

      {!showProfileToolbar && <div className="h-full flex-1" />}

      <WatchdogIndicator watchdog={watchdog} onRepin={onRepin} />

      <NotificationsButton
        notifications={notifications}
        onChanged={onNotificationsChanged}
      />

      {showProfileToolbar && (
        <ProfileSearchInput value={searchQuery} onChange={onSearchQueryChange} />
      )}

      {showProfileToolbar && (
        <div className="flex shrink-0 items-center gap-1">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="sm"
                variant="soft"
                data-slot="quick-profile"
                disabled={quickCreating}
                onClick={onQuickCreate}
                className="flex h-7 items-center gap-1 px-2 text-xs"
              >
                {quickCreating ? (
                  <LuLoaderCircle className="size-3.5 animate-spin" />
                ) : (
                  <LuZap className="size-3.5" />
                )}
                Quick
              </Button>
            </TooltipTrigger>
            <TooltipContent>Create a profile from quick preset “{quickPresetName}”</TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <span className="shrink-0">
                <Button
                  size="sm"
                  data-slot="new-profile"
                  onClick={onCreateProfile}
                  className="flex h-7 items-center gap-1.5 px-2.5 text-xs"
                >
                  <LuPlus className="size-3.5" />
                  {t("header.newProfile")}…
                </Button>
              </span>
            </TooltipTrigger>
            <TooltipContent>{t("header.createProfile")}</TooltipContent>
          </Tooltip>
        </div>
      )}

      <span aria-hidden="true" className="ml-1 h-4 w-px shrink-0 bg-border" />
      <WindowControls className="-ml-2" />
    </div>
  );
}
