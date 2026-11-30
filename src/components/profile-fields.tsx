/**
 * Form pieces shared by the create and detail dialogs, from Donut's
 * create-profile-dialog: soft fields with small muted labels, and option
 * pills that tint when set.
 */
import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import { motion } from "motion/react";
import { type ReactNode, useEffect, useRef } from "react";
import { LuFolderOpen } from "react-icons/lu";
import { EngineIcon } from "@/components/icons/engine-icon";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { useEngines } from "@/hooks/use-engines";
import { pickFile } from "@/lib/file-dialog";
import { isCatalogSite } from "@/lib/profile-meta";
import { MAIN_SITE_GROUPS } from "@/lib/sites";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { MOTION_SPRING } from "@/lib/motion";
import { cn } from "@/lib/utils";

export const FIELD_LABEL_CLASS = "text-xs font-medium text-muted-foreground";

export const STATUS_CLASS =
  "flex items-center gap-2 rounded-lg bg-foreground/5 px-3 py-2 text-xs text-muted-foreground";

export function Field({
  label,
  htmlFor,
  hint,
  children,
  className,
}: {
  label: ReactNode;
  htmlFor?: string;
  hint?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("min-w-0 space-y-1.5", className)}>
      <Label htmlFor={htmlFor} className={FIELD_LABEL_CLASS}>
        {label}
      </Label>
      {children}
      {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
    </div>
  );
}

const EMPTY_VALUE = "__empty__";

export function SelectField({
  id,
  value,
  onChange,
  options,
  disabled,
  placeholder,
}: {
  id?: string;
  value: string;
  onChange: (value: string) => void;
  options: { value: string; label: ReactNode }[];
  disabled?: boolean;
  placeholder?: string;
}) {
  return (
    <Select
      value={value === "" ? EMPTY_VALUE : value}
      onValueChange={(next) => onChange(next === EMPTY_VALUE ? "" : next)}
      disabled={disabled}
    >
      <SelectTrigger id={id} variant="soft" className="w-full">
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem
            key={option.value || EMPTY_VALUE}
            value={option.value === "" ? EMPTY_VALUE : option.value}
          >
            {option.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/** The picker value that stands for a site outside the catalog. */
export const OTHER_SITE = "__other__";

/** Catalog id for the picker: anything outside the catalog reads as "Other…". */
export function sitePickerValue(value: string | undefined): string {
  if (!value) return "none";
  return isCatalogSite(value) ? value : OTHER_SITE;
}

/**
 * The main-website picker: the site catalog in its groups (General, Social,
 * Crypto exchanges), then "Other…" for a free address.
 */
export function SiteSelect({
  id,
  value,
  onChange,
  disabled,
  includeNone = true,
  allowOther = true,
}: {
  id?: string;
  value: string | undefined;
  onChange: (value: string) => void;
  disabled?: boolean;
  includeNone?: boolean;
  allowOther?: boolean;
}) {
  return (
    <Select value={sitePickerValue(value)} onValueChange={onChange} disabled={disabled}>
      <SelectTrigger id={id} variant="soft" className="w-full">
        <SelectValue />
      </SelectTrigger>
      <SelectContent className="max-h-80">
        {MAIN_SITE_GROUPS.map((group, index) => (
          <SelectGroup key={group.group}>
            {index > 0 && <SelectSeparator />}
            <SelectLabel>{group.group}</SelectLabel>
            {group.items
              .filter((item) => includeNone || item.id !== "none")
              .map((item) => (
                <SelectItem key={item.id} value={item.id}>
                  {item.label}
                </SelectItem>
              ))}
          </SelectGroup>
        ))}
        {allowOther && (
          <>
            <SelectSeparator />
            <SelectItem value={OTHER_SITE}>Other…</SelectItem>
          </>
        )}
      </SelectContent>
    </Select>
  );
}

/** Every engine; the ones the backend cannot find are listed but disabled. */
export function EngineSelect({
  id,
  value,
  onChange,
  disabled,
}: {
  id?: string;
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  const engines = useEngines();
  return (
    <Select value={value} onValueChange={onChange} disabled={disabled}>
      <SelectTrigger id={id} variant="soft" className="w-full">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {engines.map((engine) => (
          <SelectItem key={engine.id} value={engine.id} disabled={!engine.available}>
            <EngineIcon engine={engine.id} className="size-3.5 text-muted-foreground" />
            <span>{engine.label}</span>
            {!engine.available && (
              <span className="ml-1 text-[11px] text-muted-foreground">not installed</span>
            )}
            {engine.managed && !engine.provisioned && (
              <span className="ml-1 text-[11px] text-muted-foreground">downloads on first launch</span>
            )}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/** Path to the browser binary for the "custom" engine, typed or browsed. */
export function CustomExeField({
  value,
  onChange,
  disabled,
}: {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
}) {
  return (
    <Field label="Custom executable" htmlFor="pf-custom-exe" hint="A Firefox- or Chromium-based browser binary.">
      <div className="flex gap-2">
        <Input
          id="pf-custom-exe"
          variant="soft"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          placeholder={"C:\\Program Files\\Browser\\browser.exe"}
          spellCheck={false}
          disabled={disabled}
          className="font-mono text-xs md:text-xs"
        />
        <Button
          type="button"
          variant="soft"
          className="h-9 shrink-0 gap-1.5 rounded-lg"
          disabled={disabled}
          onClick={async () => {
            const path = await pickFile({
              title: "Choose a browser executable",
              filters: [{ name: "Executable", extensions: ["exe", "app", "AppImage", "*"] }],
            }).catch(() => null);
            if (path) onChange(path);
          }}
        >
          <LuFolderOpen className="size-3.5" />
          Browse
        </Button>
      </div>
    </Field>
  );
}

export function optionPill(on: boolean) {
  return cn(
    "inline-flex h-8 max-w-full min-w-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-sm font-medium select-none transition-[background-color,color,box-shadow,transform] duration-150 ease-[var(--ease-out)] active:scale-[0.97] disabled:pointer-events-none disabled:opacity-50 motion-reduce:active:scale-100 [&_svg]:size-3.5 [&_svg]:shrink-0",
    FOCUS_RING,
    on
      ? "bg-primary/10 text-foreground [&_svg]:text-primary-text"
      : "bg-foreground/5 text-muted-foreground hover:bg-foreground/8 hover:text-foreground",
  );
}

/**
 * False on the first render, true after it. A pill's parts spring when their
 * option changes, never as the dialog opens.
 */
function useMounted() {
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
  }, []);
  return mounted.current;
}

/** A pill's icon springs in whenever the option it marks changes state. */
export function PillIcon({
  on,
  animate,
  children,
}: {
  on: boolean;
  animate: boolean;
  children: ReactNode;
}) {
  const mounted = useMounted();
  return (
    <motion.span
      key={String(on)}
      aria-hidden="true"
      className="inline-flex"
      initial={animate && mounted ? { scale: 0.4, rotate: on ? -24 : 24 } : false}
      animate={{ scale: 1, rotate: 0 }}
      transition={MOTION_SPRING.snappy}
    >
      {children}
    </motion.span>
  );
}

/** The chosen value's name, which rises into place when it changes. */
export function PillLabel({
  id,
  label,
  animate,
}: {
  id?: string;
  label: string;
  animate: boolean;
}) {
  const mounted = useMounted();
  return (
    <motion.span
      key={label}
      id={id}
      className="min-w-0 truncate"
      initial={animate && mounted ? { y: 4 } : false}
      animate={{ y: 0 }}
      transition={MOTION_SPRING.page}
    >
      {label}
    </motion.span>
  );
}

/**
 * An on/off option drawn as a pill. It is a real checkbox underneath, so it
 * keeps the checkbox role, state and keyboard behavior.
 */
export function OptionToggle({
  id,
  checked,
  onCheckedChange,
  disabled,
  animate,
  icon,
  label,
  hint,
}: {
  id: string;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
  animate: boolean;
  icon: ReactNode;
  label: string;
  hint: string;
}) {
  return (
    <Tooltip delayDuration={600}>
      <TooltipTrigger asChild>
        <CheckboxPrimitive.Root
          id={id}
          checked={checked}
          onCheckedChange={(state) => onCheckedChange(state === true)}
          disabled={disabled}
          className={cn(optionPill(checked), "shrink-0 grow justify-center")}
        >
          <PillIcon on={checked} animate={animate}>
            {icon}
          </PillIcon>
          <span className="truncate">{label}</span>
        </CheckboxPrimitive.Root>
      </TooltipTrigger>
      <TooltipContent side="top" sideOffset={6} className="max-w-72">
        {hint}
      </TooltipContent>
    </Tooltip>
  );
}
