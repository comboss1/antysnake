import type { ReactNode } from "react";

/**
 * Donut renders its management pages as dialogs in `subPage` mode: an in-flow
 * page with 12px padding that never scrolls itself. Same box, no dialog.
 */
export function SubPage({ children, slot }: { children: ReactNode; slot?: string }) {
  return (
    <div
      data-slot="sub-page"
      data-page={slot}
      data-sub-page="true"
      className="@container"
      style={{
        position: "relative",
        display: "flex",
        flexDirection: "column",
        flex: "1 1 0%",
        minHeight: 0,
        width: "100%",
        height: "100%",
        padding: 12,
        gap: 12,
        overflow: "hidden",
        background: "var(--background)",
      }}
    >
      {children}
    </div>
  );
}
