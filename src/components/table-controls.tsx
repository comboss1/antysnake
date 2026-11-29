import { useState } from "react";
import { LuCheck, LuListFilter, LuSearch, LuX } from "react-icons/lu";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { Input } from "@/components/ui/input";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { useTranslation } from "@/i18n";
import { cn } from "@/lib/utils";

/**
 * Class names shared by the profile table and the management tables. The
 * shapes and tints live in `.data-table` (styles.css); these strip the base
 * table primitives' borders and row fills so they cannot paint under them.
 */
export const DATA_TABLE_CLASSES = {
  table: "data-table table-fixed",
  header: "sticky top-0 z-10 bg-background [&_tr]:border-0",
  headerRow: "border-0 hover:bg-transparent",
  head: "relative text-xs font-medium text-muted-foreground",
  row: "border-0 hover:bg-transparent data-[state=selected]:bg-transparent",
  cell: "py-0 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring",
} as const;

export type TableFilterValues = Record<string, string[]>;

export interface FilterFacet {
  id: string;
  label: string;
  options: { value: string; label: string; count: number }[];
}

export function TableFilterControls({
  query,
  onQueryChange,
  values,
  onValuesChange,
  facets,
  count,
  total,
  onReset,
  showSearch = true,
}: {
  query: string;
  onQueryChange: (value: string) => void;
  values: TableFilterValues;
  onValuesChange: (values: TableFilterValues) => void;
  facets: FilterFacet[];
  count: number;
  total: number;
  onReset: () => void;
  showSearch?: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const active =
    Object.values(values).some((items) => items.length > 0) || query.length > 0;
  return (
    <div
      data-slot="table-filters"
      className="flex min-w-0 flex-wrap items-center gap-1.5"
    >
      {showSearch && (
        <div className="relative">
          <LuSearch className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            variant="soft"
            aria-label={t("tables.search")}
            placeholder={t("tables.search")}
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            className="h-8 w-48 pl-8 text-xs md:text-xs"
          />
        </div>
      )}
      {facets.length > 0 && (
        <Popover open={open} onOpenChange={setOpen}>
          <PopoverTrigger asChild>
            <Button
              variant="soft"
              size="sm"
              className="h-8 gap-1.5 rounded-lg px-2.5 text-xs"
            >
              <LuListFilter className="size-3.5" />
              {t("tables.filters")}
            </Button>
          </PopoverTrigger>
          <PopoverContent align="start" className="w-72 p-0">
            <Command>
              <CommandInput placeholder={t("tables.findFilter")} />
              <CommandList>
                <CommandEmpty>{t("tables.noOptions")}</CommandEmpty>
                {facets.map((facet) => (
                  <CommandGroup key={facet.id} heading={facet.label}>
                    {facet.options.map((option) => {
                      const selected =
                        values[facet.id]?.includes(option.value) ?? false;
                      return (
                        <CommandItem
                          key={option.value}
                          value={`${facet.label} ${option.label}`}
                          aria-checked={selected}
                          onSelect={() =>
                            onValuesChange({
                              ...values,
                              [facet.id]: selected
                                ? values[facet.id].filter(
                                    (value) => value !== option.value,
                                  )
                                : [...(values[facet.id] ?? []), option.value],
                            })
                          }
                        >
                          <span
                            className={cn(
                              "grid size-4 place-items-center rounded-[4px] border border-foreground/25 transition-colors duration-100",
                              selected &&
                                "border-primary bg-primary text-primary-foreground",
                            )}
                          >
                            {selected && <LuCheck className="size-3" />}
                          </span>
                          <span className="flex-1 truncate">
                            {option.label}
                          </span>
                          <span className="text-xs text-muted-foreground tabular-nums">
                            {option.count}
                          </span>
                        </CommandItem>
                      );
                    })}
                  </CommandGroup>
                ))}
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      )}
      {facets.flatMap((facet) =>
        (values[facet.id] ?? []).map((value) => {
          const label =
            facet.options.find((option) => option.value === value)?.label ??
            value;
          return (
            <Button
              key={`${facet.id}:${value}`}
              variant="soft"
              size="sm"
              className="h-7 max-w-64 gap-1 rounded-full bg-primary/10 pr-2 pl-2.5 text-xs hover:bg-primary/12"
              aria-label={t("tables.removeFilter", {
                filter: `${facet.label}: ${label}`,
              })}
              onClick={() =>
                onValuesChange({
                  ...values,
                  [facet.id]: values[facet.id].filter((item) => item !== value),
                })
              }
            >
              <span className="truncate">
                <span className="text-muted-foreground">{facet.label}:</span>{" "}
                {label}
              </span>
              <LuX className="size-3 shrink-0 opacity-60" />
            </Button>
          );
        }),
      )}
      {active && (
        <Button
          variant="subtle"
          size="sm"
          className="h-7 rounded-lg px-2 text-xs"
          onClick={onReset}
        >
          {t("tables.clearFilters")}
        </Button>
      )}
      <span
        data-slot="table-result-count"
        role="status"
        className="px-1 text-xs whitespace-nowrap text-muted-foreground tabular-nums"
      >
        {t("tables.results", { shown: count, count: total })}
      </span>
    </div>
  );
}

function TableCheckboxSlot({ children }: { children: React.ReactNode }) {
  return <span className="flex items-center justify-center">{children}</span>;
}

/** Selects or clears every row on screen. */
export function TableSelectHeader({
  total,
  selected,
  onChange,
  withIcon = false,
}: {
  total: number;
  selected: number;
  onChange: (checked: boolean) => void;
  withIcon?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <TableCheckboxSlot>
      <span data-slot="table-selection" className="flex items-center gap-2.5">
        <Checkbox
          aria-label={t("common.aria.selectAll")}
          className="relative after:absolute after:-inset-2 after:content-['']"
          checked={
            selected > 0 && selected === total
              ? true
              : selected > 0
                ? "indeterminate"
                : false
          }
          disabled={!total}
          onCheckedChange={(checked) => onChange(checked === true)}
        />
        {withIcon && <span aria-hidden="true" className="size-4 shrink-0" />}
      </span>
    </TableCheckboxSlot>
  );
}

export function TableRowCheckbox({
  name,
  checked,
  onToggle,
  icon,
}: {
  name: string;
  checked: boolean;
  onToggle: (shiftKey: boolean) => void;
  icon?: React.ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <TableCheckboxSlot>
      <span data-slot="table-selection" className="flex items-center gap-2.5">
        <Checkbox
          aria-label={
            name ? t("tables.selectRowNamed", { name }) : t("common.aria.selectRow")
          }
          checked={checked}
          className="relative after:absolute after:-inset-2 after:content-['']"
          onClick={(event) => onToggle(event.shiftKey)}
        />
        {icon && (
          <span className="flex size-4 shrink-0 items-center justify-center">
            {icon}
          </span>
        )}
      </span>
    </TableCheckboxSlot>
  );
}
