import * as React from "react";
import { LoadingButton } from "@/components/loading-button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RippleButton } from "@/components/ui/ripple";
import { Textarea } from "@/components/ui/textarea";
import type { RdpServer } from "@/types";

export type RdpData = Partial<RdpServer> & { password?: string };
export type RdpSubmit = (data: RdpData, id?: string) => Promise<boolean>;

type Form = {
  name: string;
  host: string;
  port: number;
  username: string;
  password: string;
  clearPassword: boolean;
  tags: string;
  notes: string;
};

const DEFAULT_PORT = 3389;
const EMPTY: Form = {
  name: "",
  host: "",
  port: DEFAULT_PORT,
  username: "",
  password: "",
  clearPassword: false,
  tags: "",
  notes: "",
};

/**
 * `host:port`, `user@host:port` or `user:pass@host:port`, as RDP sellers
 * hand them out. Pasting one into the host field fills every part of it.
 */
function parseRdpString(text: string): Partial<Form> | null {
  const raw = text.trim().replace(/^rdp:\/\//i, "");
  if (!raw || /\s/.test(raw)) return null;
  let username: string | undefined;
  let password: string | undefined;
  let hostPort = raw;
  const at = raw.lastIndexOf("@");
  if (at > 0) {
    const auth = raw.slice(0, at);
    hostPort = raw.slice(at + 1);
    const colon = auth.indexOf(":");
    username = colon >= 0 ? auth.slice(0, colon) : auth;
    password = colon >= 0 ? auth.slice(colon + 1) : undefined;
  }
  const parts = hostPort.split(":");
  if (parts.length !== 2 || !parts[0]) return null;
  const port = Number(parts[1]);
  if (!Number.isInteger(port) || port <= 0 || port > 65535) return null;
  return {
    host: parts[0],
    port,
    ...(username !== undefined ? { username } : {}),
    ...(password !== undefined ? { password, clearPassword: false } : {}),
  };
}

export function RdpFormDialog({
  isOpen,
  onClose,
  editingServer,
  onSubmit,
}: {
  isOpen: boolean;
  onClose: () => void;
  editingServer: RdpServer | null;
  onSubmit: RdpSubmit;
}) {
  const [form, setForm] = React.useState<Form>(EMPTY);
  const [isSubmitting, setIsSubmitting] = React.useState(false);

  React.useEffect(() => {
    if (!isOpen) return;
    setForm(
      editingServer
        ? {
            name: editingServer.name,
            host: editingServer.host,
            port: editingServer.port || DEFAULT_PORT,
            username: editingServer.username,
            password: "",
            clearPassword: false,
            tags: editingServer.tags,
            notes: editingServer.notes,
          }
        : EMPTY,
    );
  }, [isOpen, editingServer]);

  const handleHostPaste = (event: React.ClipboardEvent<HTMLInputElement>) => {
    const parsed = parseRdpString(event.clipboardData.getData("text"));
    if (!parsed) return;
    event.preventDefault();
    setForm((f) => ({ ...f, ...parsed, name: f.name || `${parsed.host}` }));
  };

  const hasStoredPassword = Boolean(editingServer?.hasPassword);
  const isFormValid = form.name.trim() && form.host.trim() && form.port > 0 && form.port < 65536;

  const handleSubmit = async () => {
    if (!isFormValid) return;
    setIsSubmitting(true);
    try {
      const data: RdpData = {
        name: form.name.trim(),
        host: form.host.trim(),
        port: form.port,
        username: form.username.trim(),
        tags: form.tags
          .split(",")
          .map((tag) => tag.trim())
          .filter(Boolean)
          .join(","),
        notes: form.notes.trim(),
      };
      // Write-only: an empty field keeps the stored password; clearing is explicit.
      if (form.clearPassword) {
        data.password = "";
        data.hasPassword = false;
      } else if (form.password) {
        data.password = form.password;
      }
      if (await onSubmit(data, editingServer?.id)) onClose();
    } finally {
      setIsSubmitting(false);
    }
  };

  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && !isSubmitting && onClose()}>
      <DialogContent className="max-w-md" data-slot="rdp-form-dialog">
        <DialogHeader>
          <DialogTitle>{editingServer ? "Edit RDP server" : "New RDP server"}</DialogTitle>
          <DialogDescription>
            Paste <span className="font-mono">user:pass@host:port</span> into Host to fill it all.
          </DialogDescription>
        </DialogHeader>

        <div className="@container grid gap-4 py-4">
          <div className="grid gap-2">
            <Label htmlFor="rdp-name">Name</Label>
            <Input
              id="rdp-name"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              placeholder="e.g. NY workstation"
              disabled={isSubmitting}
              autoFocus
            />
          </div>

          <div className="grid grid-cols-[1fr_7rem] gap-4">
            <div className="grid gap-2">
              <Label htmlFor="rdp-host">Host</Label>
              <Input
                id="rdp-host"
                value={form.host}
                onChange={(e) => setForm({ ...form, host: e.target.value })}
                onPaste={handleHostPaste}
                placeholder="203.0.113.10 or host.example.com"
                className="font-mono"
                disabled={isSubmitting}
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="rdp-port">Port</Label>
              <Input
                id="rdp-port"
                type="number"
                value={form.port}
                onChange={(e) => setForm({ ...form, port: Number.parseInt(e.target.value, 10) || 0 })}
                placeholder={String(DEFAULT_PORT)}
                min="1"
                max="65535"
                disabled={isSubmitting}
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 @sm:grid-cols-2">
            <div className="grid gap-2">
              <Label htmlFor="rdp-username">Username</Label>
              <Input
                id="rdp-username"
                value={form.username}
                onChange={(e) => setForm({ ...form, username: e.target.value })}
                placeholder="Administrator"
                autoComplete="off"
                disabled={isSubmitting}
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="rdp-password">Password</Label>
              <Input
                id="rdp-password"
                type="password"
                value={form.password}
                onChange={(e) => setForm({ ...form, password: e.target.value, clearPassword: false })}
                placeholder={
                  form.clearPassword ? "Will be cleared" : hasStoredPassword ? "unchanged" : "Optional"
                }
                autoComplete="new-password"
                disabled={isSubmitting || form.clearPassword}
              />
            </div>
          </div>

          {hasStoredPassword && (
            <div className="-mt-1 flex items-center gap-2">
              <Checkbox
                id="rdp-clear-password"
                data-slot="rdp-clear-password"
                checked={form.clearPassword}
                onCheckedChange={(checked) =>
                  setForm({ ...form, clearPassword: checked === true, password: "" })
                }
                disabled={isSubmitting}
              />
              <Label htmlFor="rdp-clear-password" className="text-xs font-normal text-muted-foreground">
                Clear the saved password
              </Label>
            </div>
          )}

          <div className="grid gap-2">
            <Label htmlFor="rdp-tags">Tags</Label>
            <Input
              id="rdp-tags"
              value={form.tags}
              onChange={(e) => setForm({ ...form, tags: e.target.value })}
              placeholder="Comma separated"
              disabled={isSubmitting}
            />
          </div>

          <div className="grid gap-2">
            <Label htmlFor="rdp-notes">Notes</Label>
            <Textarea
              id="rdp-notes"
              value={form.notes}
              onChange={(e) => setForm({ ...form, notes: e.target.value })}
              placeholder="Anything worth remembering"
              className="min-h-[64px] resize-none"
              disabled={isSubmitting}
            />
          </div>
        </div>

        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isSubmitting}>
            Cancel
          </RippleButton>
          <LoadingButton isLoading={isSubmitting} onClick={() => void handleSubmit()} disabled={!isFormValid}>
            {editingServer ? "Save" : "Add server"}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
