import { AnimatePresence, motion } from "motion/react";
import {
  LuBell,
  LuCircleAlert,
  LuCircleCheck,
  LuInfo,
  LuTriangleAlert,
  LuX,
} from "react-icons/lu";
import { EmptyIcon } from "@/components/profile-table/empty-states";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { api } from "@/lib/api";
import { MOTION_DURATION, MOTION_EASE_OUT } from "@/lib/motion";
import { timeAgo } from "@/lib/profile-meta";
import { cn } from "@/lib/utils";
import type { NotificationItem } from "@/types";
import { Button } from "./ui/button";
import { FOCUS_RING } from "./ui/focus-ring";
import { Popover, PopoverContent, PopoverTrigger } from "./ui/popover";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";

const LEVEL: Record<
  NotificationItem["level"],
  { icon: React.ComponentType<{ className?: string }>; tone: string }
> = {
  info: { icon: LuInfo, tone: "bg-foreground/8 text-muted-foreground" },
  success: { icon: LuCircleCheck, tone: "bg-success/12 text-success-text" },
  warn: { icon: LuTriangleAlert, tone: "bg-warning/12 text-warning-text" },
  error: { icon: LuCircleAlert, tone: "bg-destructive/12 text-destructive-text" },
};

function NotificationRow({
  item,
  onDismiss,
}: {
  item: NotificationItem;
  onDismiss: () => void;
}) {
  const animate = useMotionAllowed();
  const { icon: Icon, tone } = LEVEL[item.level] ?? LEVEL.info;
  return (
    <motion.li
      layout={animate ? "position" : false}
      initial={animate ? { opacity: 0.5 } : false}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0, transition: { duration: animate ? MOTION_DURATION.fast : 0 } }}
      transition={{ duration: MOTION_DURATION.base, ease: MOTION_EASE_OUT }}
      data-slot="notification"
      data-read={item.read || undefined}
      className="group/note relative flex items-start gap-3 rounded-lg px-2 py-2 transition-colors duration-100 hover:bg-foreground/5"
    >
      <span
        aria-hidden="true"
        className={cn("grid size-7 shrink-0 place-items-center rounded-lg", tone)}
      >
        <Icon className="size-3.5" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="flex items-center gap-1.5 text-xs font-medium text-foreground">
          {!item.read && (
            <span aria-hidden="true" className="size-1.5 shrink-0 rounded-full bg-primary" />
          )}
          <span className="min-w-0 break-words">{item.title}</span>
        </p>
        {item.detail && (
          <p className="mt-0.5 text-xs text-pretty text-muted-foreground">{item.detail}</p>
        )}
        <p className="mt-1 text-[11px] text-muted-foreground tabular-nums">{timeAgo(item.ts)}</p>
      </div>
      <button
        type="button"
        aria-label={`Dismiss ${item.title}`}
        onClick={onDismiss}
        className={cn(
          "grid size-6 shrink-0 cursor-pointer place-items-center rounded-md text-muted-foreground opacity-0 transition-opacity duration-100 group-hover/note:opacity-100 hover:bg-foreground/8 hover:text-foreground focus-visible:opacity-100",
          FOCUS_RING,
        )}
      >
        <LuX className="size-3" />
      </button>
    </motion.li>
  );
}

export function NotificationsList({
  notifications,
  onChanged,
}: {
  notifications: NotificationItem[];
  onChanged: () => void;
}) {
  const animate = useMotionAllowed();
  const unread = notifications.filter((n) => !n.read).length;
  return (
    <div data-slot="notifications-panel" className="flex max-h-[min(28rem,70vh)] flex-col">
      <div className="flex items-center justify-between gap-2 px-3 pt-3 pb-2">
        <p className="text-sm font-semibold">Notifications</p>
        <Button
          variant="subtle"
          size="sm"
          className="h-7 rounded-lg px-2 text-xs"
          disabled={unread === 0}
          onClick={() => void api.readNotifications().then(onChanged, onChanged)}
        >
          Mark all read
        </Button>
      </div>
      {notifications.length === 0 ? (
        <div className="flex flex-col items-center gap-3 px-6 py-10 text-center">
          <EmptyIcon icon={LuBell} animate={animate} />
          <div>
            <p className="text-sm font-medium text-foreground">You're all caught up</p>
            <p className="mt-1 text-xs text-muted-foreground">
              Launch problems, proxy failures and watchdog events show up here.
            </p>
          </div>
        </div>
      ) : (
        <ul className="flex min-h-0 flex-col gap-0.5 overflow-y-auto px-1.5 pb-1.5">
          <AnimatePresence initial={false}>
            {notifications
              .slice()
              .sort((a, b) => b.ts - a.ts)
              .map((item) => (
                <NotificationRow
                  key={item.id}
                  item={item}
                  onDismiss={() =>
                    void api.dismissNotification(item.id).then(onChanged, onChanged)
                  }
                />
              ))}
          </AnimatePresence>
        </ul>
      )}
    </div>
  );
}

/** The bell in the header bar, with an unread count and the panel. */
export function NotificationsButton({
  notifications,
  onChanged,
}: {
  notifications: NotificationItem[];
  onChanged: () => void;
}) {
  const animate = useMotionAllowed();
  const unread = notifications.filter((n) => !n.read).length;
  return (
    <Popover
      onOpenChange={(open) => {
        if (!open && unread > 0) void api.readNotifications().then(onChanged, onChanged);
      }}
    >
      <Tooltip>
        <TooltipTrigger asChild>
          <PopoverTrigger asChild>
            <Button
              variant="subtle"
              size="icon"
              data-slot="notifications-trigger"
              aria-label={unread ? `Notifications, ${unread} unread` : "Notifications"}
              className="relative size-7 shrink-0 rounded-md"
            >
              <LuBell className="size-3.5" />
              {unread > 0 && (
                <motion.span
                  aria-hidden="true"
                  className="absolute -top-0.5 -right-0.5 grid h-3.5 min-w-3.5 place-items-center rounded-full bg-foreground px-1 text-[10px] leading-none font-semibold tabular-nums text-background"
                  initial={animate ? { scale: 0.5 } : false}
                  animate={{ scale: 1 }}
                >
                  {unread > 9 ? "9+" : unread}
                </motion.span>
              )}
            </Button>
          </PopoverTrigger>
        </TooltipTrigger>
        <TooltipContent>Notifications</TooltipContent>
      </Tooltip>
      <PopoverContent align="end" sideOffset={8} className="w-88 p-0">
        <NotificationsList notifications={notifications} onChanged={onChanged} />
      </PopoverContent>
    </Popover>
  );
}
