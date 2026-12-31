import * as React from "react";
import { LuDownload, LuFileArchive, LuWrench } from "react-icons/lu";
import { open } from "@tauri-apps/plugin-dialog";
import { inShell } from "@/components/window-drag-area";
import { EngineIcon } from "@/components/icons/engine-icon";
import { SettingRow } from "@/components/settings/settings-primitives";
import { Button } from "@/components/ui/button";
import { api, onEvent } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { Engine, EngineInfo } from "@/types";

const size = (bytes: number) => bytes > 0 ? `${(bytes / 1024 / 1024).toFixed(0)} MB` : "not downloaded";

/** Managed browser builds: version, size, and a Download/Repair action with live progress. */
export function ManagedEngines() {
  const [list, setList] = React.useState<EngineInfo[] | null>(null);
  const [busy, setBusy] = React.useState<Engine | null>(null);
  const [progress, setProgress] = React.useState<{ engine: string; pct: number } | null>(null);

  const refresh = React.useCallback(() => {
    api.engines().then(setList, () => setList([]));
  }, []);
  React.useEffect(refresh, [refresh]);
  React.useEffect(() => {
    let unlisten: (() => void) | undefined;
    void Promise.resolve(onEvent<{ engine: string; downloaded: number; total: number }>("engine-provision", (p) => {
      setProgress({ engine: p.engine, pct: p.total > 0 ? Math.min(100, Math.round((p.downloaded / p.total) * 100)) : 0 });
    })).then((fn) => { unlisten = fn; });
    return () => unlisten?.();
  }, []);

  const provision = async (engine: Engine) => {
    setBusy(engine);
    try {
      await api.provisionEngine(engine);
      showSuccessToast("Browser build ready");
      refresh();
    } catch (cause) {
      showErrorToast("Browser download failed", { description: errorText(cause) });
    } finally {
      setBusy(null);
      setProgress(null);
    }
  };

  const importPack = async () => {
    let file = "pack.zip";
    if (inShell()) {
      const picked = await open({ multiple: false, filters: [{ name: "Offline engine pack", extensions: ["zip"] }] });
      if (!picked || Array.isArray(picked)) return;
      file = picked;
    }
    setBusy("custom");
    try {
      const result = await api.importEnginePack(file);
      showSuccessToast("Offline pack processed", { description: `${result.imported} imported, ${result.skipped} skipped` });
      if (result.errors.length) showErrorToast("Some pack entries were skipped", { description: result.errors.slice(0, 3).join(" · ") });
      refresh();
    } catch (cause) {
      showErrorToast("Pack import failed", { description: errorText(cause) });
    } finally {
      setBusy(null);
    }
  };

  const engines = (list ?? []).filter((engine) => engine.managed);
  return (
    <>
      <SettingRow label="Offline engine pack" description="Import a release pack zip when direct downloads are blocked.">
        <Button variant="soft" size="sm" disabled={busy !== null} onClick={() => void importPack()}>
          <LuFileArchive className="size-3.5" /> Import offline pack…
        </Button>
      </SettingRow>
      {engines.map((engine) => {
        const pct = progress?.engine === engine.id ? progress.pct : null;
        return (
          <SettingRow
            key={engine.id}
            icon={<RowIcon engine={engine.id} />}
            label={engine.label.replace(" (managed)", "")}
            description={`${engine.version ?? "—"} · ${size(engine.sizeBytes ?? 0)}${engine.drm == null ? "" : engine.drm ? " · DRM" : " · no DRM"}${pct === null ? "" : ` · ${pct}%`}`}
          >
            <Button
              variant="soft"
              size="sm"
              disabled={busy !== null}
              onClick={() => provision(engine.id)}
            >
              {engine.provisioned ? <LuWrench className="size-3.5" /> : <LuDownload className="size-3.5" />}
              {busy === engine.id ? "Downloading…" : engine.provisioned ? "Repair" : "Download"}
            </Button>
          </SettingRow>
        );
      })}
    </>
  );
}

function RowIcon({ engine }: { engine: Engine }) {
  return <EngineIcon engine={engine} className="size-4 text-muted-foreground" />;
}
