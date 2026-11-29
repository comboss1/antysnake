import { LuRefreshCw, LuShieldCheck } from "react-icons/lu";
import { SiMullvad } from "react-icons/si";
import { StatusLight } from "@/components/ui/settings-panel";
import { cn } from "@/lib/utils";
import type { Watchdog } from "@/types";
import { FOCUS_RING } from "./ui/focus-ring";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "./ui/popover";
import { Button } from "./ui/button";

/**
 * The VPN exit the watchdog keeps pinned, in the header bar. Built like
 * Donut's sync-health light: quiet when healthy, tinted when it needs you.
 */
export function WatchdogIndicator({
  watchdog,
  onRepin,
}: {
  watchdog: Watchdog | null;
  onRepin: () => void;
}) {
  if (!watchdog) return null;
  const off = watchdog.provider === "off" || watchdog.check === false;
  const pending = !off && !watchdog.city && !watchdog.stale && !watchdog.mismatch;
  const tone = off
    ? "muted"
    : watchdog.mismatch
      ? "destructive"
      : pending
        ? "warning"
        : !watchdog.healthy || watchdog.stale
          ? "destructive"
          : "success";
  const mullvad = watchdog.provider === "mullvad";
  const providerName = mullvad ? "Mullvad" : "VPN";
  const ProviderIcon = mullvad ? SiMullvad : LuShieldCheck;
  const label = off
    ? "Watchdog off"
    : pending
      ? "Checking exit…"
      : watchdog.mismatch
        ? `Exit drifted from ${watchdog.expected}`
        : watchdog.healthy
          ? `Exit ${watchdog.city ?? "unknown"}`
          : "Exit unreachable";
  return (
    <Popover>
      <PopoverTrigger asChild>
        <button
          type="button"
          data-slot="watchdog"
          data-state={tone}
          className={cn(
            "flex h-7 shrink-0 cursor-pointer items-center gap-2 rounded-md px-2 text-xs transition-colors duration-100",
            tone === "success"
              ? "text-muted-foreground hover:bg-foreground/5 hover:text-foreground"
              : tone === "warning"
                ? "bg-warning/10 text-warning-text hover:bg-warning/15"
                : tone === "muted"
                  ? "text-muted-foreground hover:bg-foreground/5 hover:text-foreground"
                  : "bg-destructive/10 text-destructive-text hover:bg-destructive/15",
            FOCUS_RING,
          )}
        >
          <StatusLight tone={tone} live={tone === "success"} />
          <ProviderIcon className="size-3 shrink-0 opacity-70" aria-hidden="true" />
          <span className="hidden max-w-44 truncate min-[960px]:inline">
            <span className="text-muted-foreground">{providerName} · </span>
            {label}
          </span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-72 p-3">
        <div className="flex items-start gap-3">
          <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-foreground/8 text-muted-foreground">
            <ProviderIcon className="size-4" />
          </span>
          <div className="min-w-0 flex-1">
            <p className="text-sm font-medium">{watchdog.city ?? "Unknown exit"}</p>
            <p className="font-mono text-xs text-muted-foreground">{watchdog.ip ?? "—"}</p>
          </div>
        </div>
        <dl className="mt-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg bg-foreground/5 px-3 py-2 text-xs">
          <dt className="text-muted-foreground">Provider</dt>
          <dd className="truncate">{off ? "Off" : mullvad ? "Mullvad (relay pinned)" : "Generic VPN (check only)"}</dd>
          <dt className="text-muted-foreground">Expected</dt>
          <dd className="truncate">{watchdog.expected || "—"}</dd>
          {mullvad && (
            <>
              <dt className="text-muted-foreground">Auto re-pin</dt>
              <dd>{watchdog.autoRepin ? "On" : "Off"}</dd>
              <dt className="text-muted-foreground">Last re-pin</dt>
              <dd className="truncate">{watchdog.lastRepin ?? "Never"}</dd>
            </>
          )}
        </dl>
        {mullvad && (
        <Button
          variant="soft"
          size="sm"
          className="mt-3 w-full gap-1.5 rounded-lg text-xs"
          onClick={onRepin}
        >
          <LuRefreshCw className="size-3.5" />
          Re-pin exit now
        </Button>
        )}
      </PopoverContent>
    </Popover>
  );
}
