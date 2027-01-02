import type * as React from "react";
import { LuCookie, LuCopy, LuDatabase, LuDownload, LuGlobe, LuLoaderCircle } from "react-icons/lu";
import { EngineIcon } from "@/components/icons/engine-icon";
import { LoadingButton } from "@/components/loading-button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { RippleButton } from "@/components/ui/ripple";
import { engineLabel, formatBytes, platformLabel } from "@/lib/profile-meta";
import { cn } from "@/lib/utils";
import type { LinkSummary } from "@/types";

interface LinkImportDialogProps {
  isOpen: boolean;
  url: string | null;
  preview: LinkSummary | null;
  loading: boolean;
  accepting: boolean;
  error: string | null;
  onClose: () => void;
  onAccept: () => void | Promise<void>;
}

function Row({ icon, label, children }: { icon: React.ReactNode; label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-start gap-2.5 py-1.5">
      <span className="mt-0.5 text-muted-foreground">{icon}</span>
      <span className="w-24 shrink-0 text-muted-foreground">{label}</span>
      <span className="min-w-0 flex-1 break-words text-foreground">{children}</span>
    </div>
  );
}

/** Confirmation for an inbound antysnake://import link. Never imports by itself. */
export function LinkImportDialog({
  isOpen,
  url,
  preview,
  loading,
  accepting,
  error,
  onClose,
  onAccept,
}: LinkImportDialogProps) {
  const busy = loading || accepting;
  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && !accepting && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Open profile in AntySnake?</DialogTitle>
          <DialogDescription>
            {loading
              ? "Downloading and checking the bundle…"
              : error
                ? "The link could not be opened."
                : "Nothing is imported until you accept. The full link is checked again on accept."}
          </DialogDescription>
        </DialogHeader>

        {loading && (
          <div className="flex items-center justify-center gap-2 py-8 text-sm text-muted-foreground">
            <LuLoaderCircle className="size-4 animate-spin" />
            Reading link…
          </div>
        )}

        {error && !loading && (
          <p className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2.5 text-sm text-destructive">
            {error}
          </p>
        )}

        {preview && !loading && (
          <div className="rounded-xl bg-foreground/[0.04] px-3 py-2 text-sm">
            <div className="flex items-center gap-2.5 border-b border-border/60 pb-2.5">
              <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-foreground/8">
                <EngineIcon engine={preview.engine} className="size-4" />
              </span>
              <span className="min-w-0">
                <span className="block truncate font-medium">{preview.name}</span>
                <span className="block truncate text-xs text-muted-foreground">
                  {engineLabel(preview.engine)} · {platformLabel(preview.platform)}
                </span>
              </span>
            </div>
            <div className="divide-y divide-border/50">
              <Row icon={<LuGlobe className="size-4" />} label="Proxy">
                {preview.proxyCount === 0
                  ? "Direct (no proxy)"
                  : `${preview.proxyCount} prox${preview.proxyCount === 1 ? "y" : "ies"}${preview.proxyHosts.length ? ` · ${preview.proxyHosts.join(", ")}` : ""}`}
              </Row>
              <Row icon={<LuCookie className="size-4" />} label="Cookies">
                {preview.cookieCount === 0 ? "None" : `${preview.cookieCount} cookie${preview.cookieCount === 1 ? "" : "s"}`}
              </Row>
              <Row icon={<LuDatabase className="size-4" />} label="localStorage">
                {preview.storageCount === 0 ? "None" : `${preview.storageCount} entr${preview.storageCount === 1 ? "y" : "ies"}`}
              </Row>
              <Row icon={<LuCopy className="size-4" />} label="Source">
                <span className="font-mono text-xs break-all">{preview.sourceHost}</span>
              </Row>
              {preview.source === "remote" && (
                <Row icon={<LuDownload className="size-4" />} label="Download">
                  {preview.downloadBytes ? formatBytes(preview.downloadBytes) : "unknown size"}
                  {preview.filename && <span className="text-muted-foreground"> · {preview.filename}</span>}
                </Row>
              )}
            </div>
            {preview.name && (
              <p className={cn("pt-2 text-xs text-muted-foreground", busy && "opacity-60")}>
                A profile with this name already? The new one is suffixed, never overwritten.
              </p>
            )}
          </div>
        )}

        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={accepting}>
            Cancel
          </RippleButton>
          <LoadingButton onClick={() => void onAccept()} isLoading={accepting} disabled={!preview || !!error || loading}>
            Accept &amp; import
          </LoadingButton>
        </DialogFooter>
        <p className="sr-only">{url}</p>
      </DialogContent>
    </Dialog>
  );
}
