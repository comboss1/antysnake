import { motion } from "motion/react";
import * as React from "react";
import {
  LuCpu,
  LuDatabase,
  LuGauge,
  LuHardDriveDownload,
  LuImport,
  LuInfo,
  LuLayoutTemplate,
  LuLock,
  LuMapPin,
  LuMemoryStick,
  LuMoon,
  LuPalette,
  LuPlay,
  LuPlug,
  LuPower,
  LuRefreshCw,
  LuSearch,
  LuShieldCheck,
  LuTriangleAlert,
  LuSun,
  LuTrash2,
  LuX,
  LuZap,
} from "react-icons/lu";
import { SiMullvad } from "react-icons/si";
import { ImportPanel } from "@/components/settings/import-panel";
import { ManagedEngines } from "@/components/settings/managed-engines";
import { McpSettings } from "@/components/settings/mcp-settings";
import { RelayPicker } from "@/components/settings/relay-picker";
import { QuickPresets } from "@/components/settings/quick-presets";
import { UpdateRow } from "@/components/settings/update-row";
import {
  ChoiceCard,
  ChoiceGroup,
  RowIcon,
  SettingBlock,
  SettingRow,
  SettingSlider,
  SettingsCard,
  SettingsSection,
} from "@/components/settings/settings-primitives";
import { SubPage } from "@/components/sub-page";
import { useTheme } from "@/components/theme-provider";
import { AnimatedSwitch } from "@/components/ui/animated-switch";
import { Button } from "@/components/ui/button";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { Input } from "@/components/ui/input";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollStrip } from "@/components/ui/scroll-strip";
import { StatusLight } from "@/components/ui/settings-panel";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { api } from "@/lib/api";
import { MOTION_SPRING_POSITION } from "@/lib/motion";
import { errorText } from "@/lib/profile-meta";
import { showErrorToast, showSuccessToast } from "@/lib/toast-utils";
import { cn } from "@/lib/utils";
import type { Settings, Template, Watchdog } from "@/types";

/**
 * A small drawing of the app in one palette: the rail, a header with its
 * primary button, and a few profile rows (Donut's ThemePreview).
 */
function ThemePreview({ scheme, className }: { scheme: "light" | "dark"; className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        scheme,
        "flex aspect-[16/10] w-full overflow-hidden rounded-lg bg-background text-foreground ring-1 ring-foreground/10",
        className,
      )}
    >
      <div className="flex w-[17%] flex-col items-center gap-[9%] bg-foreground/5 pt-[9%]">
        <span className="size-[22%] rounded-full bg-primary" />
        <span className="size-[18%] rounded-full bg-foreground/25" />
        <span className="size-[18%] rounded-full bg-foreground/25" />
        <span className="size-[18%] rounded-full bg-foreground/25" />
      </div>
      <div className="flex flex-1 flex-col gap-[7%] p-[7%]">
        <div className="flex items-center gap-[6%]">
          <span className="h-1.5 w-[38%] rounded-full bg-foreground/80" />
          <span className="ml-auto h-2.5 w-[24%] rounded-[3px] bg-primary" />
        </div>
        {[0.55, 0.4, 0.48].map((width, index) => (
          <div
            key={width}
            className="flex items-center gap-[5%] rounded-[3px] bg-card px-[5%] py-[4%] ring-1 ring-border"
          >
            <span className={cn("size-1.5 shrink-0 rounded-full", index === 1 ? "bg-warning" : "bg-success")} />
            <span className="h-1 rounded-full bg-foreground/45" style={{ width: `${width * 100}%` }} />
            <span className="ml-auto h-1 w-[14%] rounded-full bg-muted-foreground/40" />
          </div>
        ))}
      </div>
    </div>
  );
}

function CardCaption({ icon, children }: { icon?: React.ReactNode; children: React.ReactNode }) {
  return (
    <span className="flex min-w-0 items-center gap-1.5 px-1 pt-2 pb-0.5 text-xs font-medium text-muted-foreground transition-colors duration-150 group-hover/choice:text-foreground group-data-[state=checked]/choice:text-foreground [&_svg]:size-3.5 [&_svg]:shrink-0">
      {icon}
      <span className="truncate">{children}</span>
    </span>
  );
}

const CARD_CLASS = "p-1.5 hover:bg-foreground/5 data-[state=unchecked]:hover:-translate-y-px";

const SECTIONS = [
  { id: "appearance", title: "Appearance", icon: <LuPalette />, search: "theme dark light appearance" },
  { id: "launching", title: "Launching", icon: <LuPlay />, search: "launch one profile at a time concurrent" },
  { id: "quick", title: "Quick profile", icon: <LuZap />, search: "quick profile preset defaults button one click" },
  { id: "resources", title: "Resources", icon: <LuGauge />, search: "resources ram memory cpu network bandwidth limit cap throttle" },
  { id: "engines", title: "Engines", icon: <LuHardDriveDownload />, search: "engines browser download repair managed version" },
  { id: "mcp", title: "MCP", icon: <LuPlug />, search: "mcp server json rpc token port api control" },
  { id: "security", title: "Security", icon: <LuLock />, search: "security encrypt encryption password disk dpapi at rest" },
  { id: "watchdog", title: "VPN watchdog", icon: <LuMapPin />, search: "watchdog vpn exit repin relay mullvad generic provider" },
  { id: "import", title: "Import", icon: <LuImport />, search: "import dolphin octo csv json migrate" },
  { id: "templates", title: "Templates", icon: <LuLayoutTemplate />, search: "templates fingerprint" },
  { id: "data", title: "Data", icon: <LuDatabase />, search: "data history folder version about" },
  { id: "about", title: "About", icon: <LuInfo />, search: "about version update updates release" },
  { id: "danger", title: "Danger zone", icon: <LuTriangleAlert />, search: "danger clear reset wipe delete everything" },
] as const;

const range = (max: number, step: number) => Array.from({ length: Math.floor(max / step) + 1 }, (_, i) => i * step);
const RAM_STOPS = range(8192, 256);
const CPU_STOPS = range(100, 1);
const NET_STOPS = range(8192, 32);
const off = (unit: string) => (value: number) => (value > 0 ? `${value} ${unit}` : "Off");

/** One global limit: a labelled slider whose readout says "Off" at 0. */
function LimitRow({
  id,
  icon,
  label,
  description,
  unit,
  stops,
  saved,
  onCommit,
}: {
  id: string;
  icon: React.ReactNode;
  label: string;
  description: React.ReactNode;
  unit: string;
  stops: number[];
  saved: number;
  onCommit: (value: number) => void;
}) {
  const [value, setValue] = React.useState(saved);
  React.useEffect(() => setValue(saved), [saved]);
  return (
    <SettingRow label={label} description={description} icon={<RowIcon tone={value > 0 ? "primary" : "muted"}>{icon}</RowIcon>} slot={`limit-${id}`}>
      <SettingSlider
        slot={`limit-${id}-slider`}
        label={label}
        value={value}
        stops={stops}
        format={off(unit)}
        onChange={setValue}
        onCommit={(next) => next !== saved && onCommit(next)}
        className="w-64 [&>span]:min-w-20"
      />
    </SettingRow>
  );
}

type SectionId = (typeof SECTIONS)[number]["id"];

export function SettingsPage({
  settings,
  watchdog,
  templates,
  onChanged,
  onRepin,
  onImported,
}: {
  settings: Settings | null;
  watchdog: Watchdog | null;
  templates: Template[];
  onChanged: () => void;
  onRepin: () => void;
  onImported: () => void;
}) {
  const { t } = useTranslation();
  const { theme, setTheme } = useTheme();
  const animateNav = useMotionAllowed();
  const [active, setActive] = React.useState<SectionId>("appearance");
  const [search, setSearch] = React.useState("");
  const [info, setInfo] = React.useState<{ version: string; dataDir: string } | null>(null);
  const [expectedCity, setExpectedCity] = React.useState("");
  React.useEffect(() => {
    if (settings) setExpectedCity(settings.watchdog_expected_city ?? "");
  }, [settings?.watchdog_expected_city]);
  const provider = settings?.vpn_provider ?? watchdog?.provider ?? "off";
  const scrollerRef = React.useRef<HTMLDivElement>(null);
  const needle = search.trim().toLowerCase();
  const visible = (id: SectionId) => {
    if (!needle) return true;
    const section = SECTIONS.find((s) => s.id === id);
    return Boolean(section && `${section.title} ${section.search}`.toLowerCase().includes(needle));
  };

  React.useEffect(() => {
    api.appInfo().then(setInfo, () => setInfo(null));
  }, []);

  const set = async <K extends keyof Settings>(key: K, value: Settings[K]) => {
    try {
      await api.setSetting(key, value);
      onChanged();
    } catch (error) {
      showErrorToast(errorText(error));
    }
  };

  const jump = (id: SectionId) => {
    setActive(id);
    scrollerRef.current
      ?.querySelector<HTMLElement>(`[data-settings-section="${id}"]`)
      ?.scrollIntoView({ behavior: animateNav ? "smooth" : "auto", block: "start" });
  };

  const syncActive = () => {
    const scroller = scrollerRef.current;
    if (!scroller) return;
    const top = scroller.getBoundingClientRect().top;
    let current: SectionId = SECTIONS[0].id;
    for (const section of SECTIONS) {
      const el = scroller.querySelector<HTMLElement>(`[data-settings-section="${section.id}"]`);
      if (el && !el.hidden && el.getBoundingClientRect().top - top < 80) current = section.id;
    }
    setActive(current);
  };

  const sectionProps = (id: SectionId) => {
    const section = SECTIONS.find((s) => s.id === id)!;
    return { id, icon: section.icon, title: section.title, active: active === id, hidden: !visible(id) };
  };

  return (
    <SubPage slot="settings">
      <div className="mx-auto flex w-full max-w-4xl shrink-0 flex-wrap items-center gap-2">
        <div className="relative w-56">
          <LuSearch className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            variant="soft"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("appFeedback.searchSettings")}
            aria-label={t("appFeedback.searchSettings")}
            className="h-8 pr-8 pl-8 text-sm md:text-sm"
          />
          {search && (
            <button
              type="button"
              aria-label={t("common.buttons.clear")}
              onClick={() => setSearch("")}
              className={cn(
                "absolute top-1/2 right-1.5 grid size-5 -translate-y-1/2 cursor-pointer place-items-center rounded-md text-muted-foreground hover:bg-foreground/8 hover:text-foreground",
                FOCUS_RING,
              )}
            >
              <LuX className="size-3" />
            </button>
          )}
        </div>
        <nav aria-label={t("settings.title")} className="min-w-0 flex-1">
          <ScrollStrip data-slot="settings-nav" activeKey={active} stripClassName="gap-1" scrollLeftLabel="Scroll sections left" scrollRightLabel="Scroll sections right">
            {SECTIONS.map(({ id, title }) => {
              const isActive = active === id;
              return (
                <button
                  type="button"
                  key={id}
                  data-slot="settings-nav-item"
                  aria-current={isActive ? "location" : undefined}
                  onClick={() => jump(id)}
                  className={cn(
                    "relative isolate shrink-0 cursor-pointer rounded-md px-2 py-1 text-xs whitespace-nowrap transition-[color,background-color,opacity] duration-150 focus-visible:outline-2 focus-visible:outline-ring",
                    isActive ? "text-foreground" : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
                    needle && !visible(id) && "opacity-40",
                  )}
                >
                  {isActive && (
                    <motion.span
                      aria-hidden="true"
                      layoutId={animateNav ? "settings-nav-indicator" : undefined}
                      initial={false}
                      transition={animateNav ? MOTION_SPRING_POSITION : { duration: 0 }}
                      className="absolute inset-0 -z-10 rounded-md bg-foreground/8"
                    />
                  )}
                  {title}
                </button>
              );
            })}
          </ScrollStrip>
        </nav>
      </div>

      <div ref={scrollerRef} onScroll={syncActive} className="min-h-0 flex-1 overflow-y-auto py-2">
        <div className="mx-auto grid w-full max-w-4xl min-w-0 gap-10 px-1 pb-10">
          <SettingsSection {...sectionProps("appearance")}>
            <SettingsCard>
              <SettingBlock
                label={t("settings.appearance.theme")}
                description="Light is the default. The choice is saved with your settings."
              >
                <ChoiceGroup
                  value={theme}
                  onValueChange={(value) => setTheme(value === "light" ? "light" : "dark")}
                  label={t("settings.appearance.theme")}
                  slot="settings-theme"
                  className="grid grid-cols-2 gap-2 @lg:grid-cols-4"
                >
                  <ChoiceCard value="light" slot="settings-theme-option" className={CARD_CLASS}>
                    <ThemePreview scheme="light" />
                    <CardCaption icon={<LuSun />}>{t("settings.appearance.light")}</CardCaption>
                  </ChoiceCard>
                  <ChoiceCard value="dark" slot="settings-theme-option" className={CARD_CLASS}>
                    <ThemePreview scheme="dark" />
                    <CardCaption icon={<LuMoon />}>{t("settings.appearance.dark")}</CardCaption>
                  </ChoiceCard>
                </ChoiceGroup>
              </SettingBlock>
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("launching")}>
            <SettingsCard>
              <SettingRow
                label="One profile at a time"
                description="Launching a profile stops the one that is running, so two identities never share the exit at once."
                htmlFor="one-at-a-time"
              >
                <AnimatedSwitch
                  id="one-at-a-time"
                  checked={settings?.one_profile_at_a_time ?? false}
                  onCheckedChange={(checked) => void set("one_profile_at_a_time", checked)}
                />
              </SettingRow>
            </SettingsCard>
          </SettingsSection>

          <SettingsSection
            {...sectionProps("quick")}
            description="Fields the header Quick button uses. Save a profile from its right-click menu to capture its setup; the profile name is always generated."
          >
            <SettingsCard>
              <QuickPresets settings={settings} onChanged={onChanged} />
            </SettingsCard>
          </SettingsSection>

          <SettingsSection
            {...sectionProps("resources")}
            description="Global defaults for every profile. A profile can override each limit in its own Resources tab."
          >
            <SettingsCard>
              <LimitRow
                id="ram"
                icon={<LuMemoryStick />}
                label="RAM cap"
                unit="MB"
                stops={RAM_STOPS}
                saved={settings?.ram_cap_mb ?? 0}
                onCommit={(v) => void set("ram_cap_mb", v)}
                description="Memory one profile's browser may hold, all its processes together. Over it, the browser priority is lowered until it drops back under."
              />
              <LimitRow
                id="cpu"
                icon={<LuCpu />}
                label="CPU cap"
                unit="%"
                stops={CPU_STOPS}
                saved={settings?.cpu_cap_pct ?? 0}
                onCommit={(v) => void set("cpu_cap_pct", v)}
                description="Share of total CPU one profile may use. Over it, the browser is throttled to below-normal priority until it drops back under."
              />
              <LimitRow
                id="net"
                icon={<LuGauge />}
                label="Network limit"
                unit="KB/s"
                stops={NET_STOPS}
                saved={settings?.net_kbps ?? 0}
                onCommit={(v) => void set("net_kbps", v)}
                description="Download speed per profile. Chromium-only (Chrome, Chromium, Brave): Firefox-family engines cannot be throttled and ignore it."
              />
            </SettingsCard>
            <p className="px-1 text-xs text-pretty text-muted-foreground">
              0 turns a limit off. Caps never stop a profile: over a RAM or CPU cap, its browser priority is lowered
              (throttled), and restored to normal once usage is back under the cap.
            </p>
          </SettingsSection>

          <SettingsSection {...sectionProps("engines")}>
            <SettingsCard>
              <ManagedEngines />
            </SettingsCard>
            <p className="px-1 text-xs text-pretty text-muted-foreground">
              Builds are app-owned, pinned and SHA-256 verified under the app data folder. Downloads happen on first launch; Repair re-runs the verified install.
            </p>
          </SettingsSection>

          <SettingsSection {...sectionProps("security")}>
            <SettingsCard>
              <SettingRow
                label="Encrypt profile data on disk"
                description="Profiles are encrypted with a key tied to this Windows user account. Moving the data to another computer will require re-importing."
                htmlFor="encrypt-profiles"
              >
                <AnimatedSwitch
                  id="encrypt-profiles"
                  checked={settings?.encrypt_profiles ?? false}
                  onCheckedChange={(checked) => void set("encrypt_profiles", checked)}
                />
              </SettingRow>
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("mcp")}>
            <SettingsCard>
              <McpSettings />
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("watchdog")}>
            <SettingsCard>
              <SettingBlock
                label="VPN provider"
                description="Off until you opt in. Mullvad pins and repairs a relay through the Mullvad app. Generic only checks that the exit stays in the expected city."
              >
                <ChoiceGroup
                  value={provider}
                  onValueChange={(value) => void set("vpn_provider", value === "generic" ? "generic" : value === "mullvad" ? "mullvad" : "off")}
                  label="VPN provider"
                  slot="settings-vpn-provider"
                  className="grid grid-cols-1 gap-2 @md:grid-cols-3"
                >
                  {[
                    { value: "off", icon: <LuPower />, title: "Off", body: "No checks, no repair" },
                    { value: "mullvad", icon: <SiMullvad />, title: "Mullvad", body: "Relay pin, re-pin and auto repair" },
                    { value: "generic", icon: <LuShieldCheck />, title: "Generic", body: "Any VPN; exit city check only, no VPN link" },
                  ].map((option) => (
                    <ChoiceCard key={option.value} value={option.value} slot="settings-vpn-option" className="flex items-start gap-3 p-3 hover:bg-foreground/5">
                      <span className="mt-0.5 grid size-8 shrink-0 place-items-center rounded-lg bg-foreground/8 text-muted-foreground group-data-[state=checked]/choice:text-foreground [&_svg]:size-4">
                        {option.icon}
                      </span>
                      <span className="flex min-w-0 flex-col">
                        <span className="text-sm font-medium">{option.title}</span>
                        <span className="text-xs text-muted-foreground">{option.body}</span>
                      </span>
                    </ChoiceCard>
                  ))}
                </ChoiceGroup>
              </SettingBlock>
              <SettingRow
                label={watchdog?.city ?? "Exit unknown"}
                description={
                  provider === "off"
                    ? "Integration off — no checks run. Pick a provider above to enable the exit watchdog."
                    : watchdog
                      ? `${watchdog.ip ?? "No IP"} · expected ${watchdog.expected || "any"}${watchdog.stale ? " · stale" : ""}`
                      : "The watchdog has not reported yet."
                }
                icon={
                  <RowIcon tone={watchdog?.healthy && !watchdog.mismatch ? "success" : "warning"}>
                    <LuMapPin />
                  </RowIcon>
                }
              >
                <StatusLight
                  tone={provider === "off" ? "muted" : !watchdog ? "muted" : watchdog.healthy && !watchdog.mismatch ? "success" : "destructive"}
                  live={Boolean(provider !== "off" && watchdog?.healthy)}
                />
                {provider === "mullvad" && (
                  <Button variant="soft" size="sm" className="gap-1.5 rounded-lg" onClick={onRepin}>
                    <LuRefreshCw className="size-3.5" />
                    Re-pin now
                  </Button>
                )}
              </SettingRow>
              {provider !== "off" && (
                <SettingRow
                  label="Check the exit"
                  description="Passive by default: report the exit and flag city drift. Nothing is repaired unless a re-pin toggle below is on."
                  htmlFor="watchdog-check"
                >
                  <AnimatedSwitch
                    id="watchdog-check"
                    checked={settings?.watchdog_check ?? true}
                    onCheckedChange={(checked) => void set("watchdog_check", checked)}
                  />
                </SettingRow>
              )}
              {provider === "mullvad" && (
                <SettingRow
                  label="Relay to pin"
                  description="Used by Re-pin, automatic repair and the launch guard. Picking a relay also sets the expected city."
                  htmlFor="relay-pin"
                  slot="relay-binder"
                >
                  <RelayPicker
                    value={settings?.watchdog_pin ?? ""}
                    onPick={async ({ host, city }) => {
                      await set("watchdog_pin", host);
                      const town = city?.split(",")[0]?.trim();
                      if (town && town !== settings?.watchdog_expected_city) await set("watchdog_expected_city", town);
                    }}
                  />
                </SettingRow>
              )}
              {provider !== "off" && (
                <SettingRow
                  label="Expected exit city"
                  description={
                    provider === "mullvad"
                      ? "Any other city counts as drift. Normally the pinned relay's city."
                      : "Any other city counts as drift. Match this to your VPN's usual location."
                  }
                  htmlFor="expected-city"
                >
                  <Input
                    id="expected-city"
                    variant="soft"
                    className="h-8 w-44"
                    value={expectedCity}
                    placeholder="New York"
                    onChange={(e) => setExpectedCity(e.target.value)}
                    onBlur={() => expectedCity.trim() && expectedCity !== settings?.watchdog_expected_city && void set("watchdog_expected_city", expectedCity.trim())}
                  />
                </SettingRow>
              )}
              {provider === "mullvad" && (
                <SettingRow
                  label="Re-pin the relay automatically"
                  description="When the VPN drifts to another city, move the Mullvad relay back (only while no profile is running)."
                  htmlFor="auto-repin-relay"
                >
                  <AnimatedSwitch
                    id="auto-repin-relay"
                    checked={settings?.watchdog_auto_repin_relay ?? false}
                    onCheckedChange={(checked) => void set("watchdog_auto_repin_relay", checked)}
                  />
                </SettingRow>
              )}
              {provider !== "off" && (
                <SettingRow
                  label="Re-pin proxies automatically"
                  description="On drift, ask each running profile's proxy for a new IP (only proxies that have a change-IP URL)."
                  htmlFor="auto-repin-proxy"
                >
                  <AnimatedSwitch
                    id="auto-repin-proxy"
                    checked={settings?.watchdog_auto_repin_proxy ?? false}
                    onCheckedChange={(checked) => void set("watchdog_auto_repin_proxy", checked)}
                  />
                </SettingRow>
              )}
            </SettingsCard>
          </SettingsSection>

          <SettingsSection
            {...sectionProps("import")}
            description="Bring profiles over from Dolphin Anty, Octo Browser or a CSV/JSON list."
          >
            <ImportPanel onImported={onImported} />
          </SettingsSection>

          <SettingsSection {...sectionProps("templates")}>
            <SettingsCard>
              {templates.length === 0 ? (
                <SettingRow
                  label="No templates yet"
                  description="Save a profile as a template from its menu, then start new profiles from it."
                />
              ) : (
                templates.map((template) => (
                  <SettingRow
                    key={template.id}
                    label={template.name}
                    description={`${Object.keys(template.fields ?? {}).length} saved fields`}
                    icon={
                      <RowIcon>
                        <LuLayoutTemplate />
                      </RowIcon>
                    }
                  >
                    <Button
                      variant="subtle"
                      size="icon"
                      className="size-8 hover:bg-destructive/10 hover:text-destructive-text"
                      aria-label={`Delete ${template.name}`}
                      onClick={async () => {
                        try {
                          await api.deleteTemplate(template.id);
                          onChanged();
                        } catch (error) {
                          showErrorToast(errorText(error));
                        }
                      }}
                    >
                      <LuTrash2 className="size-3.5" />
                    </Button>
                  </SettingRow>
                ))
              )}
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("data")}>
            <SettingsCard>
              <SettingRow label="Data folder" description={<span className="font-mono">{info?.dataDir ?? "—"}</span>} />
              <SettingRow label="Clear history" description="Removes the activity log. Profiles are not touched.">
                <Button
                  variant="soft"
                  size="sm"
                  className="rounded-lg hover:bg-destructive/10 hover:text-destructive-text"
                  onClick={async () => {
                    try {
                      await api.clearHistory();
                      showSuccessToast("History cleared");
                    } catch (error) {
                      showErrorToast(errorText(error));
                    }
                  }}
                >
                  Clear history
                </Button>
              </SettingRow>
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("about")}>
            <SettingsCard>
              <SettingRow label="Version" description={`AntySnake ${info?.version ?? "—"}`} />
              <UpdateRow version={info?.version ?? "—"} />
            </SettingsCard>
          </SettingsSection>

          <SettingsSection {...sectionProps("danger")}>
            <SettingsCard>
              <SettingRow
                label="Clear everything"
                description="Permanently delete all profiles, proxies, templates, libraries, statuses, folders, trash, history, notifications, and reset all settings to their defaults. Browser data folders in profiledata/ are kept."
                icon={<RowIcon tone="warning"><LuTriangleAlert /></RowIcon>}
              >
                <ClearEverythingButton />
              </SettingRow>
            </SettingsCard>
          </SettingsSection>
        </div>
      </div>
    </SubPage>
  );
}

/**
 * Three confirmations, then the backend's clear_everything. It lives at module
 * level: declared inside SettingsPage it was a new component type on every
 * render, so any re-render of the page (a watchdog poll, a scroll that moves
 * the active section) remounted it and closed the dialog mid-confirmation.
 */
function ClearEverythingButton() {
  const [step, setStep] = React.useState<0 | 1 | 2 | 3>(0);
  const [confirmText, setConfirmText] = React.useState("");
  const [isClearing, setIsClearing] = React.useState(false);
  const typed = confirmText.trim() === "DELETE";

  const reset = () => {
    if (isClearing) return;
    setStep(0);
    setConfirmText("");
  };

  const doClear = async () => {
    setIsClearing(true);
    try {
      await api.clearEverything();
      showSuccessToast("Everything has been reset to defaults");
      // Every page holds data from before the reset; start over from scratch.
      window.setTimeout(() => window.location.reload(), 700);
    } catch (e) {
      console.error("[clear-everything] failed:", e);
      showErrorToast(errorText(e));
      setIsClearing(false);
      setStep(0);
      setConfirmText("");
    }
  };

  // One dialog whose content follows the step: separate dialogs closing and
  // opening at the same moment fight over focus and the overlay.
  return (
    <>
      <Button variant="destructive" size="sm" onClick={() => setStep(1)} disabled={step > 0}>
        <LuTrash2 className="size-3.5" />
        Clear everything
      </Button>

      <Dialog open={step > 0} onOpenChange={(open) => !open && reset()}>
        <DialogContent className="sm:max-w-md">
          {step === 1 && (
            <>
              <DialogHeader>
                <DialogTitle>Clear everything?</DialogTitle>
                <DialogDescription>
                  This permanently deletes all profiles, proxies, templates, libraries, statuses, folders, trash, history and notifications, and resets every setting to its default. Browser data folders are kept.
                </DialogDescription>
              </DialogHeader>
              <DialogFooter>
                <Button variant="ghost" onClick={reset}>Cancel</Button>
                <Button variant="destructive" onClick={() => setStep(2)}>Yes, I understand</Button>
              </DialogFooter>
            </>
          )}
          {step === 2 && (
            <>
              <DialogHeader>
                <DialogTitle>Are you absolutely sure?</DialogTitle>
                <DialogDescription>
                  This cannot be undone. Type <b>DELETE</b> to confirm.
                </DialogDescription>
              </DialogHeader>
              <Input
                autoFocus
                value={confirmText}
                onChange={(e) => setConfirmText(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && typed) setStep(3);
                }}
                placeholder="Type DELETE"
                aria-label="Type DELETE to confirm"
                className="mt-2"
              />
              <DialogFooter>
                <Button variant="ghost" onClick={reset}>Cancel</Button>
                <Button variant="destructive" disabled={!typed} onClick={() => setStep(3)}>
                  Delete everything
                </Button>
              </DialogFooter>
            </>
          )}
          {step === 3 && (
            <>
              <DialogHeader>
                <DialogTitle>Last chance</DialogTitle>
                <DialogDescription>Everything will be reset to a fresh install. Running profiles are stopped first.</DialogDescription>
              </DialogHeader>
              <DialogFooter>
                <Button variant="ghost" disabled={isClearing} onClick={reset}>Cancel</Button>
                <Button variant="destructive" disabled={isClearing} onClick={() => void doClear()}>
                  {isClearing ? "Clearing…" : "Clear it all"}
                </Button>
              </DialogFooter>
            </>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
