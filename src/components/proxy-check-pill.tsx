import { useEffect, useState } from "react";
import { LuCheck, LuCircleDashed, LuRefreshCw, LuX } from "react-icons/lu";
import { type CheckState, CheckPill, CheckSpinner } from "@/components/entity-page";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { api } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast } from "@/lib/toast-utils";
import type { Proxy } from "@/types";

type Result = NonNullable<Proxy["lastCheck"]>;

/**
 * A proxy's last check (Donut's ProxyCheckButton): a pill in the proxies
 * table, a compact mark in the profile table. Opens the route details.
 */
export function ProxyCheckPill({
  proxy,
  compact = false,
  onChecked,
}: {
  proxy: Proxy;
  compact?: boolean;
  onChecked?: (result: Result) => void;
}) {
  const [result, setResult] = useState<Result | null>(proxy.lastCheck ?? null);
  const [checking, setChecking] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => setResult(proxy.lastCheck ?? null), [proxy.lastCheck]);

  const check = async () => {
    setChecking(true);
    try {
      const next = await api.checkProxy(proxy.id);
      if (next) {
        setResult(next);
        onChecked?.(next);
      }
    } catch (error) {
      showErrorToast(`Check failed: ${errorText(error)}`);
    } finally {
      setChecking(false);
    }
  };

  const state: CheckState = checking ? "checking" : !result ? "idle" : result.ok ? "ok" : "failed";
  const location = result?.ok ? [result.city, result.org].filter(Boolean).join(" · ") : "";

  const trigger = compact ? (
    <Button
      variant="ghost"
      size="sm"
      className="row-reveal size-7 p-0 data-[state=open]:opacity-100"
      data-check-state={state}
      style={state === "failed" ? { opacity: 1 } : undefined}
      aria-label={state === "idle" ? "Check proxy" : "Route details"}
      onClick={(event) => {
        if (!result) {
          event.preventDefault();
          void check();
        }
      }}
    >
      {state === "checking" ? (
        <CheckSpinner />
      ) : state === "ok" ? (
        <LuCheck className="size-3 text-success-text" />
      ) : state === "failed" ? (
        <LuX className="size-3 text-destructive-text" />
      ) : (
        <LuCircleDashed className="size-3.5 text-muted-foreground" />
      )}
    </Button>
  ) : (
    <CheckPill
      state={state}
      resultKey={result?.when}
      onClick={(event) => {
        if (!result) {
          event.preventDefault();
          void check();
        }
      }}
      aria-busy={checking}
      icon={
        state === "checking" ? (
          <CheckSpinner />
        ) : state === "ok" ? (
          <LuCheck className="text-success-text" />
        ) : state === "failed" ? (
          <LuX />
        ) : (
          <LuCircleDashed />
        )
      }
    >
      {state === "checking"
        ? "Checking…"
        : state === "ok"
          ? result?.city || "Working"
          : state === "failed"
            ? result?.error || "Failed"
            : "Not checked"}
    </CheckPill>
  );

  return (
    <Popover open={open && !!result} onOpenChange={setOpen}>
      <Tooltip>
        <TooltipTrigger asChild>
          <PopoverTrigger asChild>{trigger}</PopoverTrigger>
        </TooltipTrigger>
        <TooltipContent>
          {checking ? (
            <p>Checking the route…</p>
          ) : result?.ok ? (
            <div className="space-y-0.5">
              <p>{location || "Working"}</p>
              <p className="text-xs text-primary-foreground/75">IP {result.ip}</p>
            </div>
          ) : result ? (
            <p>Last check failed: {result.error}</p>
          ) : (
            <p>Check this proxy</p>
          )}
        </TooltipContent>
      </Tooltip>
      {result && (
        <PopoverContent align="end" className="w-64 p-3">
          <p className="text-sm font-medium">{proxy.name}</p>
          <dl className="mt-2 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg bg-foreground/5 px-3 py-2 text-xs">
            <dt className="text-muted-foreground">Result</dt>
            <dd className={result.ok ? "text-success-text" : "text-destructive-text"}>
              {result.ok ? "Working" : "Failed"}
            </dd>
            {result.ok ? (
              <>
                <dt className="text-muted-foreground">IP</dt>
                <dd className="font-mono">{result.ip ?? "—"}</dd>
                <dt className="text-muted-foreground">City</dt>
                <dd className="truncate">{result.city ?? "—"}</dd>
                <dt className="text-muted-foreground">Network</dt>
                <dd className="truncate">{result.org ?? "—"}</dd>
              </>
            ) : (
              <>
                <dt className="text-muted-foreground">Error</dt>
                <dd className="break-words">{result.error ?? "—"}</dd>
              </>
            )}
            <dt className="text-muted-foreground">Checked</dt>
            <dd>{result.when}</dd>
          </dl>
          <Button
            variant="soft"
            size="sm"
            className="mt-3 w-full gap-1.5 rounded-lg text-xs"
            disabled={checking}
            onClick={() => void check()}
          >
            <LuRefreshCw className="size-3.5" />
            Check again
          </Button>
        </PopoverContent>
      )}
    </Popover>
  );
}
