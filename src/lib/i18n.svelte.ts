// The interface's words in the person's language. The key is the English text itself, so
// English needs no dictionary and a missing translation shows English. `{name}` in a text is
// filled from `vars`; a text with `{n}` can have plural forms (`{ one, few, many, other }`,
// chosen by Intl.PluralRules). Each language is one file in ./i18n; check them all with
// `node scripts/i18n-check.mjs`.
import { prefs } from "./prefs.svelte";
import en from "./i18n/en";
import zhCN from "./i18n/zh-CN";
import zhTW from "./i18n/zh-TW";
import ja from "./i18n/ja";
import ko from "./i18n/ko";
import es from "./i18n/es";
import fr from "./i18n/fr";
import de from "./i18n/de";
import ptBR from "./i18n/pt-BR";
import ru from "./i18n/ru";

export type Entry = string | Partial<Record<Intl.LDMLPluralRule, string>>;
export type Dict = Record<string, Entry>;

/** Each language by its own name. */
export const LANGS = {
  en: "English",
  "zh-CN": "简体中文",
  "zh-TW": "繁體中文",
  ja: "日本語",
  ko: "한국어",
  es: "Español",
  fr: "Français",
  de: "Deutsch",
  "pt-BR": "Português (Brasil)",
  ru: "Русский",
} as const;
export type Lang = keyof typeof LANGS;

const DICTS: Record<Lang, Dict> = { en, "zh-CN": zhCN, "zh-TW": zhTW, ja, ko, es, fr, de, "pt-BR": ptBR, ru };
const plurals = new Map<string, Intl.PluralRules>();

export const lang = (): Lang => (prefs.p.lang in DICTS ? (prefs.p.lang as Lang) : "en");

export function t(text: string, vars?: Record<string, string | number>): string {
  const l = lang();
  let e: Entry = DICTS[l][text] ?? en[text] ?? text;
  if (typeof e !== "string") {
    const n = Number(vars?.n ?? 0);
    if (!plurals.has(l)) plurals.set(l, new Intl.PluralRules(l));
    e = e[plurals.get(l)!.select(n)] ?? e.other ?? text;
  }
  return vars ? e.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m)) : e;
}
