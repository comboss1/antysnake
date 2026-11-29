import { createContext, useCallback, useContext, useEffect, useState } from "react";
import { api } from "@/lib/api";

type Theme = "dark" | "light";

interface ThemeContextValue {
  theme: Theme;
  setTheme: (theme: Theme) => void;
}

const ThemeContext = createContext<ThemeContextValue>({ theme: "dark", setTheme: () => {} });

export function useTheme() {
  return useContext(ThemeContext);
}

function applyClassToHtml(theme: Theme) {
  const root = document.documentElement;
  root.classList.remove("light", "dark");
  root.classList.add(theme);
}

/** A short whole-page cross-fade instead of an abrupt palette jump. */
function withThemeTransition(apply: () => void) {
  const doc = document as Document & { startViewTransition?: (cb: () => void) => unknown };
  if (doc.startViewTransition && !window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    doc.startViewTransition(apply);
  } else apply();
}

export function CustomThemeProvider({ children }: { children: React.ReactNode }) {
  const [theme, setThemeState] = useState<Theme>("dark");

  useEffect(() => {
    let alive = true;
    api
      .settings()
      .then((settings) => {
        if (!alive) return;
        const next = settings?.theme === "light" ? "light" : "dark";
        setThemeState(next);
        applyClassToHtml(next);
      })
      .catch(() => applyClassToHtml("dark"));
    return () => {
      alive = false;
    };
  }, []);

  const setTheme = useCallback((next: Theme) => {
    setThemeState(next);
    withThemeTransition(() => applyClassToHtml(next));
    void api.setSetting("theme", next).catch(() => {});
  }, []);

  return <ThemeContext.Provider value={{ theme, setTheme }}>{children}</ThemeContext.Provider>;
}
