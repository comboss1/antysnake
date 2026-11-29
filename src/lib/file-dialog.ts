import { open } from "@tauri-apps/plugin-dialog";

const inShell = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * Picks one file through the native dialog. The browser preview has no
 * shell, so it falls back to typing a path.
 */
export async function pickFile(options: {
  title: string;
  filters?: { name: string; extensions: string[] }[];
}): Promise<string | null> {
  if (!inShell()) {
    const typed = window.prompt(`${options.title} (path):`);
    return typed?.trim() || null;
  }
  const picked = await open({ title: options.title, multiple: false, directory: false, filters: options.filters });
  return typeof picked === "string" ? picked : null;
}
