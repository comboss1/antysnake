import { AnimatePresence, motion } from "motion/react";
import { type ReactNode, useMemo, useState } from "react";
import { RowNameProvider } from "@/components/entity-page";
import {
  DATA_TABLE_CLASSES,
  type FilterFacet,
  TableFilterControls,
  type TableFilterValues,
  TableRowCheckbox,
  TableSelectHeader,
} from "@/components/table-controls";
import { Button } from "@/components/ui/button";
import { FadingScrollArea } from "@/components/ui/fading-scroll-area";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { useTranslation } from "@/i18n";
import { MOTION_DURATION, MOTION_EASE_OUT, MOTION_SPRING } from "@/lib/motion";
import { cn } from "@/lib/utils";

export interface ManagedColumn<T> {
  id: string;
  header: ReactNode;
  /** Fixed width in px; the column without one takes the rest. */
  size?: number;
  cell: (row: T) => ReactNode;
}

const ANIMATED_ROW_LIMIT = 60;

/**
 * Donut's ManagedDataTable without TanStack: filter bar, sticky tinted
 * header, rounded hover rows, optional selection column and an empty state
 * that takes the table's place while nothing exists.
 */
export function ManagedDataTable<T extends { id: string; name?: string }>({
  rows,
  columns,
  loading = false,
  empty,
  search,
  facets = [],
  filter,
  selection,
  onSelectionChange,
  rowClassName,
  rowHeight = 36,
}: {
  rows: T[];
  columns: ManagedColumn<T>[];
  loading?: boolean;
  empty?: ReactNode;
  /** The text a row is searched by; no search box without it. */
  search?: (row: T) => string;
  facets?: FilterFacet[];
  filter?: (row: T, values: TableFilterValues) => boolean;
  selection?: Set<string>;
  onSelectionChange?: (next: Set<string>) => void;
  rowClassName?: (row: T) => string | undefined;
  rowHeight?: number;
}) {
  const { t } = useTranslation();
  const motionAllowed = useMotionAllowed();
  const [query, setQuery] = useState("");
  const [values, setValues] = useState<TableFilterValues>({});
  const visible = useMemo(() => {
    const needle = query.trim().toLowerCase();
    return rows.filter(
      (row) =>
        (!needle || (search?.(row) ?? row.name ?? "").toLowerCase().includes(needle)) &&
        (!filter || filter(row, values)),
    );
  }, [rows, query, values, search, filter]);
  const reset = () => {
    setQuery("");
    setValues({});
  };
  const selectable = Boolean(selection && onSelectionChange);
  const selectedVisible = selection
    ? visible.filter((row) => selection.has(row.id)).length
    : 0;
  const animateRows = motionAllowed && visible.length <= ANIMATED_ROW_LIMIT;
  const columnCount = columns.length + (selectable ? 1 : 0);

  if (!loading && rows.length === 0 && empty)
    return <div className="flex min-h-0 flex-1 flex-col">{empty}</div>;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      {(search || facets.length > 0) && (
        <div className="flex flex-wrap items-start justify-between gap-2">
          <TableFilterControls
            query={query}
            onQueryChange={setQuery}
            values={values}
            onValuesChange={setValues}
            facets={facets}
            count={visible.length}
            total={rows.length}
            onReset={reset}
            showSearch={Boolean(search)}
          />
        </div>
      )}
      <div data-slot="table-surface" className="table-surface flex min-h-0 flex-1 flex-col rounded-xl bg-card p-1 ring-1 ring-border">
      <FadingScrollArea
        className={cn(
          "min-h-0 flex-1",
          selection && selection.size > 0 &&
            "pb-[calc(var(--table-action-bar-height,56px)+32px)]",
        )}
        style={{ "--scroll-fade-top-offset": "32px" } as React.CSSProperties}
      >
        <Table
          role="grid"
          aria-label={t("tables.dataTable")}
          className={cn(DATA_TABLE_CLASSES.table, "w-full")}
          containerClassName="overflow-visible"
        >
          <TableHeader className={DATA_TABLE_CLASSES.header}>
            <TableRow className={DATA_TABLE_CLASSES.headerRow}>
              {selectable && (
                <TableHead className={DATA_TABLE_CLASSES.head} style={{ width: 40 }}>
                  <TableSelectHeader
                    total={visible.length}
                    selected={selectedVisible}
                    onChange={(checked) => {
                      const next = new Set(selection);
                      for (const row of visible) {
                        if (checked) next.add(row.id);
                        else next.delete(row.id);
                      }
                      onSelectionChange?.(next);
                    }}
                  />
                </TableHead>
              )}
              {columns.map((column) => (
                <TableHead
                  key={column.id}
                  role="columnheader"
                  className={DATA_TABLE_CLASSES.head}
                  style={{ width: column.size }}
                >
                  {column.header}
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {loading ? (
              Array.from({ length: 5 }, (_, index) => (
                <TableRow key={`loading-${index}`} className={cn(DATA_TABLE_CLASSES.row)}>
                  <TableCell colSpan={columnCount} style={{ height: rowHeight }}>
                    <Skeleton
                      className="h-3"
                      style={{ width: `${66 - ((index * 13) % 30)}%` }}
                    />
                  </TableCell>
                </TableRow>
              ))
            ) : (
              <AnimatePresence initial={false}>
                {visible.map((row) => {
                  const selected = selection?.has(row.id) ?? false;
                  return (
                    <motion.tr
                      key={row.id}
                      data-slot="table-row"
                      role="row"
                      aria-selected={selected}
                      data-table-row={row.id}
                      data-state={selected ? "selected" : undefined}
                      className={cn(DATA_TABLE_CLASSES.row, rowClassName?.(row))}
                      style={{ height: rowHeight }}
                      layout={animateRows ? "position" : false}
                      initial={animateRows ? { opacity: 0.5 } : false}
                      animate={{ opacity: 1 }}
                      exit={{
                        opacity: 0,
                        transition: { duration: animateRows ? MOTION_DURATION.fast : 0 },
                      }}
                      transition={{
                        opacity: { duration: MOTION_DURATION.base, ease: MOTION_EASE_OUT },
                        layout: MOTION_SPRING.position,
                      }}
                    >
                      <RowNameProvider name={row.name ?? ""}>
                        {selectable && (
                          <TableCell className={cn(DATA_TABLE_CLASSES.cell, "relative")} style={{ width: 40 }}>
                            <TableRowCheckbox
                              name={row.name ?? ""}
                              checked={selected}
                              onToggle={() => {
                                const next = new Set(selection);
                                if (selected) next.delete(row.id);
                                else next.add(row.id);
                                onSelectionChange?.(next);
                              }}
                            />
                          </TableCell>
                        )}
                        {columns.map((column) => (
                          <TableCell
                            key={column.id}
                            role="gridcell"
                            className={cn(DATA_TABLE_CLASSES.cell, "relative max-w-0")}
                            style={{ width: column.size }}
                          >
                            {column.cell(row)}
                          </TableCell>
                        ))}
                      </RowNameProvider>
                    </motion.tr>
                  );
                })}
              </AnimatePresence>
            )}
            {!loading && visible.length === 0 && (
              <TableRow className={DATA_TABLE_CLASSES.row}>
                <TableCell
                  colSpan={columnCount}
                  className="py-12 text-center text-muted-foreground"
                >
                  <p>{t("tables.noResults")}</p>
                  <Button
                    variant="soft"
                    size="sm"
                    className="mt-3 rounded-lg"
                    onClick={reset}
                  >
                    {t("tables.clearFilters")}
                  </Button>
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </FadingScrollArea>
      </div>
    </div>
  );
}
