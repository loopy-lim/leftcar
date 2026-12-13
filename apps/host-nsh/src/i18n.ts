import { computed, signal, Storage } from "nsh";
import {
  getTranslation,
  interpolate,
  type SupportedLanguage,
  type TranslationSchema,
} from "../../../packages/ui-tokens/src/i18n";

const LANG_KEY = "leftcar.nsh.language";

export const language = signal<SupportedLanguage>("ko");
export const t = computed<TranslationSchema>(() => getTranslation(language()));

export async function initLanguage(): Promise<SupportedLanguage> {
  try {
    const saved = await Storage.getItem(LANG_KEY);
    if (saved === "ko" || saved === "en") {
      language.set(saved);
    }
  } catch {
    // Storage unavailable in restricted/headless runs; keep default.
  }
  return language();
}

export function toggleLanguage(): SupportedLanguage {
  const next: SupportedLanguage = language() === "ko" ? "en" : "ko";
  language.set(next);
  void Storage.setItem(LANG_KEY, next).catch(() => undefined);
  return next;
}

export { interpolate, type SupportedLanguage, type TranslationSchema };
