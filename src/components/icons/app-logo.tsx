import { useState } from "react";
import { cn } from "@/lib/utils";

// Optional at build time: a missing file resolves to no URL instead of an error.
const LOGO_URL = Object.values(
  import.meta.glob<string>("../../assets/logo.png", { eager: true, query: "?url", import: "default" }),
)[0];

/** The AntySnake app icon; a lettered tile stands in when the bitmap is missing. */
export function AppLogo({ className }: { className?: string }) {
  const [failed, setFailed] = useState(false);
  if (LOGO_URL && !failed) {
    return (
      <img
        src={LOGO_URL}
        alt="AntySnake"
        draggable={false}
        onError={() => setFailed(true)}
        className={cn("size-6 shrink-0 rounded-md object-contain select-none", className)}
      />
    );
  }
  return (
    <span
      role="img"
      aria-label="AntySnake"
      className={cn(
        "grid size-6 shrink-0 place-items-center rounded-md bg-foreground text-[13px] leading-none font-semibold text-background select-none",
        className,
      )}
    >
      A
    </span>
  );
}
