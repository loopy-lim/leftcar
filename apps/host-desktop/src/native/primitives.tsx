import { useState, type ComponentProps, type ReactNode } from "react";
import { Pressable, StyleSheet, Switch, Text, View } from "react-native";
import { desktopMetrics, type DesktopPalette } from "./theme";

// UniKit rounds text frames below the measured line; keep a small min-width slack so labels stay on one line.
export function FitText({
  slack = 2,
  style,
  children,
  onLayout,
  ...rest
}: ComponentProps<typeof Text> & { slack?: number }) {
  const [minWidth, setMinWidth] = useState<number | null>(null);
  return (
    <Text
      {...rest}
      style={[style, minWidth !== null ? { minWidth } : null]}
      onLayout={(event) => {
        onLayout?.(event);
        const width = event.nativeEvent.layout.width;
        if (minWidth === null || width > minWidth + 1) setMinWidth(width + slack);
      }}
    >
      {children}
    </Text>
  );
}

export type ButtonVariant = "primary" | "secondary" | "danger" | "ghost";
export type GlyphKind =
  | "stop"
  | "plus"
  | "refresh"
  | "check"
  | "close"
  | "control"
  | "link"
  | "shield"
  | "copy";

export function ActionGlyph({ kind, color }: { kind: GlyphKind; color: string }) {
  if (kind === "copy") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphCopyBackTop, { backgroundColor: color }]} />
        <View style={[styles.glyphCopyBackSide, { backgroundColor: color }]} />
        <View style={[styles.glyphCopyFront, { borderColor: color }]} />
      </View>
    );
  }
  if (kind === "stop") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphStop, { backgroundColor: color }]} />
      </View>
    );
  }
  if (kind === "plus") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphBarH, { backgroundColor: color }]} />
        <View style={[styles.glyphBarV, { backgroundColor: color }]} />
      </View>
    );
  }
  if (kind === "check") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphCheck, { borderColor: color }]} />
      </View>
    );
  }
  if (kind === "close") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphDiagA, { backgroundColor: color }]} />
        <View style={[styles.glyphDiagB, { backgroundColor: color }]} />
      </View>
    );
  }
  if (kind === "refresh") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphRing, { borderColor: color }]} />
      </View>
    );
  }
  if (kind === "shield") {
    return (
      <View style={styles.glyphBox} accessibilityElementsHidden>
        <View style={[styles.glyphShield, { borderColor: color }]} />
      </View>
    );
  }
  return (
    <View style={styles.glyphBox} accessibilityElementsHidden>
      <View style={[styles.glyphFrame, { borderColor: color }]} />
    </View>
  );
}

export function BrandMark({ palette }: { palette: DesktopPalette }) {
  return (
    <View style={styles.brandRow}>
      <View style={styles.markFrame} accessibilityElementsHidden>
        <View style={[styles.markBack, { borderColor: palette.muted }]} />
        <View style={[styles.markFront, { backgroundColor: palette.surface, borderColor: palette.muted }]} />
      </View>
      <FitText style={[styles.brandTitle, { color: palette.text }]}>Leftcar</FitText>
    </View>
  );
}

export function Card({
  palette,
  children,
  accent,
}: {
  palette: DesktopPalette;
  children: ReactNode;
  accent?: "default" | "live" | "warning" | "danger";
}) {
  const borderColor =
    accent === "live"
      ? palette.liveBorder
      : accent === "warning"
        ? palette.warning
        : accent === "danger"
          ? palette.danger
          : palette.border;
  const backgroundColor =
    accent === "live"
      ? palette.liveSubtle
      : accent === "warning"
        ? palette.warningSubtle
        : accent === "danger"
          ? palette.dangerSubtle
          : palette.surface;
  return <View style={[styles.card, { backgroundColor, borderColor }]}>{children}</View>;
}

export function Badge({
  label,
  palette,
  tone = "neutral",
}: {
  label: string;
  palette: DesktopPalette;
  tone?: "neutral" | "live" | "warning" | "danger";
}) {
  const backgroundColor =
    tone === "live"
      ? palette.liveSubtle
      : tone === "warning"
        ? palette.warningSubtle
        : tone === "danger"
          ? palette.dangerSubtle
          : palette.subtle;
  const color =
    tone === "live"
      ? palette.live
      : tone === "danger"
        ? palette.danger
        : palette.text;
  const borderColor =
    tone === "live"
      ? palette.liveBorder
      : tone === "warning"
        ? palette.warning
        : tone === "danger"
          ? palette.danger
          : palette.line;
  return (
    <View style={[styles.badge, { backgroundColor, borderColor }]}>
      <FitText style={[styles.badgeText, { color }]}>{label}</FitText>
    </View>
  );
}

function resolveButtonColors(variant: ButtonVariant, palette: DesktopPalette) {
  if (variant === "primary") {
    return { bg: palette.primary, fg: palette.primaryForeground, border: "transparent" };
  }
  if (variant === "danger") {
    return { bg: palette.dangerSubtle, fg: palette.danger, border: palette.danger };
  }
  if (variant === "ghost") {
    return { bg: "transparent", fg: palette.text, border: "transparent" };
  }
  return { bg: palette.subtle, fg: palette.text, border: palette.border };
}

type ActionButtonContent =
  | { label: string; glyph?: GlyphKind }
  | { label?: undefined; glyph: GlyphKind; accessibilityLabel: string };

export function ActionButton({
  label,
  onPress,
  palette,
  variant = "secondary",
  glyph,
  disabled = false,
  compact = false,
  accessibilityLabel,
}: {
  onPress: () => void;
  palette: DesktopPalette;
  variant?: ButtonVariant;
  disabled?: boolean;
  compact?: boolean;
  accessibilityLabel?: string;
} & ActionButtonContent) {
  const tone = resolveButtonColors(variant, palette);

  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={accessibilityLabel ?? label}
      accessibilityState={{ disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button,
        compact && styles.buttonCompact,
        {
          backgroundColor: tone.bg,
          borderColor: tone.border,
          opacity: disabled ? 0.5 : pressed ? 0.82 : 1,
        },
      ]}
    >
      <View style={styles.buttonContent}>
        {glyph ? <ActionGlyph kind={glyph} color={tone.fg} /> : null}
        {label ? (
          <FitText style={[styles.buttonText, compact && styles.buttonCompactText, { color: tone.fg }]}>
            {label}
          </FitText>
        ) : null}
      </View>
    </Pressable>
  );
}

export function InlineNotice({
  title,
  detail,
  palette,
  tone = "warning",
  actionLabel,
  actionGlyph,
  actionVariant,
  actionDisabled,
  onAction,
  actions,
}: {
  title: string;
  detail?: string;
  palette: DesktopPalette;
  tone?: "live" | "warning" | "danger";
  actionLabel?: string;
  actionGlyph?: GlyphKind;
  actionVariant?: ButtonVariant;
  actionDisabled?: boolean;
  onAction?: () => void;
  actions?: ReactNode;
}) {
  const accentColor =
    tone === "danger" ? palette.danger : tone === "live" ? palette.live : palette.warning;

  return (
    <View accessibilityRole="alert" accessibilityLiveRegion="polite">
      <Card palette={palette} accent={tone}>
        <View style={styles.noticeRow}>
          <View style={styles.noticeBody}>
            <View style={styles.noticeTitleRow}>
              <View style={[styles.noticeMarker, { backgroundColor: accentColor }]} accessibilityElementsHidden />
              <Text style={[styles.noticeTitle, { color: palette.text }]}>{title}</Text>
            </View>
            {detail ? <Text style={[styles.noticeDetail, { color: palette.muted }]}>{detail}</Text> : null}
          </View>
          {actions ?? (actionLabel && onAction ? (
            <ActionButton
              label={actionLabel}
              glyph={actionGlyph}
              onPress={onAction}
              disabled={actionDisabled}
              palette={palette}
              variant={actionVariant ?? "secondary"}
              compact
            />
          ) : null)}
        </View>
      </Card>
    </View>
  );
}

export function SettingToggleRow({
  title,
  description,
  value,
  disabled,
  error,
  retryLabel,
  onToggle,
  onRetry,
  palette,
}: {
  title: string;
  description: string;
  value: boolean;
  disabled: boolean;
  error: string | null;
  retryLabel: string;
  onToggle: () => void;
  onRetry: () => void;
  palette: DesktopPalette;
}) {
  return (
    <View style={[styles.settingRow, { borderBottomColor: palette.line }]}>
      <View style={styles.settingCopy}>
        <Text style={[styles.settingTitle, { color: palette.text }]}>{title}</Text>
        <Text style={[styles.settingDesc, { color: palette.muted }]}>{description}</Text>
        {error ? (
          <View style={styles.settingErrorRow}>
            <Text style={[styles.settingError, { color: palette.danger }]}>{error}</Text>
            <ActionButton label={retryLabel} glyph="refresh" onPress={onRetry} palette={palette} compact />
          </View>
        ) : null}
      </View>
      <Switch
        accessibilityLabel={title}
        disabled={disabled}
        value={value}
        onValueChange={onToggle}
        trackColor={{ false: palette.border, true: palette.primary }}
        thumbColor="#FFFFFF"
      />
    </View>
  );
}

const styles = StyleSheet.create({
  glyphBox: {
    width: 14,
    height: 14,
    alignItems: "center",
    justifyContent: "center",
    position: "relative",
  },
  glyphStop: { width: 9, height: 9, borderRadius: 2 },
  glyphCopyFront: {
    position: "absolute",
    left: 0,
    bottom: 0,
    width: 9,
    height: 10,
    borderWidth: 1.5,
    borderRadius: 2,
  },
  glyphCopyBackTop: { position: "absolute", top: 0, left: 5, right: 0, height: 1.5, borderRadius: 1 },
  glyphCopyBackSide: { position: "absolute", top: 0, right: 0, width: 1.5, height: 10, borderRadius: 1 },
  glyphBarH: { position: "absolute", width: 10, height: 2, borderRadius: 1 },
  glyphBarV: { position: "absolute", width: 2, height: 10, borderRadius: 1 },
  glyphCheck: {
    width: 9,
    height: 5,
    borderLeftWidth: 2,
    borderBottomWidth: 2,
    transform: [{ rotate: "-45deg" }, { translateY: -1 }],
  },
  glyphDiagA: {
    position: "absolute",
    width: 11,
    height: 2,
    borderRadius: 1,
    transform: [{ rotate: "45deg" }],
  },
  glyphDiagB: {
    position: "absolute",
    width: 11,
    height: 2,
    borderRadius: 1,
    transform: [{ rotate: "-45deg" }],
  },
  glyphRing: {
    width: 11,
    height: 11,
    borderRadius: 6,
    borderWidth: 2,
    borderTopColor: "transparent",
  },
  glyphShield: {
    width: 10,
    height: 11,
    borderWidth: 1.75,
    borderTopLeftRadius: 2,
    borderTopRightRadius: 2,
    borderBottomLeftRadius: 5,
    borderBottomRightRadius: 5,
  },
  glyphFrame: { width: 11, height: 9, borderWidth: 1.75, borderRadius: 2 },
  brandRow: { flexDirection: "row", alignItems: "center", gap: 10 },
  markFrame: { width: 28, height: 24, position: "relative" },
  markBack: {
    position: "absolute",
    top: 0,
    left: 0,
    width: 18,
    height: 14,
    borderRadius: 3,
    borderWidth: 1.5,
  },
  markFront: {
    position: "absolute",
    bottom: 0,
    right: 0,
    width: 18,
    height: 14,
    borderRadius: 3,
    borderWidth: 1.5,
  },
  brandTitle: { fontSize: 16, fontWeight: "700", lineHeight: 20 },
  card: { borderWidth: 1, borderRadius: desktopMetrics.cardRadius, padding: 16, gap: 12 },
  badge: {
    borderWidth: 1,
    borderRadius: 999,
    paddingHorizontal: 9,
    paddingVertical: 3,
  },
  badgeText: { fontSize: 12, fontWeight: "600", lineHeight: 16 },
  button: {
    minHeight: desktopMetrics.buttonMinHeight,
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderRadius: desktopMetrics.controlRadius,
    borderWidth: 1,
    alignItems: "center",
    justifyContent: "center",
  },
  buttonCompact: {
    minHeight: desktopMetrics.compactMinHeight,
    paddingHorizontal: 11,
    paddingVertical: 6,
  },
  buttonContent: { flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 7 },
  buttonText: { fontSize: 14, fontWeight: "600", lineHeight: 18 },
  buttonCompactText: { fontSize: 13, lineHeight: 16 },
  noticeRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  noticeBody: { flex: 1, minWidth: 180, gap: 4 },
  noticeTitleRow: { flexDirection: "row", alignItems: "center", gap: 8 },
  noticeMarker: { width: 8, height: 8, borderRadius: 4 },
  noticeTitle: { fontSize: 14, fontWeight: "700", lineHeight: 20, flex: 1 },
  noticeDetail: { fontSize: 13, lineHeight: 18 },
  settingRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 16,
    paddingVertical: 14,
    borderBottomWidth: 1,
  },
  settingCopy: { flex: 1, gap: 4 },
  settingTitle: { fontSize: 14, fontWeight: "600", lineHeight: 20 },
  settingDesc: { fontSize: 13, lineHeight: 18 },
  settingErrorRow: { flexDirection: "row", alignItems: "center", gap: 8, marginTop: 6, flexWrap: "wrap" },
  settingError: { fontSize: 12, lineHeight: 16, flex: 1 },
});
