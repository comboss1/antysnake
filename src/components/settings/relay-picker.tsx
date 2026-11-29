import * as React from "react";
import { LuCheck, LuChevronsUpDown, LuKeyboard, LuList } from "react-icons/lu";
import { Button } from "@/components/ui/button";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import { FOCUS_RING } from "@/components/ui/focus-ring";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { api } from "@/lib/api";
import { cn } from "@/lib/utils";
import type { Relay } from "@/types";

/**
 * Picks the Mullvad relay the watchdog pins: a searchable list from the
 * backend's relay catalog, or a hostname typed by hand.
 */
export function RelayPicker({
  value,
  onPick,
}: {
  value: string;
  onPick: (relay: { host: string; city?: string }) => void;
}) {
  const [relays, setRelays] = React.useState<Relay[] | null>(null);
  const [open, setOpen] = React.useState(false);
  const [manual, setManual] = React.useState(false);
  const [typed, setTyped] = React.useState(value);

  React.useEffect(() => {
    let alive = true;
    api.relays().then(
      (list) => alive && setRelays(list ?? []),
      () => alive && setRelays([]),
    );
    return () => {
      alive = false;
    };
  }, []);
  React.useEffect(() => setTyped(value), [value]);

  const current = relays?.find((r) => r.host === value) ?? null;
  const countries = Array.from(new Set((relays ?? []).map((r) => r.country)));
  const commitTyped = () => {
    const host = typed.trim();
    if (host && host !== value) onPick({ host });
  };

  return (
    <div data-slot="relay-picker" className="flex items-center gap-1.5">
      {manual ? (
        <Input
          id="relay-pin"
          variant="soft"
          autoFocus
          className="h-8 w-60 font-mono text-xs md:text-xs"
          value={typed}
          placeholder="us-nyc-wg-003"
          spellCheck={false}
          onChange={(e) => setTyped(e.target.value)}
          onBlur={commitTyped}
          onKeyDown={(e) => e.key === "Enter" && commitTyped()}
        />
      ) : (
        <Popover open={open} onOpenChange={setOpen}>
          <PopoverTrigger asChild>
            <button
              id="relay-pin"
              type="button"
              role="combobox"
              aria-expanded={open}
              className={cn(
                "flex h-8 w-60 cursor-pointer items-center gap-2 rounded-lg bg-foreground/5 px-2.5 text-left text-xs transition-colors duration-100 hover:bg-foreground/8 aria-expanded:bg-foreground/8",
                FOCUS_RING,
              )}
            >
              <span className="min-w-0 flex-1 truncate">
                {value ? (
                  <>
                    <span className="font-mono">{value}</span>
                    {current && <span className="text-muted-foreground"> · {current.city}</span>}
                  </>
                ) : (
                  <span className="text-muted-foreground">Choose a relay</span>
                )}
              </span>
              <LuChevronsUpDown className="size-3.5 shrink-0 text-muted-foreground" />
            </button>
          </PopoverTrigger>
          <PopoverContent className="w-72 p-0" align="end">
            <Command>
              <CommandInput placeholder="Search city, country or host" />
              <CommandList className="max-h-72">
                <CommandEmpty>{relays === null ? "Loading relays…" : "No relay matches"}</CommandEmpty>
                {countries.map((country) => (
                  <CommandGroup key={country} heading={country}>
                    {(relays ?? [])
                      .filter((r) => r.country === country)
                      .map((relay) => (
                        <CommandItem
                          key={relay.host}
                          value={`${relay.host} ${relay.city} ${relay.country}`}
                          onSelect={() => {
                            setOpen(false);
                            if (relay.host !== value) onPick({ host: relay.host, city: relay.city });
                          }}
                        >
                          <LuCheck className={cn("size-3.5 shrink-0", relay.host === value ? "opacity-100" : "opacity-0")} />
                          <span className="min-w-0 flex-1 truncate">{relay.city}</span>
                          <span className="font-mono text-[11px] text-muted-foreground">{relay.host}</span>
                        </CommandItem>
                      ))}
                  </CommandGroup>
                ))}
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      )}
      <Button
        variant="subtle"
        size="sm"
        className="h-8 gap-1.5 rounded-lg px-2 text-xs"
        aria-pressed={manual}
        onClick={() => setManual((m) => !m)}
      >
        {manual ? <LuList className="size-3.5" /> : <LuKeyboard className="size-3.5" />}
        {manual ? "Pick from list" : "Type manually"}
      </Button>
    </div>
  );
}
