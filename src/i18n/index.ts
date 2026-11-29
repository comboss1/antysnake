/**
 * Tiny stand-in for react-i18next: the ported Donut components call
 * `t("some.key")`, and this resolves the key against the English strings
 * (trimmed to the keys this app uses). Missing keys fall back to
 * `defaultValue` or the key's last segment.
 */
import en from "./locales/en.json";

type Dict = { [key: string]: string | Dict };
type Options = Record<string, unknown> & { defaultValue?: string };

const strings = en as unknown as Dict;

function lookup(key: string): string | undefined {
  let node: string | Dict | undefined = strings;
  for (const part of key.split(".")) {
    if (node === undefined || typeof node === "string") return undefined;
    node = node[part];
  }
  return typeof node === "string" ? node : undefined;
}

function humanize(key: string) {
  const last = key.split(".").pop() ?? key;
  const words = last.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function t(key: string, options?: Options): string {
  let text: string | undefined;
  if (options && typeof options.count === "number") {
    const plural = options.count === 1 ? "one" : "other";
    text = lookup(`${key}_${plural}`) ?? lookup(`${key}_other`);
  }
  text ??= lookup(key) ?? options?.defaultValue ?? humanize(key);
  if (!options) return text;
  return text.replace(/\{\{\s*(\w+)\s*\}\}/g, (match, name: string) =>
    name in options ? String(options[name]) : match,
  );
}

export type TFunction = typeof t;

const i18n = { t, language: "en", resolvedLanguage: "en" };

export function useTranslation() {
  return { t, i18n };
}

export default i18n;
