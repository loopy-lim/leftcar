import type { ReactNode } from "react";
import { Pressable, Text, View } from "react-native-web";

export function NativeAction({ label, icon, onPress, disabled = false, busy = false, secondary = false, accessibilityLabel, minHeight }: {
  label: string;
  icon?: ReactNode;
  onPress: () => void;
  disabled?: boolean;
  busy?: boolean;
  secondary?: boolean;
  accessibilityLabel?: string;
  minHeight?: number;
}) {
  const blocked = disabled || busy;
  const color = secondary ? "var(--ui-primary)" : "var(--ui-primary-foreground)";
  return (
    <Pressable
      {...{ role: "button" }}
      aria-label={accessibilityLabel ?? label}
      aria-busy={busy}
      aria-disabled={blocked}
      disabled={blocked}
      onPress={onPress}
      style={({ pressed, hovered }: { pressed: boolean; hovered?: boolean }) => ({
        backgroundColor: secondary ? (hovered && !blocked ? "var(--ui-hover)" : "transparent") : "var(--ui-primary)",
        borderColor: secondary ? "var(--ui-accent)" : "transparent",
        borderWidth: 1,
        borderRadius: 7,
        paddingHorizontal: 12,
        minHeight: minHeight ?? (secondary ? 34 : 40),
        maxWidth: "100%",
        justifyContent: "center",
        opacity: blocked ? 0.5 : pressed ? 0.8 : 1,
      })}
    >
      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 6 }}>
        {icon}
        <Text style={{ color, fontFamily: "inherit", fontWeight: "600", fontSize: 14, lineHeight: 20, flexShrink: 1, textAlign: "center" }}>{label}</Text>
      </View>
    </Pressable>
  );
}
