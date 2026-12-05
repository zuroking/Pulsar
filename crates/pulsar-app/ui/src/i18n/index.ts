// Tiny i18n layer: JSON dictionaries, `data-i18n` attributes and t().

import en from "./en.json";
import ru from "./ru.json";

export type Language = "en" | "ru";

const dictionaries: Record<Language, Record<string, string>> = { en, ru };

let language: Language = "en";

/** The language the OS is set to, as a starting point on first launch. */
export function systemLanguage(): Language {
  return navigator.language.toLowerCase().startsWith("ru") ? "ru" : "en";
}

export function currentLanguage(): Language {
  return language;
}

/** Switch language and re-apply the static translations. */
export function setLanguage(next: Language): void {
  language = next;
  document.documentElement.lang = next;
  applyTranslations();
}

/** Translate a key; `vars` fills `{name}` placeholders. */
export function t(key: string, vars?: Record<string, string | number>): string {
  let value = dictionaries[language][key] ?? dictionaries.en[key] ?? key;
  if (vars) {
    for (const [name, replacement] of Object.entries(vars)) {
      value = value.replaceAll(`{${name}}`, String(replacement));
    }
  }
  return value;
}

/** Apply translations to every element carrying a data-i18n attribute. */
export function applyTranslations(root: ParentNode = document): void {
  for (const element of root.querySelectorAll<HTMLElement>("[data-i18n]")) {
    const key = element.dataset.i18n;
    if (key) {
      element.textContent = t(key);
    }
  }
  for (const element of root.querySelectorAll<HTMLElement>("[data-i18n-aria-label]")) {
    const key = element.dataset.i18nAriaLabel;
    if (key) {
      element.setAttribute("aria-label", t(key));
    }
  }
  for (const element of root.querySelectorAll<HTMLElement>("[data-i18n-placeholder]")) {
    const key = element.dataset.i18nPlaceholder;
    if (key) {
      element.setAttribute("placeholder", t(key));
    }
  }
}
