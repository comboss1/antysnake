import * as React from "react";
import { LuBookmark, LuHouse, LuPencil, LuPlus, LuPuzzle, LuTrash2 } from "react-icons/lu";
import {
  DataTableActionBar,
  DataTableActionBarAction,
  DataTableActionBarSelection,
} from "@/components/data-table-action-bar";
import { DeleteConfirmationDialog } from "@/components/delete-confirmation-dialog";
import { EntityEmptyState } from "@/components/entity-empty-state";
import { KindLabel, PageAction, RowAction, RowActions, TickingCount } from "@/components/entity-page";
import { LoadingButton } from "@/components/loading-button";
import { ManagedDataTable } from "@/components/managed-data-table";
import { OTHER_SITE, SiteSelect, sitePickerValue } from "@/components/profile-fields";
import { SubPage } from "@/components/sub-page";
import {
  AnimatedTabs,
  AnimatedTabsContent,
  AnimatedTabsList,
  AnimatedTabsTrigger,
} from "@/components/ui/animated-tabs";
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
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { errorText, hostOf, isCatalogSite, MAIN_WEBSITES, mainWebsiteLabel } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import type { LibKind, LibraryItem } from "@/types";

const KINDS: Array<{
  kind: LibKind;
  label: string;
  single: string;
  icon: typeof LuBookmark;
  body: string;
  urlHint: string;
}> = [
  {
    kind: "bookmarks",
    label: "Bookmarks",
    single: "bookmark",
    icon: LuBookmark,
    body: "Bookmarks are added to every profile whose main website matches.",
    urlHint: "https://",
  },
  {
    kind: "homepages",
    label: "Homepages",
    single: "homepage",
    icon: LuHouse,
    body: "Homepages open as tabs when a matching profile launches.",
    urlHint: "https://",
  },
  {
    kind: "extensions",
    label: "Extensions",
    single: "extension",
    icon: LuPuzzle,
    body: "Extensions install into matching profiles from a store link or an .xpi file.",
    urlHint: "https://addons.mozilla.org/…",
  },
];

function LibraryItemDialog({
  kind,
  item,
  open,
  onClose,
  onSubmit,
}: {
  kind: LibKind;
  item: LibraryItem | null;
  open: boolean;
  onClose: () => void;
  onSubmit: (data: Partial<LibraryItem>) => Promise<boolean>;
}) {
  const { t } = useTranslation();
  const meta = KINDS.find((k) => k.kind === kind)!;
  const [name, setName] = React.useState("");
  const [url, setUrl] = React.useState("");
  const [site, setSite] = React.useState("all");
  const [otherSite, setOtherSite] = React.useState("");
  const [saving, setSaving] = React.useState(false);
  React.useEffect(() => {
    if (!open) return;
    setName(item?.name ?? "");
    setUrl(item?.url ?? "");
    const current = item?.mainWebsite ?? "all";
    setSite(isCatalogSite(current) ? current : OTHER_SITE);
    setOtherSite(isCatalogSite(current) ? "" : current);
  }, [open, item]);
  const resolvedSite = site === OTHER_SITE ? hostOf(otherSite) : site;
  const valid = name.trim() && url.trim() && resolvedSite;
  const submit = async () => {
    if (!valid) return;
    setSaving(true);
    try {
      if (await onSubmit({ name: name.trim(), url: url.trim(), mainWebsite: resolvedSite })) onClose();
    } finally {
      setSaving(false);
    }
  };
  return (
    <Dialog open={open} onOpenChange={(next) => !next && !saving && onClose()}>
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>{item ? `Edit ${meta.single}` : `New ${meta.single}`}</DialogTitle>
          <DialogDescription>{meta.body}</DialogDescription>
        </DialogHeader>
        <div className="grid gap-4 py-2">
          <div className="grid gap-2">
            <Label htmlFor="lib-name">{t("common.labels.name")}</Label>
            <Input id="lib-name" autoFocus value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="lib-url">URL</Label>
            <Input
              id="lib-url"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder={meta.urlHint}
              spellCheck={false}
              className="font-mono text-xs md:text-xs"
            />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="lib-site">Main website</Label>
            <SiteSelect id="lib-site" value={site === OTHER_SITE ? otherSite || "other" : site} onChange={setSite} includeNone={false} />
          </div>
          {sitePickerValue(site === OTHER_SITE ? otherSite || "other" : site) === OTHER_SITE && (
            <div className="grid gap-2">
              <Label htmlFor="lib-site-url">Site address</Label>
              <Input
                id="lib-site-url"
                value={otherSite}
                onChange={(e) => setOtherSite(e.target.value)}
                placeholder="https://example.com"
                spellCheck={false}
                className="font-mono text-xs md:text-xs"
              />
              <p className="text-xs text-muted-foreground">Profiles whose homepage is on this site get this item.</p>
            </div>
          )}
        </div>
        <DialogFooter>
          <RippleButton variant="outline" onClick={onClose} disabled={saving}>
            {t("common.buttons.cancel")}
          </RippleButton>
          <LoadingButton isLoading={saving} disabled={!valid} onClick={() => void submit()}>
            {item ? t("common.buttons.save") : t("common.buttons.add")}
          </LoadingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function LibrariesPage({ initialKind = "bookmarks" }: { initialKind?: LibKind }) {
  const { t } = useTranslation();
  const [kind, setKind] = React.useState<LibKind>(initialKind);
  const [items, setItems] = React.useState<Record<LibKind, LibraryItem[]>>({
    bookmarks: [],
    homepages: [],
    extensions: [],
  });
  const [loading, setLoading] = React.useState(true);
  const [dialog, setDialog] = React.useState<{ open: boolean; item: LibraryItem | null }>({ open: false, item: null });
  const [deleting, setDeleting] = React.useState<LibraryItem | null>(null);
  const [selection, setSelection] = React.useState<Set<string>>(new Set());

  const load = React.useCallback(async () => {
    const entries = await Promise.all(
      KINDS.map(async ({ kind: k }) => [k, await api.libraries(k).catch(() => [] as LibraryItem[])] as const),
    );
    setItems(Object.fromEntries(entries.map(([k, v]) => [k, v ?? []])) as Record<LibKind, LibraryItem[]>);
    setLoading(false);
  }, []);
  React.useEffect(() => {
    void load();
  }, [load]);
  React.useEffect(() => setSelection(new Set()), [kind]);

  const submit = async (data: Partial<LibraryItem>) => {
    try {
      if (dialog.item) await api.updateLibraryItem(kind, dialog.item.id, data);
      else await api.createLibraryItem(kind, data);
      showSuccessToast(dialog.item ? "Saved" : "Added");
      await load();
      return true;
    } catch (error) {
      showErrorToast(errorText(error));
      return false;
    }
  };
  const remove = async (targets: LibraryItem[]) => {
    try {
      for (const item of targets) await api.deleteLibraryItem(kind, item.id);
      setSelection(new Set());
      await load();
    } catch (error) {
      showErrorToast(errorText(error));
    } finally {
      setDeleting(null);
    }
  };

  const meta = KINDS.find((k) => k.kind === kind)!;

  return (
    <SubPage slot="libraries">
      <div className="@container flex min-h-0 w-full flex-1 flex-col">
        <AnimatedTabs value={kind} onValueChange={(v) => setKind(v as LibKind)} className="flex min-h-0 flex-1 flex-col">
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2">
            <AnimatedTabsList>
              {KINDS.map((k) => (
                <AnimatedTabsTrigger key={k.kind} value={k.kind}>
                  <span>{k.label}</span>
                  <TickingCount value={items[k.kind].length} className="text-xs" />
                </AnimatedTabsTrigger>
              ))}
            </AnimatedTabsList>
            <PageAction
              primary
              icon={<LuPlus className="size-4" />}
              label={`New ${meta.single}`}
              onClick={() => setDialog({ open: true, item: null })}
            />
          </div>

          {KINDS.map((k) => (
            <AnimatedTabsContent key={k.kind} value={k.kind} className="mt-4 min-h-0 flex-1 flex-col data-[state=active]:flex">
              <ManagedDataTable
                rows={items[k.kind]}
                loading={loading}
                selection={selection}
                onSelectionChange={setSelection}
                search={(item) => `${item.name} ${item.url}`}
                facets={[
                  {
                    id: "site",
                    label: "Main website",
                    options: [
                      ...MAIN_WEBSITES.filter((m) => m.value !== "none"),
                      ...Array.from(new Set(items[k.kind].map((i) => i.mainWebsite)))
                        .filter((v) => v && !isCatalogSite(v))
                        .map((v) => ({ value: v, label: mainWebsiteLabel(v) })),
                    ].map((m) => ({
                      value: m.value,
                      label: m.label,
                      count: items[k.kind].filter((i) => i.mainWebsite === m.value).length,
                    })).filter((o) => o.count > 0),
                  },
                ].filter((f) => f.options.length > 0)}
                filter={(item, values) => !values.site?.length || values.site.includes(item.mainWebsite)}
                columns={[
                  {
                    id: "name",
                    header: t("common.labels.name"),
                    cell: (item) => (
                      <span className="flex min-w-0 items-center gap-2">
                        <k.icon className="size-3.5 shrink-0 text-muted-foreground" />
                        <span className="truncate font-medium">{item.name}</span>
                      </span>
                    ),
                  },
                  {
                    id: "url",
                    size: 420,
                    header: "URL",
                    cell: (item) => (
                      <span className="block truncate font-mono text-xs text-muted-foreground" title={item.url}>
                        {item.url}
                      </span>
                    ),
                  },
                  {
                    id: "site",
                    size: 140,
                    header: "Main website",
                    cell: (item) => <KindLabel>{mainWebsiteLabel(item.mainWebsite)}</KindLabel>,
                  },
                  {
                    id: "actions",
                    size: 76,
                    header: <span className="sr-only">{t("common.labels.actions")}</span>,
                    cell: (item) => (
                      <RowActions>
                        <RowAction label="Edit" icon={<LuPencil />} onClick={() => setDialog({ open: true, item })} />
                        <RowAction
                          label={t("common.buttons.delete")}
                          icon={<LuTrash2 />}
                          tone="destructive"
                          onClick={() => setDeleting(item)}
                        />
                      </RowActions>
                    ),
                  },
                ]}
                empty={
                  <EntityEmptyState entity={k.kind} icon={k.icon} title={`No ${k.label.toLowerCase()} yet`} description={k.body}>
                    <RippleButton size="sm" className="gap-2" onClick={() => setDialog({ open: true, item: null })}>
                      <LuPlus className="size-4" />
                      {`New ${k.single}`}
                    </RippleButton>
                  </EntityEmptyState>
                }
              />
            </AnimatedTabsContent>
          ))}
        </AnimatedTabs>
      </div>

      <LibraryItemDialog
        kind={kind}
        item={dialog.item}
        open={dialog.open}
        onClose={() => setDialog({ open: false, item: null })}
        onSubmit={submit}
      />
      <DeleteConfirmationDialog
        isOpen={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => (deleting ? remove([deleting]) : undefined)}
        title={`Delete ${meta.single}?`}
        description={`“${deleting?.name ?? ""}” is removed from the library and from new launches.`}
        confirmButtonText={t("common.buttons.delete")}
      />
      <DataTableActionBar table={{ selected: selection.size, clear: () => setSelection(new Set()) }}>
        <DataTableActionBarSelection table={{ selected: selection.size, clear: () => setSelection(new Set()) }} />
        <DataTableActionBarAction
          tooltip={t("common.buttons.delete")}
          onClick={() => void remove(items[kind].filter((i) => selection.has(i.id)))}
          variant="destructive"
          className="bg-destructive/12 text-destructive-text hover:bg-destructive/20"
        >
          <LuTrash2 />
        </DataTableActionBarAction>
      </DataTableActionBar>
    </SubPage>
  );
}
