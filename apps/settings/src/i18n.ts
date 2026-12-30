import type { Language } from "./config";
import en from "./i18n/en.json";

export type Texts = typeof en;
export type ResolvedLanguage = Exclude<Language, "auto">;

// Keep English available if a local WebView asset fails. Other dictionaries
// stay compressed in the app bundle until the user chooses that language.
const LOADERS: Record<ResolvedLanguage, () => Promise<Texts>> = {
  en: async () => en,
  es: () => import("./i18n/es.json").then(({ default: texts }) => texts),
  fr: () => import("./i18n/fr.json").then(({ default: texts }) => texts),
  de: () => import("./i18n/de.json").then(({ default: texts }) => texts),
  zh: () => import("./i18n/zh.json").then(({ default: texts }) => texts),
  hi: () => import("./i18n/hi.json").then(({ default: texts }) => texts),
  ar: () => import("./i18n/ar.json").then(({ default: texts }) => texts),
  bn: () => import("./i18n/bn.json").then(({ default: texts }) => texts),
  pt: () => import("./i18n/pt.json").then(({ default: texts }) => texts),
  ru: () => import("./i18n/ru.json").then(({ default: texts }) => texts),
  ko: () => import("./i18n/ko.json").then(({ default: texts }) => texts),
  fa: () => import("./i18n/fa.json").then(({ default: texts }) => texts),
  "tr": () => import("./i18n/tr.json").then(({ default: texts }) => texts),
  "zh-TW": () => import("./i18n/zh-TW.json").then(({ default: texts }) => texts),
};
const loaded = new Map<ResolvedLanguage, Texts>([["en", en]]);
const loading = new Map<ResolvedLanguage, Promise<Texts>>();

/** Autonyms keep the language picker usable after an accidental selection. */
export const LANGUAGE_OPTIONS: readonly {
  value: ResolvedLanguage;
  label: string;
}[] = [
  { value: "en", label: "English" },
  { value: "es", label: "Español" },
  { value: "fr", label: "Français" },
  { value: "de", label: "Deutsch" },
  { value: "zh", label: "简体中文" },
  { value: "zh-TW", label: "繁體中文" },
  { value: "hi", label: "हिन्दी" },
  { value: "ar", label: "العربية" },
  { value: "bn", label: "বাংলা" },
  { value: "pt", label: "Português" },
  { value: "ru", label: "Русский" },
  { value: "ko", label: "한국어" },
  { value: "fa", label: "فارسی" },
  { value: "tr", label: "Türkçe" },
];

export function resolveLanguage(
  language: Language,
  systemLanguage: string,
): ResolvedLanguage {
  if (language !== "auto") return Object.hasOwn(LOADERS, language) ? language : "en";
  const normalized = systemLanguage.toLowerCase().replace("_", "-");
  if (normalized.startsWith("zh-tw") || normalized.startsWith("zh-hant") || normalized.startsWith("zh-hk") || normalized.startsWith("zh-mo")) {
    return "zh-TW";
  }
  const primary = normalized.split("-")[0];
  return Object.hasOwn(LOADERS, primary) ? primary as ResolvedLanguage : "en";
}

export function textsFor(language: ResolvedLanguage): Texts | undefined {
  return loaded.get(language);
}

export function loadTexts(language: ResolvedLanguage): Promise<Texts> {
  const cached = loaded.get(language);
  if (cached) return Promise.resolve(cached);
  const pending = loading.get(language);
  if (pending) return pending;
  const result = LOADERS[language]()
    .then((texts) => { loaded.set(language, texts); return texts; })
    .finally(() => loading.delete(language));
  loading.set(language, result);
  return result;
}
