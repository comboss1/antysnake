/**
 * The profile form, laid out after Dolphin Anty's: a main block (name,
 * organization, site, proxy, notes), then "Engine & fingerprint" with the same
 * control types Dolphin uses (mode dropdowns, text inputs that read "Auto"
 * when empty, number inputs, reroll buttons, a Do-not-track switch), then
 * resources. Shared by the create dialog and the profile details panel.
 */
import { type ReactNode, useId, useState } from "react";
import { LuChevronRight, LuCpu, LuDices, LuGauge, LuMemoryStick } from "react-icons/lu";
import {
  CustomExeField,
  EngineSelect,
  Field,
  OTHER_SITE,
  SelectField,
  SiteSelect,
  sitePickerValue,
} from "@/components/profile-fields";
import { AnimatedDisclosureChevron, AnimatedDisclosureContent } from "@/components/ui/animated-disclosure";
import { AnimatedSwitch } from "@/components/ui/animated-switch";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  archFor,
  CPU_ARCHS,
  CUSTOM,
  GEOLOCATION_MODES,
  MEDIA_PRESETS,
  mediaParts,
  randomDeviceName,
  randomMac,
  randomUserAgent,
  SCREEN_PRESETS,
  screenPreset,
  SPOOF_MODES,
  spoofHint,
  WEBGPU_MODES,
} from "@/lib/fingerprint";
import {
  COLOR_NAMES,
  engineFamily,
  hostOf,
  PLATFORMS,
  resolveColor,
  WEBRTC_MODES,
} from "@/lib/profile-meta";
import { cn } from "@/lib/utils";
import type { Folder, Profile, Proxy, Status } from "@/types";

export type Draft = Partial<Profile>;
type Change = (patch: Draft) => void;

/** The patch for a pick in the site picker; "Other…" takes its site from the homepage. */
export function sitePatch(pick: string, homepage: string | undefined): Draft {
  if (pick !== OTHER_SITE) return { mainWebsite: pick };
  return { mainWebsite: hostOf(homepage ?? "") || "other" };
}

/** While "Other…" is picked, the homepage's host is the profile's site. */
export function homepagePatch(homepage: string, mainWebsite: string | undefined): Draft {
  if (sitePickerValue(mainWebsite) !== OTHER_SITE) return { homepage };
  return { homepage, mainWebsite: hostOf(homepage) || "other" };
}

/** A titled block of the form. Collapsible ones fold behind their header. */
export function FormSection({
  title,
  icon,
  summary,
  collapsible = false,
  defaultOpen = true,
  children,
}: {
  title: string;
  icon?: ReactNode;
  summary?: ReactNode;
  collapsible?: boolean;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const contentId = useId();
  const shown = !collapsible || open;
  const heading = (
    <>
      {collapsible && (
        <AnimatedDisclosureChevron open={open}>
          <LuChevronRight className="size-4 text-muted-foreground" />
        </AnimatedDisclosureChevron>
      )}
      {icon && <span className="text-muted-foreground [&_svg]:size-4">{icon}</span>}
      <span className="text-sm font-semibold">{title}</span>
      {summary && !shown && (
        <span className="ml-auto min-w-0 truncate text-xs font-normal text-muted-foreground">{summary}</span>
      )}
    </>
  );
  return (
    <section data-slot="profile-form-section" data-section={title} className="flex flex-col gap-4">
      {collapsible ? (
        <button
          type="button"
          aria-expanded={open}
          aria-controls={contentId}
          onClick={() => setOpen((o) => !o)}
          className={cn(
            "-mx-2 flex min-h-9 cursor-pointer items-center gap-2 rounded-lg px-2 text-left transition-colors duration-100 hover:bg-foreground/5",
            FOCUS_RING,
          )}
        >
          {heading}
        </button>
      ) : (
        <div className="flex min-h-9 items-center gap-2">{heading}</div>
      )}
      <div id={contentId} hidden={!shown}>
        <AnimatedDisclosureContent open={shown}>{children}</AnimatedDisclosureContent>
      </div>
    </section>
  );
}

/** A square dice button that refills the field next to it. */
export function RerollButton({
  label,
  onClick,
  disabled,
  className,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <Tooltip delayDuration={500}>
      <TooltipTrigger asChild>
        <button
          type="button"
          aria-label={label}
          data-slot="reroll"
          onClick={onClick}
          disabled={disabled}
          className={cn(
            "grid size-9 shrink-0 cursor-pointer place-items-center rounded-lg bg-foreground/5 text-muted-foreground transition-[background-color,color,transform] duration-150 hover:bg-foreground/8 hover:text-foreground active:scale-[0.94] disabled:pointer-events-none disabled:opacity-50 motion-reduce:active:scale-100",
            FOCUS_RING,
            className,
          )}
        >
          <LuDices className="size-4" />
        </button>
      </TooltipTrigger>
      <TooltipContent side="top" sideOffset={6}>
        {label}
      </TooltipContent>
    </Tooltip>
  );
}

/** A Dolphin-style on/off row: label on the left, switch on the right. */
export function SwitchRow({
  id,
  label,
  description,
  checked,
  onChange,
  disabled,
}: {
  id: string;
  label: string;
  description?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className="flex min-h-9 items-center justify-between gap-4 rounded-lg bg-foreground/5 px-3 py-2">
      <div className="min-w-0">
        <Label htmlFor={id} className="text-sm font-medium">
          {label}
        </Label>
        {description && <p className="mt-0.5 text-xs text-muted-foreground">{description}</p>}
      </div>
      <AnimatedSwitch id={id} checked={checked} onCheckedChange={onChange} disabled={disabled} />
    </div>
  );
}

/** Profile name with a dice that fills in a stock Windows desktop name. */
export function NameField({
  value,
  onChange,
  onReroll,
  onEnter,
  disabled,
  autoFocus,
}: {
  value: string;
  onChange: (name: string) => void;
  onReroll: () => void;
  onEnter?: () => void;
  disabled?: boolean;
  autoFocus?: boolean;
}) {
  return (
    <Field label="Name" htmlFor="profile-name">
      <div className="flex gap-2">
        <Input
          id="profile-name"
          variant="soft"
          autoFocus={autoFocus}
          autoComplete="off"
          spellCheck={false}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(event) => {
            if (onEnter && event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              onEnter();
            }
          }}
          placeholder="Profile name"
          disabled={disabled}
          className="font-medium"
        />
        <RerollButton label="Random desktop name" onClick={onReroll} disabled={disabled} />
      </div>
    </Field>
  );
}

/** Tags, status, folder, main website, proxy, homepage, notes, cookies. */
export function MainFields({
  value,
  onChange,
  statuses,
  folders,
  proxies,
  disabled,
}: {
  value: Draft;
  onChange: Change;
  statuses: Status[];
  folders: Folder[];
  proxies: Proxy[];
  disabled?: boolean;
}) {
  const otherSite = sitePickerValue(value.mainWebsite) === OTHER_SITE;
  return (
    <div className="grid gap-x-6 gap-y-4 sm:grid-cols-2">
      <Field label="Tags" htmlFor="pf-tags" hint="Comma separated." className="sm:col-span-2">
        <Input
          id="pf-tags"
          variant="soft"
          value={value.tags ?? ""}
          onChange={(e) => onChange({ tags: e.target.value })}
          placeholder="crypto, main"
          disabled={disabled}
        />
      </Field>
      <Field label="Status" htmlFor="pf-status">
        <SelectField
          id="pf-status"
          value={value.statusId ?? ""}
          onChange={(statusId) => onChange({ statusId })}
          options={[
            { value: "", label: "No status" },
            ...statuses.map((s) => ({
              value: s.id,
              label: (
                <span className="flex items-center gap-2">
                  <span className="size-2 rounded-full" style={{ backgroundColor: resolveColor(s.color) }} />
                  {s.name}
                </span>
              ),
            })),
          ]}
          disabled={disabled}
        />
      </Field>
      <Field label="Folder" htmlFor="pf-folder">
        <SelectField
          id="pf-folder"
          value={value.folderId ?? ""}
          onChange={(folderId) => onChange({ folderId })}
          options={[{ value: "", label: "No folder" }, ...folders.map((f) => ({ value: f.id, label: f.name }))]}
          disabled={disabled}
        />
      </Field>
      <Field label="Main website" htmlFor="pf-site" hint="Picks the matching libraries.">
        <SiteSelect
          id="pf-site"
          value={value.mainWebsite}
          onChange={(pick) => onChange(sitePatch(pick, value.homepage))}
          disabled={disabled}
        />
      </Field>
      <Field label="Proxy" htmlFor="pf-proxy" hint={value.proxyId ? undefined : "Traffic leaves through the VPN."}>
        <SelectField
          id="pf-proxy"
          value={value.proxyId ?? ""}
          onChange={(proxyId) => onChange({ proxyId })}
          options={[
            { value: "", label: "No proxy (VPN exit)" },
            ...proxies.map((p) => ({ value: p.id, label: `${p.name} · ${p.type.toUpperCase()}` })),
          ]}
          disabled={disabled}
        />
      </Field>
      <Field
        label="Homepage URL"
        htmlFor="pf-home"
        hint={otherSite ? "Opens at launch; its address names the site." : "Opens at launch. Empty uses the libraries."}
        className="sm:col-span-2"
      >
        <Input
          id="pf-home"
          variant="soft"
          value={value.homepage ?? ""}
          onChange={(e) => onChange(homepagePatch(e.target.value, value.mainWebsite))}
          placeholder="https://"
          spellCheck={false}
          disabled={disabled}
          className="font-mono text-xs md:text-xs"
        />
      </Field>
      <Field label="Notes" htmlFor="pf-notes" className="sm:col-span-2">
        <Textarea
          id="pf-notes"
          variant="soft"
          rows={3}
          value={value.notes ?? ""}
          onChange={(e) => onChange({ notes: e.target.value })}
          placeholder="Add a note"
          disabled={disabled}
          className={cn(value.notesStyle === "bold" && "font-semibold", value.notesStyle === "italic" && "italic")}
        />
        <div className="flex flex-wrap items-center gap-1 pt-1">
          {COLOR_NAMES.map((name) => (
            <button
              key={name}
              type="button"
              aria-label={`Note color ${name}`}
              aria-pressed={(value.notesColor || "gray") === name}
              disabled={disabled}
              onClick={() => onChange({ notesColor: name })}
              className={cn(
                "grid size-6 cursor-pointer place-items-center rounded-md transition-colors duration-100 hover:bg-foreground/8",
                FOCUS_RING,
                (value.notesColor || "gray") === name && "bg-foreground/12",
              )}
            >
              <span className="size-2.5 rounded-full" style={{ backgroundColor: resolveColor(name) }} />
            </button>
          ))}
          <span className="mx-1 h-4 w-px bg-foreground/10" aria-hidden="true" />
          {(
            [
              ["text", "Regular", "Aa"],
              ["bold", "Bold", "B"],
              ["italic", "Italic", "I"],
            ] as const
          ).map(([style, label, glyph]) => (
            <button
              key={style}
              type="button"
              aria-label={`Note style ${label}`}
              aria-pressed={(value.notesStyle || "text") === style}
              disabled={disabled}
              onClick={() => onChange({ notesStyle: style })}
              className={cn(
                "grid h-6 min-w-6 cursor-pointer place-items-center rounded-md px-1 text-xs text-muted-foreground transition-colors duration-100 hover:bg-foreground/8 hover:text-foreground",
                FOCUS_RING,
                style === "bold" && "font-bold",
                style === "italic" && "font-serif italic",
                (value.notesStyle || "text") === style && "bg-foreground/12 text-foreground",
              )}
            >
              {glyph}
            </button>
          ))}
        </div>
      </Field>
      <div className="sm:col-span-2">
        <SwitchRow
          id="pf-cookies"
          label="Keep cookies between launches"
          description="Off starts every launch with an empty cookie jar."
          checked={value.persistCookies ?? true}
          onChange={(persistCookies) => onChange({ persistCookies })}
          disabled={disabled}
        />
      </div>
    </div>
  );
}

/** Text input that reads "Auto" when empty, with an optional dice. */
function AutoInput({
  id,
  value,
  onChange,
  placeholder = "Auto",
  mono,
  disabled,
  reroll,
}: {
  id: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  mono?: boolean;
  disabled?: boolean;
  reroll?: { label: string; onClick: () => void };
}) {
  const input = (
    <Input
      id={id}
      variant="soft"
      value={value}
      onChange={(e) => onChange(e.target.value)}
      placeholder={placeholder}
      spellCheck={false}
      autoComplete="off"
      disabled={disabled}
      className={mono ? "font-mono text-xs md:text-xs" : undefined}
    />
  );
  if (!reroll) return input;
  return (
    <div className="flex gap-2">
      {input}
      <RerollButton label={reroll.label} onClick={reroll.onClick} disabled={disabled} />
    </div>
  );
}

/** Integer input that reads "Auto" when empty; stored as a string. */
function AutoNumber({
  id,
  value,
  onChange,
  min,
  max,
  step = 1,
  unit,
  disabled,
}: {
  id: string;
  value: string;
  onChange: (value: string) => void;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  disabled?: boolean;
}) {
  return (
    <div className="relative">
      <Input
        id={id}
        variant="soft"
        type="number"
        inputMode="numeric"
        min={min}
        max={max}
        step={step}
        value={value}
        placeholder="Auto"
        disabled={disabled}
        onChange={(e) => {
          const raw = e.target.value;
          if (raw === "") return onChange("");
          const n = Math.round(Number(raw));
          if (Number.isFinite(n)) onChange(String(Math.max(min, Math.min(max, n))));
        }}
        className={cn("tabular-nums", unit && "pr-10")}
      />
      {unit && (
        <span className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-xs text-muted-foreground">
          {unit}
        </span>
      )}
    </div>
  );
}

function ModeField({
  id,
  label,
  value,
  onChange,
  options = SPOOF_MODES,
  hint,
  disabled,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  options?: { value: string; label: string }[];
  hint?: string;
  disabled?: boolean;
}) {
  return (
    <Field label={label} htmlFor={id} hint={hint}>
      <SelectField id={id} value={value} onChange={onChange} options={options} disabled={disabled} />
    </Field>
  );
}

/** Platform, engine and every fingerprint value, in Dolphin's control types. */
export function EngineFingerprintFields({
  value,
  onChange,
  disabled,
}: {
  value: Draft;
  onChange: Change;
  disabled?: boolean;
}) {
  const hint = spoofHint(value.engine);
  const screenPick = screenPreset(value.screenW, value.screenH);
  const [customScreen, setCustomScreen] = useState(false);
  const showScreenInputs = customScreen || screenPick === CUSTOM;
  const media = value.mediaDevices ?? "2/2/1";
  const [customMedia, setCustomMedia] = useState(!MEDIA_PRESETS.includes(media));
  const mediaPick = customMedia || !MEDIA_PRESETS.includes(media) ? CUSTOM : media;
  const [mics, speakers, cams] = mediaParts(media);
  const manualGeo = value.geolocation === "manual";
  const mullvad = (value.engine ?? "mullvad") === "mullvad";
  const str = (key: keyof Profile) => (value[key] as string | undefined) ?? "";
  const set = (key: keyof Profile) => (v: string) => onChange({ [key]: v } as Draft);

  return (
    <div className="grid gap-x-6 gap-y-4 sm:grid-cols-2">
      <Field label="Platform" htmlFor="pf-platform">
        <SelectField
          id="pf-platform"
          value={value.platform ?? "windows"}
          onChange={(platform) => onChange({ platform, cpuArch: archFor(platform) })}
          options={PLATFORMS}
          disabled={disabled}
        />
      </Field>
      <Field label="Engine" htmlFor="pf-engine">
        <EngineSelect
          id="pf-engine"
          value={value.engine ?? "mullvad"}
          onChange={(engine) => onChange({ engine: engine as Profile["engine"] })}
          disabled={disabled}
        />
      </Field>
      {value.engine === "custom" && (
        <div className="sm:col-span-2">
          <CustomExeField
            value={value.customExe ?? ""}
            onChange={(customExe) => onChange({ customExe })}
            disabled={disabled}
          />
        </div>
      )}
      {mullvad && (
        <p className="rounded-lg bg-foreground/5 px-3 py-2 text-xs text-pretty text-muted-foreground sm:col-span-2">
          Mullvad Browser keeps its stock fingerprint protection. The values below are stored and apply when this
          profile runs on Camoufox.
        </p>
      )}

      <Field label="User agent" htmlFor="pf-ua" className="sm:col-span-2">
        <AutoInput
          id="pf-ua"
          value={str("userAgent")}
          onChange={set("userAgent")}
          mono
          disabled={disabled}
          reroll={{
            label: "Generate a user agent for this platform",
            onClick: () => onChange({ userAgent: randomUserAgent(value.platform, value.engine) }),
          }}
        />
      </Field>

      <ModeField
        id="pf-webrtc"
        label="WebRTC"
        value={value.webrtc && WEBRTC_MODES.some((m) => m.value === value.webrtc) ? value.webrtc : "auto"}
        onChange={set("webrtc")}
        options={WEBRTC_MODES}
        disabled={disabled}
      />
      <Field label="Launch mode" htmlFor="pf-mode" hint={mullvad ? "Mullvad Browser launches directly." : undefined}>
        <SelectField
          id="pf-mode"
          value={mullvad ? "direct" : (value.launchMode ?? "direct")}
          onChange={(launchMode) => onChange({ launchMode: launchMode as Profile["launchMode"] })}
          options={[
            { value: "direct", label: "Direct" },
            { value: "playwright", label: "Automation (Playwright)" },
          ]}
          disabled={disabled || mullvad}
        />
      </Field>

      <ModeField id="pf-canvas" label="Canvas" value={value.canvasMode ?? "noise"} onChange={set("canvasMode")} hint={hint} disabled={disabled} />
      <ModeField id="pf-webgl" label="WebGL" value={value.webglMode ?? "noise"} onChange={set("webglMode")} hint={hint} disabled={disabled} />

      <Field label="WebGL vendor" htmlFor="pf-webglVendor">
        <AutoInput id="pf-webglVendor" value={str("webglVendor")} onChange={set("webglVendor")} disabled={disabled} />
      </Field>
      <Field label="WebGL renderer" htmlFor="pf-webglRenderer">
        <AutoInput id="pf-webglRenderer" value={str("webglRenderer")} onChange={set("webglRenderer")} disabled={disabled} />
      </Field>

      <ModeField
        id="pf-webgpu"
        label="WebGPU"
        value={value.webgpuMode ?? "real"}
        onChange={set("webgpuMode")}
        options={WEBGPU_MODES}
        disabled={disabled}
      />
      <ModeField
        id="pf-rects"
        label="Client Rects"
        value={value.clientRectsMode ?? "noise"}
        onChange={set("clientRectsMode")}
        hint={hint}
        disabled={disabled}
      />

      <ModeField id="pf-audio" label="Audio" value={value.audioMode ?? "noise"} onChange={set("audioMode")} hint={hint} disabled={disabled} />
      <Field label="Media devices" htmlFor="pf-media" hint="Microphones / speakers / cameras.">
        <SelectField
          id="pf-media"
          value={mediaPick}
          onChange={(pick) => {
            if (pick === CUSTOM) return setCustomMedia(true);
            setCustomMedia(false);
            onChange({ mediaDevices: pick });
          }}
          options={[...MEDIA_PRESETS.map((m) => ({ value: m, label: m })), { value: CUSTOM, label: "Custom" }]}
          disabled={disabled}
        />
        {mediaPick === CUSTOM && (
          <div className="grid grid-cols-3 gap-2 pt-1">
            {(
              [
                ["Mics", mics, 0],
                ["Speakers", speakers, 1],
                ["Cameras", cams, 2],
              ] as const
            ).map(([label, n, index]) => (
              <Input
                key={label}
                aria-label={label}
                variant="soft"
                type="number"
                min={0}
                max={16}
                value={n}
                disabled={disabled}
                onChange={(e) => {
                  const parts = [mics, speakers, cams];
                  parts[index] = Math.max(0, Math.min(16, Math.round(Number(e.target.value) || 0)));
                  onChange({ mediaDevices: parts.join("/") });
                }}
                className="tabular-nums"
              />
            ))}
          </div>
        )}
      </Field>

      <Field label="Screen" htmlFor="pf-screen" className="sm:col-span-2">
        <div className="grid gap-x-6 gap-y-2 sm:grid-cols-2">
          <SelectField
            id="pf-screen"
            value={showScreenInputs ? CUSTOM : screenPick}
            onChange={(pick) => {
              if (pick === CUSTOM) return setCustomScreen(true);
              setCustomScreen(false);
              const [w, h] = pick.split("x").map(Number);
              onChange({ screenW: w, screenH: h });
            }}
            options={[
              ...SCREEN_PRESETS.map((p) => ({ value: `${p.w}x${p.h}`, label: `${p.w} × ${p.h}` })),
              { value: CUSTOM, label: "Custom" },
            ]}
            disabled={disabled}
          />
          <div className="flex items-center gap-2">
            <Input
              aria-label="Screen width"
              variant="soft"
              type="number"
              min={640}
              max={7680}
              value={value.screenW ?? 1920}
              disabled={disabled}
              onChange={(e) => {
                setCustomScreen(true);
                onChange({ screenW: Math.round(Number(e.target.value)) || 0 });
              }}
              className="tabular-nums"
            />
            <span className="text-sm text-muted-foreground" aria-hidden="true">
              ×
            </span>
            <Input
              aria-label="Screen height"
              variant="soft"
              type="number"
              min={640}
              max={4320}
              value={value.screenH ?? 1080}
              disabled={disabled}
              onChange={(e) => {
                setCustomScreen(true);
                onChange({ screenH: Math.round(Number(e.target.value)) || 0 });
              }}
              className="tabular-nums"
            />
          </div>
        </div>
      </Field>

      <Field label="Timezone" htmlFor="pf-tz">
        <AutoInput id="pf-tz" value={str("timezone")} onChange={set("timezone")} placeholder="Auto (exit IP)" disabled={disabled} />
      </Field>
      <Field label="Language" htmlFor="pf-language">
        <AutoInput id="pf-language" value={str("language")} onChange={set("language")} disabled={disabled} />
      </Field>

      <ModeField
        id="pf-geo"
        label="Geolocation"
        value={value.geolocation ?? "auto"}
        onChange={(geolocation) => onChange({ geolocation: geolocation as Profile["geolocation"] })}
        options={GEOLOCATION_MODES}
        disabled={disabled}
      />
      {manualGeo ? (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Latitude" htmlFor="pf-lat">
            <Input
              id="pf-lat"
              variant="soft"
              type="number"
              step="any"
              min={-90}
              max={90}
              value={str("latitude")}
              onChange={(e) => onChange({ latitude: e.target.value })}
              placeholder="40.7128"
              aria-invalid={Math.abs(Number(str("latitude"))) > 90 || undefined}
              disabled={disabled}
              className="tabular-nums"
            />
          </Field>
          <Field label="Longitude" htmlFor="pf-lon">
            <Input
              id="pf-lon"
              variant="soft"
              type="number"
              step="any"
              min={-180}
              max={180}
              value={str("longitude")}
              onChange={(e) => onChange({ longitude: e.target.value })}
              placeholder="-74.0060"
              aria-invalid={Math.abs(Number(str("longitude"))) > 180 || undefined}
              disabled={disabled}
              className="tabular-nums"
            />
          </Field>
        </div>
      ) : (
        <div className="hidden sm:block" aria-hidden="true" />
      )}

      <Field label="CPU cores" htmlFor="pf-cpu">
        <AutoNumber id="pf-cpu" value={str("cpu")} onChange={set("cpu")} min={1} max={64} disabled={disabled} />
      </Field>
      <ModeField
        id="pf-arch"
        label="CPU architecture"
        value={value.cpuArch ?? "x86_64"}
        onChange={set("cpuArch")}
        options={CPU_ARCHS}
        disabled={disabled}
      />

      <Field label="Memory" htmlFor="pf-memory">
        <AutoNumber id="pf-memory" value={str("memory")} onChange={set("memory")} min={1} max={128} unit="GB" disabled={disabled} />
      </Field>
      <Field label="MAC address" htmlFor="pf-mac">
        <AutoInput
          id="pf-mac"
          value={str("mac")}
          onChange={set("mac")}
          mono
          disabled={disabled}
          reroll={{ label: "Random MAC address", onClick: () => onChange({ mac: randomMac() }) }}
        />
      </Field>

      <Field label="Device name" htmlFor="pf-deviceName">
        <AutoInput
          id="pf-deviceName"
          value={str("deviceName")}
          onChange={set("deviceName")}
          disabled={disabled}
          reroll={{
            label: "Random device name",
            onClick: () => onChange({ deviceName: randomDeviceName(value.platform) }),
          }}
        />
      </Field>
      <Field label="Do not track" htmlFor="pf-dnt">
        <div className="flex h-9 items-center justify-between gap-4 rounded-lg bg-foreground/5 px-3">
          <span className="text-sm text-muted-foreground">{value.dnt ? "On" : "Off"}</span>
          <AnimatedSwitch
            id="pf-dnt"
            checked={value.dnt ?? false}
            onCheckedChange={(dnt) => onChange({ dnt })}
            disabled={disabled}
          />
        </div>
      </Field>
    </div>
  );
}

export interface ResourceGlobals {
  ramCapMb: number;
  cpuCapPct: number;
  netKbps: number;
}

const RESOURCE_FIELDS = [
  { key: "ramCapMb", label: "RAM cap", unit: "MB", max: 8192, step: 256, icon: LuMemoryStick },
  { key: "cpuCapPct", label: "CPU cap", unit: "%", max: 100, step: 5, icon: LuCpu },
  { key: "netKbps", label: "Network limit", unit: "KB/s", max: 8192, step: 32, icon: LuGauge },
] as const;

/** "512 MB" or "Off", for a limit and its unit. */
export function formatLimit(value: number, unit: string) {
  return value > 0 ? `${value} ${unit}` : "Off";
}

/** Per-profile overrides of the global resource limits; 0 or empty inherits. */
export function ResourceFields({
  value,
  onChange,
  globals,
  disabled,
}: {
  value: Draft;
  onChange: Change;
  globals?: ResourceGlobals | null;
  disabled?: boolean;
}) {
  const chromium = engineFamily(value.engine) === "chromium";
  return (
    <div className="grid gap-4">
      <div className="grid gap-x-6 gap-y-4 sm:grid-cols-3">
        {RESOURCE_FIELDS.map((field) => {
          const own = Number(value[field.key] ?? 0) || 0;
          const inherited = globals?.[field.key] ?? 0;
          const Icon = field.icon;
          return (
            <Field
              key={field.key}
              label={
                <span className="flex w-full items-center gap-1.5">
                  <Icon className="size-3.5" />
                  {field.label}
                  <span className="ml-auto font-normal text-foreground tabular-nums" data-slot="resource-readout">
                    {formatLimit(own > 0 ? own : inherited, field.unit)}
                    {own === 0 && <span className="text-muted-foreground"> · inherit</span>}
                  </span>
                </span>
              }
              htmlFor={`pf-${field.key}`}
              hint={own > 0 ? "Overrides the global default." : "Empty or 0 inherits the global default."}
            >
              <div className="relative">
                <Input
                  id={`pf-${field.key}`}
                  variant="soft"
                  type="number"
                  inputMode="numeric"
                  min={0}
                  max={field.max}
                  step={field.step}
                  value={own > 0 ? own : ""}
                  placeholder="inherit"
                  disabled={disabled || (field.key === "netKbps" && !chromium && own === 0)}
                  onChange={(e) => {
                    const n = Math.max(0, Math.min(field.max, Math.round(Number(e.target.value) || 0)));
                    onChange({ [field.key]: n } as Draft);
                  }}
                  className="pr-12 tabular-nums"
                />
                <span className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-xs text-muted-foreground">
                  {field.unit}
                </span>
              </div>
              <input
                type="range"
                aria-label={`${field.label} slider`}
                min={0}
                max={field.max}
                step={field.step}
                value={own}
                disabled={disabled || (field.key === "netKbps" && !chromium)}
                onChange={(e) => onChange({ [field.key]: Number(e.target.value) } as Draft)}
                className="mt-2 h-1.5 w-full cursor-pointer accent-primary disabled:cursor-not-allowed disabled:opacity-50"
              />
            </Field>
          );
        })}
      </div>
      <p className="text-xs text-pretty text-muted-foreground">
        RAM and CPU are watched separately; while a profile is over a cap its browser priority is lowered (throttled), and
        restored once it drops back under. Profiles are never stopped by a cap.{" "}
        {chromium
          ? "Network throttling applies to this Chromium-based engine."
          : "Network throttling is Chromium-only (Chrome, Chromium, Brave); Firefox-family engines ignore it."}
      </p>
    </div>
  );
}
