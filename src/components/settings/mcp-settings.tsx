import * as React from "react";
import { LuCopy, LuRefreshCw } from "react-icons/lu";
import { SettingRow } from "@/components/settings/settings-primitives";
import { AnimatedSwitch } from "@/components/ui/animated-switch";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { McpStatus } from "@/types";

async function copy(text: string, what: string) {
  try {
    await navigator.clipboard.writeText(text);
    showSuccessToast(`${what} copied`);
  } catch (error) {
    showErrorToast("Copy failed", { description: errorText(error) });
  }
}

/** Local MCP endpoint settings. Off by default; token stays masked until revealed. */
export function McpSettings() {
  const [status, setStatus] = React.useState<McpStatus | null>(null);
  const [port, setPort] = React.useState("");
  const [reveal, setReveal] = React.useState(false);
  const [busy, setBusy] = React.useState(false);

  const refresh = React.useCallback(() => {
    api.mcpStatus().then((s) => { setStatus(s); setPort(String(s.port)); }, () => setStatus(null));
  }, []);
  React.useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, 2000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const setEnabled = async (enabled: boolean) => {
    setBusy(true);
    try {
      await api.setSetting("mcp_enabled", enabled);
    } catch (error) {
      showErrorToast("Could not change MCP state", { description: errorText(error) });
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const savePort = async () => {
    const value = Number(port);
    if (!Number.isInteger(value) || value < 1024 || value > 65535) {
      showErrorToast("Port must be 1024-65535");
      setPort(String(status?.port ?? 28772));
      return;
    }
    if (value === status?.port) return;
    setBusy(true);
    try {
      await api.setSetting("mcp_port", value);
    } catch (error) {
      showErrorToast("Could not change MCP port", { description: errorText(error) });
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const regenerate = async () => {
    setBusy(true);
    try {
      await api.regenerateMcpToken();
      showSuccessToast("MCP token regenerated");
    } catch (error) {
      showErrorToast("Could not regenerate token", { description: errorText(error) });
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const token = status?.token ?? "";
  const endpoint = status?.endpoint ?? "";
  const config = JSON.stringify({ mcpServers: { antysnake: { url: endpoint, headers: { Authorization: `Bearer ${token}` } } } }, null, 2);
  const state = !status ? "unavailable" : status.running ? `listening · ${endpoint}` : status.enabled ? `not listening · ${status.lastError || "starting…"}` : "off";

  return (
    <>
      <SettingRow label="MCP server" description={`Local JSON-RPC control surface · ${state}`} htmlFor="mcp-enabled" slot="mcp-enabled">
        <AnimatedSwitch id="mcp-enabled" checked={status?.enabled ?? false} disabled={busy || !status} onCheckedChange={(on) => void setEnabled(on)} />
      </SettingRow>
      <SettingRow label="Port" description="Loopback only; the listener restarts when changed." htmlFor="mcp-port">
        <Input
          id="mcp-port"
          className="w-28 font-mono"
          inputMode="numeric"
          value={port}
          disabled={busy || !status}
          onChange={(event) => setPort(event.target.value.replace(/\D/g, "").slice(0, 5))}
          onBlur={() => void savePort()}
          onKeyDown={(event) => { if (event.key === "Enter") void savePort(); }}
        />
      </SettingRow>
      <SettingRow label="Bearer token" description="Required on every POST. Never logged." slot="mcp-token">
        <div className="flex w-full flex-wrap items-center gap-2">
          <code className="min-w-0 flex-1 truncate rounded-md bg-foreground/5 px-2 py-1 font-mono text-xs">
            {reveal ? token : token ? `${token.slice(0, 8)}${"•".repeat(20)}` : "—"}
          </code>
          <Button variant="subtle" size="sm" onClick={() => setReveal((v) => !v)} disabled={!token}>{reveal ? "Hide" : "Reveal"}</Button>
          <Button variant="subtle" size="sm" onClick={() => void copy(token, "Token")} disabled={!token}><LuCopy className="size-3.5" /> Copy</Button>
          <Button variant="subtle" size="sm" onClick={() => void regenerate()} disabled={busy}><LuRefreshCw className="size-3.5" /> New</Button>
        </div>
      </SettingRow>
      <SettingRow label="Client config" description="Paste into an MCP client that supports streamable HTTP." slot="mcp-config">
        <Button variant="soft" size="sm" onClick={() => void copy(config, "Client config")} disabled={!token}>
          <LuCopy className="size-3.5" /> Copy JSON
        </Button>
      </SettingRow>
      {status?.lastError && (
        <p className="px-4 pb-3 text-xs text-destructive-text">{status.lastError}</p>
      )}
    </>
  );
}
