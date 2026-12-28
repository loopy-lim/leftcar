import type { ViewStyle } from "react-native-web";

export const row = {
  flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8,
} satisfies ViewStyle;

export const body = {
  fontFamily: "inherit", fontSize: 14, lineHeight: 20, color: "var(--ui-ink)",
  overflowWrap: "anywhere", maxWidth: "100%",
} as const;
export const muted = { ...body, color: "var(--ui-muted-foreground)" };
export const caption = { ...muted, fontSize: 12, lineHeight: 16 };
export const code = { ...caption, fontFamily: "var(--font-mono)", fontVariant: ["tabular-nums" as const] };
