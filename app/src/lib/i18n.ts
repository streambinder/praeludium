import de from "../locales/de.json";
import en from "../locales/en.json";
import es from "../locales/es.json";
import fr from "../locales/fr.json";
import it from "../locales/it.json";
import pt from "../locales/pt.json";

export const LANGS = ["it", "en", "de", "fr", "es", "pt"] as const;
export type Lang = (typeof LANGS)[number];
export type MessageKey = keyof typeof en;

type RawCatalog = Record<string, string | { one: string; other: string }>;

function flatten(raw: RawCatalog): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(raw)) {
    if (typeof value === "string") out[key] = value;
    else {
      out[`${key}.one`] = value.one;
      out[`${key}.other`] = value.other;
    }
  }
  return out;
}

const catalogs: Record<Lang, Record<string, string>> = {
  de: flatten(de as RawCatalog),
  en: flatten(en as RawCatalog),
  es: flatten(es as RawCatalog),
  fr: flatten(fr as RawCatalog),
  it: flatten(it as RawCatalog),
  pt: flatten(pt as RawCatalog),
};

let current: Lang = detect();
const listeners = new Set<() => void>();

function detect(): Lang {
  const primary = (navigator.language || "en").slice(0, 2).toLowerCase();
  return (LANGS as readonly string[]).includes(primary)
    ? (primary as Lang)
    : "en";
}

export function getLang(): Lang {
  return current;
}

export function setLang(lang: string): void {
  if (!(LANGS as readonly string[]).includes(lang)) return;
  if (lang === current) return;
  current = lang as Lang;
  document.documentElement.lang = current;
  for (const fn of listeners) fn();
}

export function subscribeLang(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** Translate with %s / %d positional substitution, as the catalogs use. */
export function t(key: MessageKey, ...args: (string | number)[]): string {
  let text = catalogs[current][key] ?? catalogs.en[key] ?? key;
  for (const arg of args) {
    text = text.replace(/%[sd]/, String(arg));
  }
  return text.replace(/%%/g, "%");
}

/** Plural form: catalog keys carry .one / .other suffixes. */
export function tn(
  key: string,
  n: number,
  ...args: (string | number)[]
): string {
  const form = n === 1 || (current === "fr" && n === 0) ? "one" : "other";
  return t(`${key}.${form}` as MessageKey, n, ...args);
}

export function fmtNum(value: number, digits = 1): string {
  return new Intl.NumberFormat(current, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  }).format(value);
}

export function fmtInt(value: number): string {
  return new Intl.NumberFormat(current).format(value);
}

export function fmtDate(iso: string): string {
  const date = new Date(`${iso}T12:00:00`);
  if (Number.isNaN(date.getTime())) return iso;
  return new Intl.DateTimeFormat(current, {
    day: "numeric",
    month: "short",
    year: "numeric",
  }).format(date);
}
