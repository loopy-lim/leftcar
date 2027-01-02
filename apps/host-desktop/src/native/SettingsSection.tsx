import { useCallback, useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import type { SupportedLanguage, ThemeMode, TranslationSchema } from "@leftcar/ui-tokens";
import type {
  ExperimentSettingsView,
  HostDesktopBridge,
  HostSettingsSnapshot,
} from "./bridge";
import { ActionButton, Card, InlineNotice, SettingToggleRow } from "./primitives";
import type { DesktopPalette } from "./theme";

type SettingKey = keyof HostSettingsSnapshot;

const COMMAND_MAP: Record<
  SettingKey,
  "set_clipboard_share" | "set_privacy_curtain" | "set_streaming_badge" | "set_wan_access"
> = {
  clipboardShare: "set_clipboard_share",
  privacyCurtain: "set_privacy_curtain",
  streamingBadge: "set_streaming_badge",
  wanAccess: "set_wan_access",
};

const INFLIGHT_OPTIONS: Array<{ key: string; value: number | null; labelKo: string; labelEn: string }> = [
  { key: "auto", value: null, labelKo: "기본", labelEn: "Default" },
  { key: "two", value: 2, labelKo: "2", labelEn: "2" },
  { key: "three", value: 3, labelKo: "3", labelEn: "3" },
];

function AppearanceCard({
  language,
  themeMode,
  t,
  palette,
  onToggleLanguage,
  onToggleTheme,
}: {
  language: SupportedLanguage;
  themeMode: ThemeMode;
  t: TranslationSchema;
  palette: DesktopPalette;
  onToggleLanguage: () => void;
  onToggleTheme: () => void;
}) {
  const themeDescription =
    themeMode === "dark"
      ? language === "ko"
        ? "다크 모드 사용 중"
        : "Dark theme active"
      : language === "ko"
        ? "라이트 모드 사용 중"
        : "Light theme active";
  const themeAction =
    themeMode === "dark"
      ? language === "ko"
        ? "라이트로 전환"
        : "Switch to Light"
      : language === "ko"
        ? "다크로 전환"
        : "Switch to Dark";

  return (
    <Card palette={palette}>
      <Text style={[styles.sectionTitle, { color: palette.text }]}>{t.host.viewSection}</Text>
      <View style={styles.prefRow}>
        <View style={styles.prefCopy}>
          <Text style={[styles.prefLabel, { color: palette.text }]}>
            {language === "ko" ? "표시 언어" : "Display language"}
          </Text>
          <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.viewLanguageHint}</Text>
        </View>
        <ActionButton
          label={language === "ko" ? "한국어 → English" : "English → 한국어"}
          onPress={onToggleLanguage}
          palette={palette}
          compact
        />
      </View>
      <View style={[styles.prefRow, styles.prefRowDivided, { borderTopColor: palette.line }]}>
        <View style={styles.prefCopy}>
          <Text style={[styles.prefLabel, { color: palette.text }]}>
            {language === "ko" ? "화면 테마" : "Appearance"}
          </Text>
          <Text style={[styles.subhead, { color: palette.muted }]}>{themeDescription}</Text>
        </View>
        <ActionButton label={themeAction} onPress={onToggleTheme} palette={palette} compact />
      </View>
    </Card>
  );
}

function ExperimentsCard({
  experiments,
  busy,
  error,
  language,
  palette,
  onUpdate,
}: {
  experiments: ExperimentSettingsView;
  busy: boolean;
  error: string | null;
  language: SupportedLanguage;
  palette: DesktopPalette;
  onUpdate: (next: ExperimentSettingsView) => void;
}) {
  return (
    <Card palette={palette}>
      <Text style={[styles.sectionTitle, { color: palette.text }]}>
        {language === "ko" ? "실험 기능" : "Experiments"}
      </Text>
      <SettingToggleRow
        title={language === "ko" ? "프레임 추적 로그" : "Frame trace diagnostics"}
        description={
          language === "ko"
            ? "다음 스트림부터 인코더 프레임 타이밍 추적을 기록합니다."
            : "Record per-frame encoder timing diagnostics on the next stream."
        }
        value={experiments.frameTrace}
        disabled={busy}
        error={error}
        retryLabel={language === "ko" ? "다시 시도" : "Retry"}
        onToggle={() => onUpdate({ ...experiments, frameTrace: !experiments.frameTrace })}
        onRetry={() => onUpdate(experiments)}
        palette={palette}
      />
      <View style={[styles.prefRow, styles.prefRowDivided, { borderTopColor: palette.line }]}>
        <View style={styles.prefCopy}>
          <Text style={[styles.prefLabel, { color: palette.text }]}>
            {language === "ko" ? "동시 인코딩 프레임 수" : "Max encode in-flight"}
          </Text>
          <Text style={[styles.subhead, { color: palette.muted }]}>
            {language === "ko"
              ? "다음 스트림부터 적용되는 인코더 파이프라인 깊이"
              : "Encoder pipeline depth applied to new streams"}
          </Text>
        </View>
        <View style={styles.optionRow}>
          {INFLIGHT_OPTIONS.map((option) => (
            <ActionButton
              key={option.key}
              label={language === "ko" ? option.labelKo : option.labelEn}
              onPress={() => onUpdate({ ...experiments, maxEncodeInFlight: option.value })}
              disabled={busy}
              palette={palette}
              variant={experiments.maxEncodeInFlight === option.value ? "primary" : "secondary"}
              compact
            />
          ))}
        </View>
      </View>
    </Card>
  );
}

export function SettingsSection({
  bridge,
  connected,
  language,
  themeMode,
  t,
  palette,
  onRefresh,
  onToggleLanguage,
  onToggleTheme,
}: {
  bridge: HostDesktopBridge;
  connected: boolean;
  language: SupportedLanguage;
  themeMode: ThemeMode;
  t: TranslationSchema;
  palette: DesktopPalette;
  onRefresh: () => void;
  onToggleLanguage: () => void;
  onToggleTheme: () => void;
}) {
  const [settings, setSettings] = useState<HostSettingsSnapshot | null>(null);
  const [experiments, setExperiments] = useState<ExperimentSettingsView | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<SettingKey | null>(null);
  const [busyExperiment, setBusyExperiment] = useState(false);
  const [experimentError, setExperimentError] = useState<string | null>(null);
  const [fieldErrors, setFieldErrors] = useState<Partial<Record<SettingKey, string>>>({});

  const loadSettings = useCallback(async () => {
    if (!connected) {
      setLoading(false);
      return;
    }
    setLoading(true);
    setLoadError(null);
    try {
      const [nextSettings, nextExperiments] = await Promise.all([
        bridge.loadSettings(),
        bridge.loadExperiments().catch(() => null),
      ]);
      setSettings(nextSettings);
      if (nextExperiments) setExperiments(nextExperiments);
    } catch (cause) {
      setLoadError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setLoading(false);
    }
  }, [bridge, connected]);

  useEffect(() => {
    void loadSettings();
  }, [loadSettings]);

  const handleToggle = async (key: SettingKey) => {
    if (!settings || busyKey) return;
    const nextValue = !settings[key];
    setBusyKey(key);
    setFieldErrors((prev) => ({ ...prev, [key]: undefined }));
    try {
      await bridge.setSetting(COMMAND_MAP[key], nextValue);
      setSettings((prev) => (prev ? { ...prev, [key]: nextValue } : prev));
    } catch (cause) {
      setFieldErrors((prev) => ({
        ...prev,
        [key]: String(cause instanceof Error ? cause.message : cause),
      }));
    } finally {
      setBusyKey(null);
    }
  };

  const handleUpdateExperiments = async (next: ExperimentSettingsView) => {
    setBusyExperiment(true);
    setExperimentError(null);
    try {
      const saved = await bridge.setExperiments(next);
      setExperiments(saved);
    } catch (cause) {
      setExperimentError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setBusyExperiment(false);
    }
  };

  const rows: Array<{ key: SettingKey; title: string; description: string }> = [
    { key: "clipboardShare", title: t.host.clipboardShareLabel, description: t.host.clipboardShareDesc },
    { key: "privacyCurtain", title: t.host.privacyCurtainLabel, description: t.host.privacyCurtainDesc },
    { key: "streamingBadge", title: t.host.streamingBadgeLabel, description: t.host.streamingBadgeDesc },
    { key: "wanAccess", title: t.host.wanAccessLabel, description: t.host.wanAccessDesc },
  ];

  return (
    <View style={styles.container}>
      <Text style={[styles.heading, { color: palette.text }]}>{t.host.settingsTitle}</Text>

      {loadError ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={t.host.settingsLoadError}
          detail={loadError}
          actionLabel={t.common.refresh}
          actionGlyph="refresh"
          onAction={loadSettings}
        />
      ) : null}

      {!connected ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={
            language === "ko" ? "호스트 서비스에 연결할 수 없습니다" : "Cannot reach the host service"
          }
          detail={
            language === "ko"
              ? "호스트 서비스(leftcar-hostd)에 연결된 뒤 보안 및 프라이버시 설정을 변경할 수 있습니다."
              : "Start the host service (leftcar-hostd) and retry to manage privacy settings."
          }
          actionLabel={language === "ko" ? "다시 시도" : "Retry"}
          actionGlyph="refresh"
          actionVariant="secondary"
          onAction={onRefresh}
        />
      ) : (
        <>
          <Card palette={palette}>
            <Text style={[styles.sectionTitle, { color: palette.text }]}>{t.host.privacySection}</Text>
            {loading && !settings ? (
              <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.checkingSettings}</Text>
            ) : (
              rows.map((row) => (
                <SettingToggleRow
                  key={row.key}
                  title={row.title}
                  description={row.description}
                  value={settings ? settings[row.key] : false}
                  disabled={!settings || busyKey !== null}
                  error={fieldErrors[row.key] ?? null}
                  retryLabel={language === "ko" ? "다시 시도" : "Retry"}
                  onToggle={() => {
                    void handleToggle(row.key);
                  }}
                  onRetry={() => {
                    void handleToggle(row.key);
                  }}
                  palette={palette}
                />
              ))
            )}
          </Card>

          {experiments ? (
            <ExperimentsCard
              experiments={experiments}
              busy={busyExperiment}
              error={experimentError}
              language={language}
              palette={palette}
              onUpdate={(next) => {
                void handleUpdateExperiments(next);
              }}
            />
          ) : null}
        </>
      )}

      <AppearanceCard
        language={language}
        themeMode={themeMode}
        t={t}
        palette={palette}
        onToggleLanguage={onToggleLanguage}
        onToggleTheme={onToggleTheme}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { gap: 16 },
  heading: { fontSize: 22, fontWeight: "700", lineHeight: 28 },
  subhead: { fontSize: 13, lineHeight: 18 },
  sectionTitle: { fontSize: 15, fontWeight: "700", lineHeight: 20 },
  prefRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  prefRowDivided: { paddingTop: 12, borderTopWidth: 1 },
  prefCopy: { flex: 1, minWidth: 180, gap: 2 },
  prefLabel: { fontSize: 14, fontWeight: "600", lineHeight: 20 },
  optionRow: { flexDirection: "row", alignItems: "center", gap: 6, flexWrap: "wrap" },
});
