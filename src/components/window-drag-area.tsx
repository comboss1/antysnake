/**
 * The app draws its own title bar (no native frame). These are Donut's
 * WindowDragArea controls for Windows: minimize, maximize/restore, close
 * last, each a 46px column the full height of the bar.
 */
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { useTranslation } from "@/i18n";
import { cn } from "@/lib/utils";

export const inShell = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Runs a window command; the browser preview has no window to drive. */
export function windowCommand(run: (win: ReturnType<typeof getCurrentWindow>) => Promise<unknown>) {
  if (!inShell()) return;
  try {
    void run(getCurrentWindow()).catch((error) => console.error("Window command failed:", error));
  } catch (error) {
    console.error("Window command failed:", error);
  }
}

const INTERACTIVE =
  'button, a, input, select, textarea, label, summary, [contenteditable]:not([contenteditable="false"]), [role="button"], [role="link"], [role="tab"], [role="checkbox"], [role="switch"], [role="menuitem"], [role="option"], [role="combobox"], [tabindex]:not([tabindex="-1"]), [data-no-window-drag]';

/**
 * Drag and double-click-to-maximize for the whole title bar. A press anywhere
 * in the bar moves the window unless it lands on (or inside) a control, so
 * the empty space around the folder strip, the wordmark and the page title
 * all drag. The bar deliberately carries no `data-tauri-drag-region`: Tauri's
 * own handler only fires when the press hits that exact element, and running
 * both would toggle maximize twice on a double-click.
 */
export function onTitlebarMouseDown(event: React.MouseEvent<HTMLElement>) {
  if (event.button !== 0) return;
  const target = event.target as Element | null;
  // React bubbles events out of portals, so popovers opened from the bar
  // (notifications, watchdog) land here too; only the bar's own DOM drags.
  if (!target || !event.currentTarget.contains(target)) return;
  const control = target.closest(INTERACTIVE);
  if (control && event.currentTarget.contains(control)) return;
  if (!inShell()) {
    console.debug("[titlebar] mousedown outside the Tauri shell; nothing to drag");
    return;
  }
  event.preventDefault();
  const win = getCurrentWindow();
  const run = event.detail === 2 ? win.toggleMaximize() : win.startDragging();
  run.catch((error) => console.error("[titlebar] window drag failed:", error));
}

const CONTROL = "flex h-full w-[46px] shrink-0 cursor-default items-center justify-center text-muted-foreground transition-colors duration-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring";

export function WindowControls({ className }: { className?: string }) {
  const { t } = useTranslation();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!inShell()) return;
    const win = getCurrentWindow();
    let cancelled = false;
    const sync = () =>
      win.isMaximized().then(
        (value) => !cancelled && setMaximized(value),
        () => {},
      );
    void sync();
    const unlisten = win.onResized(() => void sync());
    return () => {
      cancelled = true;
      void unlisten.then((off) => off()).catch((e) => console.error("drag failed:", e));
    };
  }, []);

  return (
    <div data-slot="window-controls" className={cn("flex h-full shrink-0 items-stretch", className)}>
      <button
        type="button"
        aria-label={t("common.window.minimize")}
        className={cn(CONTROL, "hover:bg-foreground/8 hover:text-foreground")}
        onClick={() => windowCommand((win) => win.minimize())}
      >
        <svg width="10" height="1" viewBox="0 0 10 1" fill="currentColor" aria-hidden="true">
          <rect width="10" height="1" />
        </svg>
      </button>
      <button
        type="button"
        aria-label={maximized ? t("common.window.restore") : t("common.window.maximize")}
        className={cn(CONTROL, "hover:bg-foreground/8 hover:text-foreground")}
        onClick={() => windowCommand((win) => win.toggleMaximize())}
      >
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.1" aria-hidden="true">
            <rect x="1" y="3" width="6" height="6" />
            <path d="M3 3 V1 H9 V7 H7" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.1" aria-hidden="true">
            <rect x="1" y="1" width="8" height="8" />
          </svg>
        )}
      </button>
      <button
        type="button"
        aria-label={t("common.window.close")}
        className={cn(CONTROL, "hover:bg-[#e81123] hover:text-white")}
        onClick={() => windowCommand((win) => win.close())}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.1" aria-hidden="true">
          <line x1="1" y1="1" x2="9" y2="9" />
          <line x1="9" y1="1" x2="1" y2="9" />
        </svg>
      </button>
    </div>
  );
}

/** Kept for the donor's import sites: the controls live in the header now. */
export function WindowDragArea() {
  return null;
}
