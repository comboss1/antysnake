import * as React from "react";
import { LuCheck, LuPencil, LuPlus, LuTrash2, LuZap } from "react-icons/lu";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast } from "@/lib/toast-utils";
import { cn } from "@/lib/utils";
import type { QuickPreset, Settings } from "@/types";

/**
 * Presets used by the header Quick button. The selected preset is the only
 * one quick-create reads; a new preset copies it so edits start from a base.
 */
export function QuickPresets({ settings, onChanged }: { settings: Settings | null; onChanged: () => void }) {
  const presets = settings?.quick_presets ?? [];
  const selected = settings?.quick_preset_id ?? "";
  const [renaming, setRenaming] = React.useState<string | null>(null);
  const [draft, setDraft] = React.useState("");
  const [busy, setBusy] = React.useState(false);
  const cancelRename = React.useRef(false);

  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await action();
      onChanged();
    } catch (e) {
      showErrorToast(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const startRename = (preset: QuickPreset) => {
    cancelRename.current = false;
    setRenaming(preset.id);
    setDraft(preset.name);
  };

  const commitRename = () => {
    if (!renaming) return;
    const name = draft.trim();
    if (!name) return;
    void run(async () => {
      await api.renameQuickPreset(renaming, name);
      setRenaming(null);
    });
  };

  return (
    <div className="divide-y divide-border/60">
      {presets.map((preset) => {
        const active = preset.id === selected;
        return (
          <div key={preset.id} className="flex min-h-14 items-center gap-3 px-4 py-2.5">
            <input
              type="radio"
              name="quick-preset"
              className="size-4 shrink-0 accent-primary"
              checked={active}
              disabled={busy}
              aria-label={`Use quick preset ${preset.name}`}
              onChange={() => void run(() => api.selectQuickPreset(preset.id))}
            />
            <span className={cn("grid size-8 shrink-0 place-items-center rounded-lg", active ? "bg-primary/15 text-primary" : "bg-foreground/8 text-muted-foreground")}>
              <LuZap className="size-4" />
            </span>
            <div className="min-w-0 flex-1">
              {renaming === preset.id ? (
                <Input
                  autoFocus
                  value={draft}
                  maxLength={60}
                  className="h-8 max-w-64"
                  aria-label="Quick preset name"
                  onChange={(e) => setDraft(e.target.value)}
                  onBlur={() => {
                    if (cancelRename.current) { cancelRename.current = false; return; }
                    commitRename();
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitRename();
                    if (e.key === "Escape") { cancelRename.current = true; setRenaming(null); }
                  }}
                />
              ) : (
                <button type="button" className="block max-w-full truncate text-left text-sm font-medium" onClick={() => startRename(preset)}>
                  {preset.name}
                </button>
              )}
              <span className="text-xs text-muted-foreground">
                {Object.keys(preset.fields ?? {}).length} saved field{Object.keys(preset.fields ?? {}).length === 1 ? "" : "s"}
                {active && <span className="text-primary"> · selected</span>}
              </span>
            </div>
            <Button
              size="icon"
              variant="subtle"
              className="size-8"
              aria-label={`Rename ${preset.name}`}
              disabled={busy}
              onClick={() => startRename(preset)}
            >
              {active ? <LuCheck className="size-3.5" /> : <LuPencil className="size-3.5" />}
            </Button>
            <Button
              size="icon"
              variant="subtle"
              className="size-8 hover:bg-destructive/10 hover:text-destructive-text"
              aria-label={`Delete ${preset.name}`}
              disabled={busy || presets.length <= 1}
              title={presets.length <= 1 ? "The last preset cannot be deleted" : undefined}
              onClick={() => void run(() => api.deleteQuickPreset(preset.id))}
            >
              <LuTrash2 className="size-3.5" />
            </Button>
          </div>
        );
      })}
      <div className="px-4 py-2.5">
        <Button
          size="sm"
          variant="soft"
          disabled={busy || !selected}
          onClick={() => void run(() => api.createQuickPreset(selected))}
        >
          <LuPlus className="size-3.5" />
          New preset
        </Button>
      </div>
    </div>
  );
}
