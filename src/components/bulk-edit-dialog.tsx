import * as React from "react";
import { LoadingButton } from "@/components/loading-button";
import { SelectField, SiteSelect } from "@/components/profile-fields";
import { Button } from "@/components/ui/button";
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
import { Textarea } from "@/components/ui/textarea";
import { useTranslation } from "@/i18n";
import { parseTags, WEBRTC_MODES } from "@/lib/profile-meta";
import { cn } from "@/lib/utils";
import type { Folder, Profile, Proxy, Status } from "@/types";

type Field =
  | "status"
  | "folder"
  | "tagsAdd"
  | "tagsRemove"
  | "note"
  | "site"
  | "proxy"
  | "homepage"
  | "webrtc"
  | "cookies";

function Row({
  field,
  label,
  enabled,
  onToggle,
  children,
}: {
  field: Field;
  label: string;
  enabled: boolean;
  onToggle: (field: Field, on: boolean) => void;
  children: React.ReactNode;
}) {
  const id = `bulk-edit-${field}`;
  return (
    <div className="flex items-start gap-3 py-1.5" data-slot="bulk-edit-row" data-field={field}>
      <Checkbox
        id={id}
        checked={enabled}
        onCheckedChange={(checked) => onToggle(field, checked === true)}
        className="mt-0.5"
      />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <label
          htmlFor={id}
          className={cn("cursor-pointer text-sm", enabled ? "text-foreground" : "text-muted-foreground")}
        >
          {label}
        </label>
        {enabled && children}
      </div>
    </div>
  );
}

function OnOff({ value, onChange }: { value: boolean; onChange: (value: boolean) => void }) {
  return (
    <SelectField
      value={value ? "on" : "off"}
      onChange={(next) => onChange(next === "on")}
      options={[
        { value: "on", label: "On" },
        { value: "off", label: "Off" },
      ]}
    />
  );
}

/** Edits the same fields on many profiles; only ticked fields change. */
export function BulkEditDialog({
  isOpen,
  onClose,
  profiles,
  statuses,
  folders,
  proxies,
  onApply,
}: {
  isOpen: boolean;
  onClose: () => void;
  profiles: Profile[];
  statuses: Status[];
  folders: Folder[];
  proxies: Proxy[];
  onApply: (updates: Array<{ profile: Profile; patch: Partial<Profile> }>) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [fields, setFields] = React.useState<Set<Field>>(new Set());
  const [statusId, setStatusId] = React.useState("");
  const [folderId, setFolderId] = React.useState("");
  const [tagsAdd, setTagsAdd] = React.useState("");
  const [tagsRemove, setTagsRemove] = React.useState("");
  const [note, setNote] = React.useState("");
  const [site, setSite] = React.useState("none");
  const [proxyId, setProxyId] = React.useState("");
  const [homepage, setHomepage] = React.useState("");
  const [webrtc, setWebrtc] = React.useState("auto");
  const [cookies, setCookies] = React.useState(true);
  const [isSaving, setIsSaving] = React.useState(false);

  React.useEffect(() => {
    if (isOpen) setFields(new Set());
  }, [isOpen]);

  const has = (field: Field) => fields.has(field);
  const toggle = (field: Field, on: boolean) =>
    setFields((prev) => {
      const next = new Set(prev);
      if (on) next.add(field);
      else next.delete(field);
      return next;
    });

  const apply = async () => {
    setIsSaving(true);
    try {
      await onApply(
        profiles.map((profile) => {
          const patch: Partial<Profile> = {};
          if (has("status")) patch.statusId = statusId;
          if (has("folder")) patch.folderId = folderId;
          if (has("tagsAdd") || has("tagsRemove")) {
            const add = has("tagsAdd") ? parseTags(tagsAdd) : [];
            const remove = has("tagsRemove") ? parseTags(tagsRemove) : [];
            const tags = Array.from(new Set([...parseTags(profile.tags), ...add])).filter(
              (tag) => !remove.includes(tag),
            );
            patch.tags = tags.join(",");
          }
          if (has("note")) patch.notes = note;
          if (has("site")) patch.mainWebsite = site;
          if (has("proxy")) patch.proxyId = proxyId;
          if (has("homepage")) patch.homepage = homepage;
          if (has("webrtc")) patch.webrtc = webrtc;
          if (has("cookies")) patch.persistCookies = cookies;
          return { profile, patch };
        }),
      );
      onClose();
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <Dialog open={isOpen} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="flex max-h-[85vh] max-w-lg flex-col" data-slot="bulk-edit-dialog">
        <DialogHeader>
          <DialogTitle>{t("bulkEdit.title")}</DialogTitle>
          <DialogDescription>
            {`Change ${profiles.length} ${profiles.length === 1 ? "profile" : "profiles"}. Only ticked fields change.`}
          </DialogDescription>
        </DialogHeader>
        <div className="-mx-1 min-h-0 flex-1 divide-y divide-border/50 overflow-y-auto px-1">
          <Row field="status" label={t("profileStatuses.column")} enabled={has("status")} onToggle={toggle}>
            <SelectField
              value={statusId}
              onChange={setStatusId}
              options={[{ value: "", label: t("profileStatuses.none") }, ...statuses.map((s) => ({ value: s.id, label: s.name }))]}
            />
          </Row>
          <Row field="folder" label="Folder" enabled={has("folder")} onToggle={toggle}>
            <SelectField
              value={folderId}
              onChange={setFolderId}
              options={[{ value: "", label: t("groups.noGroup") }, ...folders.map((f) => ({ value: f.id, label: f.name }))]}
            />
          </Row>
          <Row field="tagsAdd" label={t("bulkEdit.tagsAdd")} enabled={has("tagsAdd")} onToggle={toggle}>
            <Input variant="soft" value={tagsAdd} onChange={(e) => setTagsAdd(e.target.value)} placeholder={t("bulkEdit.tagsPlaceholder")} />
          </Row>
          <Row field="tagsRemove" label={t("bulkEdit.tagsRemove")} enabled={has("tagsRemove")} onToggle={toggle}>
            <Input variant="soft" value={tagsRemove} onChange={(e) => setTagsRemove(e.target.value)} placeholder={t("bulkEdit.tagsPlaceholder")} />
          </Row>
          <Row field="note" label={t("profileTable.noteHeader")} enabled={has("note")} onToggle={toggle}>
            <Textarea variant="soft" value={note} onChange={(e) => setNote(e.target.value)} placeholder={t("bulkEdit.notePlaceholder")} rows={2} />
          </Row>
          <Row field="site" label="Main website" enabled={has("site")} onToggle={toggle}>
            <SiteSelect value={site} onChange={setSite} allowOther={false} />
          </Row>
          <Row field="proxy" label={t("profiles.table.proxy")} enabled={has("proxy")} onToggle={toggle}>
            <SelectField
              value={proxyId}
              onChange={setProxyId}
              options={[{ value: "", label: t("createProfile.proxy.noProxy") }, ...proxies.map((p) => ({ value: p.id, label: p.name }))]}
            />
          </Row>
          <Row field="homepage" label="Homepage" enabled={has("homepage")} onToggle={toggle}>
            <Input
              variant="soft"
              value={homepage}
              onChange={(e) => setHomepage(e.target.value)}
              placeholder="https://"
              className="font-mono text-xs md:text-xs"
            />
          </Row>
          <Row field="webrtc" label={t("fingerprint.webrtcModeLabel")} enabled={has("webrtc")} onToggle={toggle}>
            <SelectField value={webrtc} onChange={setWebrtc} options={WEBRTC_MODES} />
          </Row>
          <Row field="cookies" label="Keep cookies between launches" enabled={has("cookies")} onToggle={toggle}>
            <OnOff value={cookies} onChange={setCookies} />
          </Row>
        </div>
        <DialogFooter>
          <Button variant="ghost" onClick={onClose} disabled={isSaving}>
            {t("common.buttons.cancel")}
          </Button>
          <LoadingButton isLoading={isSaving} disabled={fields.size === 0} onClick={() => void apply()}>
            {`Apply to ${profiles.length}`}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
