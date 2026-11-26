import { translations, type TranslationSchema } from "./i18n";

const keys = {
  common: ["close", "languageTitle", "open", "refresh", "retry", "stop"] satisfies readonly (keyof TranslationSchema["common"])[],
  viewer: [
    "activeStreamsSection", "btnConnectAction", "btnSettings", "connectedHostLabel", "connectingToHost", "currentlyStreaming",
    "deviceLabel", "displaysSectionTitle", "emptyDisplays", "errConnectFailed", "errGeneric", "errHostTimeout", "errUnauthorized",
    "navCatalog", "openingScreen", "pairingBusy", "pairingRequiredDesc", "pairingRequiredTitle", "primaryDisplay", "qrApprovalWaitDesc",
    "searchingDisplays", "secondaryDisplay", "settingsTitle", "standbyBadge", "streamStopFailed",
  ] satisfies readonly (keyof TranslationSchema["viewer"])[],
  guest: ["catalogOnlyNotice", "grantPendingDesc", "grantPendingTitle", "hostKeyResetNotice"] satisfies readonly (keyof TranslationSchema["guest"])[],
};

export function renderNshCopy(): string {
  const copy: Record<"ko" | "en", Record<string, Record<string, string>>> = { ko: {}, en: {} };
  for (const [group, groupKeys] of Object.entries(keys)) {
    for (const language of ["ko", "en"] as const) {
      copy[language][group] = Object.fromEntries(
        groupKeys.map((key) => [key, (translations[language][group as keyof TranslationSchema] as Record<string, string>)[key]]),
      );
    }
  }
  return `export const copy = ${JSON.stringify(copy, null, 2)} as const;\n`;
}
