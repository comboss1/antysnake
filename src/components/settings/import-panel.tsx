import * as React from "react";
import { LuCircleAlert, LuCircleCheck, LuEye, LuFolderOpen, LuImport, LuInfo } from "react-icons/lu";
import { LoadingButton } from "@/components/loading-button";
import { SelectField } from "@/components/profile-fields";
import { SettingBlock, SettingRow, SettingsCard } from "@/components/settings/settings-primitives";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import { pickFile } from "@/lib/file-dialog";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import { cn } from "@/lib/utils";
import type { ImportSummary } from "@/types";

type Source = "dolphin" | "octo" | "generic";

const SOURCES: { value: Source; label: string; hint: string; extensions: string[] }[] = [
  { value: "dolphin", label: "Dolphin Anty", hint: "Profiles export (.json or .zip)", extensions: ["json", "zip"] },
  { value: "octo", label: "Octo Browser", hint: "Profiles export (.json or .csv)", extensions: ["json", "csv"] },
  { value: "generic", label: "Generic CSV / JSON", hint: "One profile per row or object", extensions: ["csv", "json"] },
];

function Summary({ result, preview }: { result: ImportSummary; preview: boolean }) {
  const failed = result.imported === 0 && result.errors.length > 0;
  return (
    <div
      data-slot="import-summary"
      className={cn(
        "rounded-lg px-3 py-2.5 text-xs ring-1",
        failed ? "bg-destructive/5 ring-destructive/20" : "bg-foreground/3 ring-border",
      )}
    >
      <p className="flex items-center gap-1.5 text-sm font-medium">
        {failed ? (
          <LuCircleAlert className="size-4 text-destructive-text" />
        ) : (
          <LuCircleCheck className="size-4 text-muted-foreground" />
        )}
        {preview ? "Preview" : "Import finished"}
      </p>
      <dl className="mt-2 grid grid-cols-3 gap-2">
        {[
          { label: preview ? "Would import" : "Imported", value: result.imported },
          { label: "Skipped", value: result.skipped },
          { label: "Errors", value: result.errors.length },
        ].map((item) => (
          <div key={item.label} className="rounded-md bg-card px-2.5 py-1.5 ring-1 ring-border">
            <dt className="text-[11px] text-muted-foreground">{item.label}</dt>
            <dd className="text-base font-semibold tabular-nums">{item.value}</dd>
          </div>
        ))}
      </dl>
      {result.errors.length > 0 && (
        <ul className="mt-2 flex max-h-32 flex-col gap-0.5 overflow-y-auto font-mono text-[11px] text-destructive-text">
          {result.errors.map((error, index) => (
            <li key={`${index}-${error}`} className="truncate" title={error}>
              {error}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** Settings → Import: profiles from other anti-detect browsers, metadata only. */
export function ImportPanel({ onImported }: { onImported: () => void }) {
  const [source, setSource] = React.useState<Source>("dolphin");
  const [file, setFile] = React.useState("");
  const [busy, setBusy] = React.useState<"preview" | "import" | null>(null);
  const [result, setResult] = React.useState<{ summary: ImportSummary; preview: boolean } | null>(null);
  const meta = SOURCES.find((s) => s.value === source)!;

  const run = async (dryRun: boolean) => {
    if (!file.trim()) return;
    setBusy(dryRun ? "preview" : "import");
    try {
      const summary = await api.importProfiles(source, file.trim(), dryRun);
      setResult({ summary, preview: dryRun });
      if (!dryRun) {
        if (summary.imported > 0) showSuccessToast(`Imported ${summary.imported} profile${summary.imported === 1 ? "" : "s"}`);
        onImported();
      }
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setBusy(null);
    }
  };

  return (
    <SettingsCard>
      <SettingRow label="Source" description={meta.hint} htmlFor="import-source">
        <div className="w-52">
          <SelectField
            id="import-source"
            value={source}
            onChange={(v) => {
              setSource(v as Source);
              setResult(null);
            }}
            options={SOURCES.map((s) => ({ value: s.value, label: s.label }))}
          />
        </div>
      </SettingRow>
      <SettingBlock label="Export file" description="The file the other browser exported. Nothing is changed until you press Import.">
        <div className="flex gap-2">
          <Input
            id="import-file"
            variant="soft"
            value={file}
            onChange={(e) => {
              setFile(e.target.value);
              setResult(null);
            }}
            placeholder={`C:\\Users\\you\\Downloads\\profiles.${meta.extensions[0]}`}
            spellCheck={false}
            className="h-9 font-mono text-xs md:text-xs"
          />
          <Button
            variant="soft"
            className="h-9 shrink-0 gap-1.5 rounded-lg"
            onClick={async () => {
              const path = await pickFile({
                title: `Choose a ${meta.label} export`,
                filters: [{ name: meta.label, extensions: meta.extensions }],
              }).catch(() => null);
              if (path) {
                setFile(path);
                setResult(null);
              }
            }}
          >
            <LuFolderOpen className="size-3.5" />
            Browse
          </Button>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <LoadingButton
            variant="soft"
            size="sm"
            className="gap-1.5 rounded-lg"
            isLoading={busy === "preview"}
            disabled={!file.trim() || busy !== null}
            onClick={() => void run(true)}
          >
            <LuEye className="size-3.5" />
            Preview
          </LoadingButton>
          <LoadingButton
            size="sm"
            className="gap-1.5 rounded-lg"
            isLoading={busy === "import"}
            disabled={!file.trim() || busy !== null}
            onClick={() => void run(false)}
          >
            <LuImport className="size-3.5" />
            Import
          </LoadingButton>
        </div>
        {result && <Summary result={result.summary} preview={result.preview} />}
      </SettingBlock>
      <div className="flex items-start gap-2.5 px-4 py-3 text-xs text-muted-foreground">
        <LuInfo className="mt-0.5 size-3.5 shrink-0" />
        <p className="text-pretty">
          Imports metadata only: names, tags, notes, proxies and fingerprint settings. Cookies, history and other
          browsing data are not included — export cookies in the old browser and import them per profile.
        </p>
      </div>
    </SettingsCard>
  );
}
