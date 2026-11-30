import * as React from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { LuDownload, LuRefreshCw, LuRotateCcw } from "react-icons/lu";
import { SettingRow } from "@/components/settings/settings-primitives";
import { Button } from "@/components/ui/button";
import { inShell } from "@/components/window-drag-area";
import { showErrorToast } from "@/lib/toast-utils";

type Phase = "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "error";

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
let mockCheck = 0;

/** Update check / install row. In browser preview it fakes a release then an up-to-date answer. */
export function UpdateRow({ version }: { version: string }) {
  const [phase, setPhase] = React.useState<Phase>("idle");
  const [release, setRelease] = React.useState<{ version: string; notes: string } | null>(null);
  const [progress, setProgress] = React.useState(0);
  const [error, setError] = React.useState("");
  const pending = React.useRef<Update | null>(null);

  React.useEffect(() => () => { void pending.current?.close(); }, []);

  const checkNow = async () => {
    setPhase("checking");
    setError("");
    setProgress(0);
    setRelease(null);
    await pending.current?.close().catch(() => undefined);
    pending.current = null;
    try {
      if (!inShell()) {
        await sleep(650);
        if (mockCheck++ === 0) {
          setRelease({ version: "0.2.2", notes: "Preview update: taskbar titles, managed browser and passkey fixes." });
          setPhase("available");
        } else {
          setPhase("current");
        }
        return;
      }
      const update = await check();
      if (!update) { setPhase("current"); return; }
      pending.current = update;
      setRelease({ version: update.version, notes: update.body ?? "" });
      setPhase("available");
    } catch (cause) {
      const message = String(cause);
      if (/404|release json|valid release|not found/i.test(message)) {
        setPhase("current");
        setError("No published release yet.");
      } else {
        setPhase("error");
        setError(message);
      }
    }
  };

  const install = async () => {
    const update = pending.current;
    setPhase("downloading");
    setProgress(0);
    setError("");
    try {
      if (!inShell() || !update) {
        for (let step = 1; step <= 20; step++) {
          await sleep(90);
          setProgress(step * 5);
        }
        setPhase("ready");
        return;
      }
      let total = 0;
      let received = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
        } else if (event.event === "Progress") {
          received += event.data.chunkLength;
          if (total > 0) setProgress(Math.min(100, Math.round((received / total) * 100)));
        } else {
          setProgress(100);
        }
      });
      setPhase("ready");
    } catch (cause) {
      setPhase("error");
      setError(String(cause));
      showErrorToast("Update failed");
    }
  };

  const restart = async () => {
    if (!inShell()) { window.location.reload(); return; }
    try {
      await relaunch();
    } catch (cause) {
      showErrorToast("Could not restart", { description: String(cause) });
    }
  };

  const description = (() => {
    if (phase === "checking") return `Checking for updates… AntySnake ${version}`;
    if (phase === "current") return `AntySnake ${version} is up to date${error ? ` · ${error}` : ""}`;
    if (phase === "available" && release) return `AntySnake ${version} · version ${release.version} is available`;
    if (phase === "downloading") return `Downloading ${release?.version ?? "update"}… ${progress}%`;
    if (phase === "ready") return `Version ${release?.version ?? ""} is ready. Restart to finish.`;
    if (phase === "error") return `AntySnake ${version} · ${error}`;
    return `AntySnake ${version}`;
  })();

  return (
    <SettingRow label="Updates" description={description} slot="settings-update">
      {phase === "available" && release?.notes && (
        <div className="max-h-28 w-full overflow-y-auto whitespace-pre-wrap rounded-lg bg-foreground/5 px-3 py-2 text-xs text-muted-foreground">
          {release.notes}
        </div>
      )}
      {phase === "downloading" && (
        <div className="h-1.5 w-full overflow-hidden rounded-full bg-foreground/10" role="progressbar" aria-valuenow={progress} aria-valuemin={0} aria-valuemax={100}>
          <div className="h-full rounded-full bg-primary transition-[width] duration-200" style={{ width: `${progress}%` }} />
        </div>
      )}
      {phase === "available" ? (
        <Button variant="soft" size="sm" onClick={install}>
          <LuDownload className="size-3.5" /> Install {release?.version}
        </Button>
      ) : phase === "ready" ? (
        <Button variant="soft" size="sm" onClick={restart}>
          <LuRotateCcw className="size-3.5" /> Restart
        </Button>
      ) : (
        <Button
          variant="soft"
          size="sm"
          onClick={checkNow}
          disabled={phase === "checking" || phase === "downloading"}
        >
          <LuRefreshCw className={phase === "checking" ? "size-3.5 animate-spin" : "size-3.5"} />
          {phase === "checking" ? "Checking…" : "Check for updates"}
        </Button>
      )}
    </SettingRow>
  );
}
