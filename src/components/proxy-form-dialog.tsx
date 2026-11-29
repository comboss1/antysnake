import * as React from "react";
import { LoadingButton } from "@/components/loading-button";
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { RippleButton } from "@/components/ui/ripple";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useTranslation } from "@/i18n";
import type { Proxy } from "@/types";

type Form = { name: string; type: Proxy["type"]; host: string; port: number; login: string; password: string; changeUrl: string };

const EMPTY: Form = { name: "", type: "http", host: "", port: 8080, login: "", password: "", changeUrl: "" };

/**
 * `host:port:user:pass`, `user:pass@host:port` or a URL with a scheme, as
 * proxy sellers hand them out. Pasting one fills every field.
 */
function parseProxyString(text: string): Partial<Form> | null {
  const raw = text.trim();
  if (!raw) return null;
  let type: Proxy["type"] | undefined;
  let rest = raw;
  const scheme = /^(https?|socks5h?|socks4):\/\//i.exec(raw);
  if (scheme) {
    const s = scheme[1].toLowerCase();
    type = s.startsWith("socks5") ? "socks5" : s === "socks4" ? "socks4" : "http";
    rest = raw.slice(scheme[0].length);
  }
  let login = "";
  let password = "";
  let hostPort = rest;
  if (rest.includes("@")) {
    const [auth, hp] = rest.split("@");
    [login, password = ""] = auth.split(":");
    hostPort = hp;
  }
  const parts = hostPort.split(":");
  if (parts.length < 2) return null;
  const port = Number(parts[1]);
  if (!Number.isFinite(port) || port <= 0) return null;
  if (!rest.includes("@") && parts.length >= 4) {
    login = parts[2];
    password = parts.slice(3).join(":");
  }
  return { host: parts[0], port, login, password, ...(type ? { type } : {}) };
}

export function ProxyFormDialog({
  isOpen,
  onClose,
  editingProxy,
  onSubmit,
}: {
  isOpen: boolean;
  onClose: () => void;
  editingProxy: Proxy | null;
  onSubmit: (data: Partial<Proxy>, id?: string) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const [form, setForm] = React.useState<Form>(EMPTY);
  const [isSubmitting, setIsSubmitting] = React.useState(false);

  React.useEffect(() => {
    if (!isOpen) return;
    setForm(
      editingProxy
        ? {
            name: editingProxy.name,
            type: editingProxy.type,
            host: editingProxy.host,
            port: editingProxy.port,
            login: editingProxy.login,
            password: editingProxy.password ?? "",
            changeUrl: editingProxy.changeUrl ?? "",
          }
        : EMPTY,
    );
  }, [isOpen, editingProxy]);

  const handlePaste = (event: React.ClipboardEvent<HTMLInputElement>) => {
    const parsed = parseProxyString(event.clipboardData.getData("text"));
    if (!parsed) return;
    event.preventDefault();
    setForm((f) => ({ ...f, ...parsed, name: f.name || `${parsed.host}:${parsed.port}` }));
  };

  const isFormValid = form.name.trim() && form.host.trim() && form.port > 0 && form.port < 65536;
  const handleSubmit = async () => {
    if (!isFormValid) return;
    setIsSubmitting(true);
    try {
      const data: Partial<Proxy> = {
        name: form.name.trim(),
        type: form.type,
        host: form.host.trim(),
        port: form.port,
        login: form.login.trim(),
        changeUrl: form.changeUrl.trim(),
        ...(form.password ? { password: form.password } : {}),
      };
      if (await onSubmit(data, editingProxy?.id)) onClose();
    } finally {
      setIsSubmitting(false);
    }
  };
  const plaintext = form.type === "http" && form.login.length > 0;

  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && !isSubmitting && onClose()}>
      <DialogContent className="max-w-md" data-slot="proxy-form-dialog">
        <DialogHeader>
          <DialogTitle>{editingProxy ? t("proxies.edit") : t("proxies.add")}</DialogTitle>
        </DialogHeader>

        <div className="@container grid gap-4 py-4">
          <div className="grid gap-2">
            <Label htmlFor="proxy-name">{t("proxies.form.name")}</Label>
            <Input
              id="proxy-name"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              onPaste={handlePaste}
              placeholder={t("proxies.form.namePlaceholder")}
              disabled={isSubmitting}
            />
          </div>

          <div className="grid gap-2">
            <Label htmlFor="proxy-type">{t("proxies.form.type")}</Label>
            <Select
              value={form.type}
              onValueChange={(value) => setForm({ ...form, type: value as Proxy["type"] })}
              disabled={isSubmitting}
            >
              <SelectTrigger id="proxy-type" className="w-full">
                <SelectValue placeholder={t("proxies.form.selectType")} />
              </SelectTrigger>
              <SelectContent>
                <SelectGroup>
                  <SelectLabel>Proxies</SelectLabel>
                  <SelectItem value="http">HTTP</SelectItem>
                  <SelectItem value="socks5">SOCKS5</SelectItem>
                  <SelectItem value="socks4">SOCKS4</SelectItem>
                </SelectGroup>
              </SelectContent>
            </Select>
            <p className="text-xs text-muted-foreground">
              Paste <span className="font-mono">host:port:user:pass</span> into any field to fill them all.
            </p>
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div className="grid gap-2">
              <Label htmlFor="proxy-host">{t("proxies.form.host")}</Label>
              <Input
                id="proxy-host"
                value={form.host}
                onChange={(e) => setForm({ ...form, host: e.target.value })}
                onPaste={handlePaste}
                placeholder={t("proxies.form.hostPlaceholder")}
                disabled={isSubmitting}
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="proxy-port">{t("proxies.form.port")}</Label>
              <Input
                id="proxy-port"
                type="number"
                value={form.port}
                onChange={(e) => setForm({ ...form, port: Number.parseInt(e.target.value, 10) || 0 })}
                onPaste={handlePaste}
                placeholder={t("proxies.form.portPlaceholder")}
                min="1"
                max="65535"
                disabled={isSubmitting}
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 @sm:grid-cols-2">
            <div className="grid gap-2">
              <Label htmlFor="proxy-username">{t("proxies.form.username")}</Label>
              <Input
                id="proxy-username"
                value={form.login}
                onChange={(e) => setForm({ ...form, login: e.target.value })}
                placeholder={t("proxies.form.usernamePlaceholder")}
                disabled={isSubmitting}
              />
            </div>
            <div className="grid gap-2">
              <Label htmlFor="proxy-password">{t("proxies.form.password")}</Label>
              <Input
                id="proxy-password"
                type="password"
                value={form.password}
                onChange={(e) => setForm({ ...form, password: e.target.value })}
                placeholder={editingProxy ? "Unchanged" : t("proxies.form.passwordPlaceholder")}
                disabled={isSubmitting}
              />
            </div>
          </div>

          <div className="grid gap-2">
            <Label htmlFor="proxy-change-url">Change-IP URL (optional)</Label>
            <Input
              id="proxy-change-url"
              value={form.changeUrl}
              onChange={(e) => setForm({ ...form, changeUrl: e.target.value })}
              placeholder="https://provider.example/rotate?token=…"
              disabled={isSubmitting}
            />
            <p className="text-xs text-muted-foreground">
              The provider link that returns a new exit IP for this proxy. Enables the re-pin button and the watchdog's proxy re-pin.
            </p>
          </div>

          {plaintext && (
            <div role="note" className="space-y-1 rounded-lg bg-warning/10 p-3">
              <p className="text-sm font-medium text-warning-text">{t("proxies.form.credentialsInClearHeading")}</p>
              <p className="text-xs text-muted-foreground">{t("proxies.form.credentialsInClearBody")}</p>
            </div>
          )}
        </div>

        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={isSubmitting}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton isLoading={isSubmitting} onClick={() => void handleSubmit()} disabled={!isFormValid}>
            {editingProxy ? t("proxies.edit") : t("proxies.add")}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
