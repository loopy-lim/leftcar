import { useState } from "react";
import { StyleSheet, Switch, Text, View } from "react-native";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import { formatHostAddress } from "../hostState";
import type { SessionRow } from "../sessionTypes";
import type { TerminationNotice } from "../streamTermination";
import type {
  HostDashboardSnapshot,
  HostSourceView,
  ShareQueueEntryView,
} from "./bridge";
import { ActionButton, Badge, Card, FitText, InlineNotice } from "./primitives";
import type { DesktopPalette } from "./theme";

const QUALITY_PRESETS: Array<{ key: string; value: number | null; labelKo: string; labelEn: string }> = [
  { key: "auto", value: null, labelKo: "자동", labelEn: "Auto" },
  { key: "q50", value: 0.5, labelKo: "50%", labelEn: "50%" },
  { key: "q35", value: 0.35, labelKo: "35%", labelEn: "35%" },
  { key: "q25", value: 0.25, labelKo: "25%", labelEn: "25%" },
];

function formatShareSize(size: number): string {
  if (size >= 1024 * 1024) return `${(size / (1024 * 1024)).toFixed(1)} MB`;
  if (size >= 1024) return `${Math.max(1, Math.round(size / 1024))} KB`;
  return `${size} B`;
}

function SessionDiagnosticsPanel({
  session,
  busy,
  language,
  t,
  palette,
  onSetQuality,
}: {
  session: SessionRow;
  busy: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onSetQuality: (quality: number | null) => void;
}) {
  const transportLabel =
    session.mediaTransport === "usb"
      ? t.host.cableUsb
      : session.mediaTransport === "udp"
        ? t.host.wifiWireless
        : t.host.unknownTransport;
  const dropped = session.dropped ?? 0;

  return (
    <View style={[styles.diagBox, { backgroundColor: palette.subtle, borderColor: palette.line }]}>
      <View style={styles.diagMetaRow}>
        <FitText style={[styles.diagMeta, { color: palette.muted }]}>
          {`${language === "ko" ? "전송" : "Transport"}: ${transportLabel}`}
        </FitText>
        <FitText style={[styles.diagMeta, { color: dropped > 0 ? palette.warning : palette.muted }]}>
          {`${language === "ko" ? "드롭" : "Dropped"}: ${dropped}`}
        </FitText>
      </View>
      <View style={styles.qualityRow}>
        <Text style={[styles.diagLabel, { color: palette.text }]}>
          {t.host.inspector.manualQualityCeilingLabel}
        </Text>
        <View style={styles.actionRow}>
          {QUALITY_PRESETS.map((preset) => {
            const active =
              preset.value === null
                ? session.qualityOverride == null
                : session.qualityOverride != null &&
                  Math.abs(session.qualityOverride - preset.value) < 0.03;
            return (
              <ActionButton
                key={preset.key}
                label={language === "ko" ? preset.labelKo : preset.labelEn}
                onPress={() => onSetQuality(preset.value)}
                disabled={busy || session.state !== "running"}
                palette={palette}
                variant={active ? "primary" : "secondary"}
                compact
              />
            );
          })}
        </View>
      </View>
    </View>
  );
}

function SessionItemCard({
  session,
  inputRequested,
  busy,
  confirming,
  language,
  t,
  palette,
  onToggleInput,
  onSetQuality,
  onRequestStop,
  onCancelStop,
  onConfirmStop,
}: {
  session: SessionRow;
  inputRequested: boolean;
  busy: boolean;
  confirming: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onToggleInput: () => void;
  onSetQuality: (quality: number | null) => void;
  onRequestStop: () => void;
  onCancelStop: () => void;
  onConfirmStop: () => void;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const inputMetric = session.inputEnabled
    ? `${Math.round(session.inputRateHz)} Hz`
    : language === "ko"
      ? "보기 전용"
      : "View only";
  const peerLabel = session.deviceName
    ? `${session.deviceName} · ${session.viewerAddr}`
    : session.viewerAddr;

  return (
    <Card palette={palette} accent="live">
      <View style={styles.sessionTop}>
        <View style={styles.sessionCopy}>
          <Text style={[styles.sessionName, { color: palette.text }]}>{session.sourceName}</Text>
          <Text style={[styles.sessionMeta, { color: palette.muted }]}>{peerLabel}</Text>
        </View>
        <Badge label={t.host.liveBadge} tone="live" palette={palette} />
      </View>

      <View style={[styles.metricsBar, { borderTopColor: palette.line }]}>
        <FitText style={[styles.metricItem, { color: palette.text }]}>{`${Math.round(session.fps)} fps`}</FitText>
        <FitText style={[styles.metricItem, { color: palette.text }]}>{`${Math.round(session.kbps)} kbps`}</FitText>
        <FitText style={[styles.metricItem, { color: palette.muted }]}>{inputMetric}</FitText>
      </View>

      <View style={styles.actionRow}>
        {inputRequested && !session.inputEnabled ? (
          <Badge label={t.host.remoteInputRequestedBadge} tone="warning" palette={palette} />
        ) : null}
        <ActionButton
          label={session.inputEnabled ? t.host.remoteInputAllowed : t.host.remoteInputOff}
          glyph="control"
          onPress={onToggleInput}
          disabled={busy}
          palette={palette}
          variant={inputRequested && !session.inputEnabled ? "primary" : "secondary"}
          compact
        />
        <ActionButton
          label={showDetails ? t.host.hideMetrics : language === "ko" ? "화질 · 상세" : "Quality"}
          onPress={() => setShowDetails((prev) => !prev)}
          palette={palette}
          variant="ghost"
          compact
        />
        {confirming ? (
          <View style={styles.confirmRow}>
            <ActionButton
              label={t.host.btnKeepStreaming}
              onPress={onCancelStop}
              disabled={busy}
              palette={palette}
              compact
            />
            <ActionButton
              label={t.host.btnConfirmStop}
              glyph="stop"
              accessibilityLabel={`${t.host.btnConfirmStop}: ${session.sourceName}`}
              onPress={onConfirmStop}
              disabled={busy}
              palette={palette}
              variant="danger"
              compact
            />
          </View>
        ) : (
          <ActionButton
            label={t.host.stopShare}
            glyph="stop"
            accessibilityLabel={`${t.host.stopShare}: ${session.sourceName}`}
            onPress={onRequestStop}
            disabled={busy}
            palette={palette}
            variant="danger"
            compact
          />
        )}
      </View>

      {showDetails ? (
        <SessionDiagnosticsPanel
          session={session}
          busy={busy}
          language={language}
          t={t}
          palette={palette}
          onSetQuality={onSetQuality}
        />
      ) : null}
    </Card>
  );
}

function IdleHostCard({
  pairedCount,
  connectedCount,
  hostAddress,
  language,
  t,
  palette,
  onOpenPairing,
}: {
  pairedCount: number;
  connectedCount: number;
  hostAddress: string | null;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onOpenPairing: () => void;
}) {
  const [showAddress, setShowAddress] = useState(false);
  const title =
    connectedCount > 0
      ? t.host.idleConnectedTitle
      : pairedCount > 0
        ? t.host.idlePairedTitle
        : t.host.idleTitle;
  const description =
    connectedCount > 0
      ? t.host.idleConnectedDesc
      : pairedCount > 0
        ? t.host.idlePairedDesc
        : t.host.idleDesc;

  return (
    <Card palette={palette}>
      <Text style={[styles.cardHeading, { color: palette.text }]}>{title}</Text>
      <Text style={[styles.cardBody, { color: palette.muted }]}>{description}</Text>
      <View style={styles.actionRow}>
        <ActionButton
          label={t.host.btnCreatePairing}
          glyph="plus"
          onPress={onOpenPairing}
          palette={palette}
          variant="primary"
        />
        {hostAddress ? (
          <ActionButton
            label={
              showAddress
                ? language === "ko"
                  ? "주소 숨기기"
                  : "Hide address"
                : t.host.computerAddressLabel.replace(/:$/, "")
            }
            onPress={() => setShowAddress((prev) => !prev)}
            palette={palette}
            variant="ghost"
          />
        ) : null}
      </View>
      {showAddress && hostAddress ? (
        <View style={[styles.addressBox, { backgroundColor: palette.subtle, borderColor: palette.line }]}>
          <Text style={[styles.addressCode, { color: palette.text }]} selectable>
            {hostAddress}
          </Text>
          <Text style={[styles.addressHint, { color: palette.muted }]}>{t.host.remoteReadyDesc}</Text>
        </View>
      ) : null}
    </Card>
  );
}

function FileShareCard({
  enabled,
  queue,
  busy,
  rejected,
  language,
  t,
  palette,
  onToggle,
  onAddFiles,
  onRemoveFile,
  onDismissRejected,
}: {
  enabled: boolean;
  queue: ShareQueueEntryView[];
  busy: boolean;
  rejected: Array<{ name: string; reason: string }>;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onToggle: (next: boolean) => void;
  onAddFiles: () => void;
  onRemoveFile: (queueId: string) => void;
  onDismissRejected: () => void;
}) {
  return (
    <Card palette={palette}>
      <View style={styles.fileHeader}>
        <View style={styles.fileCopy}>
          <Text style={[styles.sectionTitle, { color: palette.text }]}>{t.host.fileShareSection}</Text>
          <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.fileShareHint}</Text>
        </View>
        <Switch
          value={enabled}
          onValueChange={onToggle}
          disabled={busy}
          accessibilityLabel={t.host.fileShareSection}
          trackColor={{ false: palette.border, true: palette.primary }}
          thumbColor={palette.surface}
        />
      </View>

      {rejected.length > 0 ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={t.host.fileShareRejected}
          detail={rejected.map((item) => `${item.name}: ${item.reason}`).join(" · ")}
          actionLabel={t.common.close}
          onAction={onDismissRejected}
        />
      ) : null}

      {enabled ? (
        <View style={styles.sourceList}>
          <View style={styles.actionRow}>
            <ActionButton
              label={t.host.fileShareAdd}
              glyph="plus"
              onPress={onAddFiles}
              disabled={busy}
              palette={palette}
              compact
            />
          </View>
          {queue.length === 0 ? (
            <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.fileShareEmpty}</Text>
          ) : (
            queue.map((entry) => (
              <View
                key={entry.queueId}
                style={[styles.sourceRow, { borderTopColor: palette.line }]}
              >
                <View style={styles.sourceMeta}>
                  <Text style={[styles.sourceName, { color: palette.text }]} numberOfLines={1}>
                    {entry.name}
                  </Text>
                  <Text style={[styles.tabularText, { color: palette.muted }]}>
                    {formatShareSize(entry.size)}
                  </Text>
                </View>
                <ActionButton
                  label={language === "ko" ? "제거" : "Remove"}
                  glyph="close"
                  accessibilityLabel={`${t.host.fileShareRemoveAria}: ${entry.name}`}
                  onPress={() => onRemoveFile(entry.queueId)}
                  disabled={busy}
                  palette={palette}
                  variant="ghost"
                  compact
                />
              </View>
            ))
          )}
        </View>
      ) : null}
    </Card>
  );
}

function AvailableSourcesCard({
  sources,
  language,
  palette,
}: {
  sources: HostSourceView[];
  language: SupportedLanguage;
  palette: DesktopPalette;
}) {
  if (sources.length === 0) return null;
  const title =
    language === "ko"
      ? `공유 가능한 화면 (${sources.length})`
      : `Available Displays (${sources.length})`;
  return (
    <Card palette={palette}>
      <Text style={[styles.sectionTitle, { color: palette.text }]}>{title}</Text>
      <View style={styles.sourceList}>
        {sources.map((source) => (
          <View
            key={source.sourceId ?? `display-${source.index}`}
            style={[styles.sourceRow, { borderTopColor: palette.line }]}
          >
            <View style={styles.sourceMeta}>
              <Text style={[styles.sourceName, { color: palette.text }]}>{source.name}</Text>
              <Text style={[styles.tabularText, { color: palette.muted }]}>
                {`${source.width} × ${source.height}`}
              </Text>
            </View>
          </View>
        ))}
      </View>
    </Card>
  );
}

function statusSubtitle(
  connected: boolean,
  activeCount: number,
  connectedCount: number,
  language: SupportedLanguage,
  t: TranslationSchema,
): string {
  if (!connected) return language === "ko" ? "호스트 서비스 연결 끊김" : "Host service disconnected";
  if (activeCount > 0) return t.host.statusStreaming.replace("{count}", String(activeCount));
  return connectedCount > 0 ? t.host.statusViewerConnected : t.host.statusIdle;
}

function serviceBadgeLabel(connected: boolean, language: SupportedLanguage, t: TranslationSchema): string {
  if (!connected) return language === "ko" ? "오프라인" : "Offline";
  return t.host.statusRunning;
}

function serviceBadgeTone(connected: boolean, activeCount: number): "live" | "neutral" | "danger" {
  if (!connected) return "danger";
  return activeCount > 0 ? "live" : "neutral";
}

function HostNotices({
  snapshot,
  language,
  t,
  palette,
  terminationNotice,
  actionError,
  onDismissTermination,
  onRefresh,
  onRequestInputPermission,
}: {
  snapshot: HostDashboardSnapshot;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  terminationNotice: TerminationNotice | null;
  actionError: string | null;
  onDismissTermination: () => void;
  onRefresh: () => void;
  onRequestInputPermission: () => void;
}) {
  const offlineTitle =
    language === "ko" ? "호스트 서비스에 연결할 수 없습니다" : "Cannot reach the host service";
  const offlineDetail =
    language === "ko"
      ? "이 컴퓨터에서 Leftcar 호스트 서비스(leftcar-hostd)를 실행한 뒤 다시 시도하세요."
      : "Start the Leftcar host service (leftcar-hostd) on this computer and retry.";

  return (
    <>
      {!snapshot.runtime.connected ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={offlineTitle}
          detail={[offlineDetail, snapshot.runtime.detail].filter(Boolean).join("\n")}
          actionLabel={language === "ko" ? "다시 시도" : "Retry"}
          actionGlyph="refresh"
          actionVariant="secondary"
          onAction={onRefresh}
        />
      ) : null}
      {terminationNotice ? (
        <InlineNotice
          tone={terminationNotice.tone === "neutral" ? "live" : terminationNotice.tone}
          palette={palette}
          title={terminationNotice.title}
          detail={terminationNotice.detail}
          actionLabel={t.common.close}
          onAction={onDismissTermination}
        />
      ) : null}
      {actionError ? <InlineNotice tone="danger" palette={palette} title={actionError} /> : null}
      {snapshot.runtime.connected && snapshot.partialErrors.length > 0 ? (
        <InlineNotice
          tone="warning"
          palette={palette}
          title={t.host.connectionCheckError}
          detail={snapshot.partialErrors[0]}
          actionLabel={t.common.refresh}
          actionGlyph="refresh"
          onAction={onRefresh}
        />
      ) : null}
      {snapshot.runtime.connected && snapshot.screenPermission === false ? (
        <InlineNotice
          tone="warning"
          palette={palette}
          title={t.host.screenPermBannerTitle}
          detail={t.host.screenPermBannerDesc}
        />
      ) : null}
      {snapshot.runtime.connected && snapshot.inputPermission === false ? (
        <InlineNotice
          tone="warning"
          palette={palette}
          title={t.host.inputPermBannerTitle}
          detail={t.host.inputPermBannerDesc}
          actionLabel={t.host.btnGrantPerm}
          actionGlyph="shield"
          onAction={onRequestInputPermission}
        />
      ) : null}
    </>
  );
}

export function HostOverviewSection({
  snapshot,
  language,
  t,
  palette,
  terminationNotice,
  actionError,
  busySessionId,
  fileShareBusy,
  rejectedShareFiles,
  onDismissTermination,
  onDismissRejectedFiles,
  onRefresh,
  onOpenPairing,
  onToggleInput,
  onSetSessionQuality,
  onForceStop,
  onRequestInputPermission,
  onToggleFileShare,
  onAddShareFiles,
  onRemoveShareFile,
}: {
  snapshot: HostDashboardSnapshot;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  terminationNotice: TerminationNotice | null;
  actionError: string | null;
  busySessionId: number | null;
  fileShareBusy: boolean;
  rejectedShareFiles: Array<{ name: string; reason: string }>;
  onDismissTermination: () => void;
  onDismissRejectedFiles: () => void;
  onRefresh: () => void;
  onOpenPairing: () => void;
  onToggleInput: (session: SessionRow) => void;
  onSetSessionQuality: (session: SessionRow, quality: number | null) => void;
  onForceStop: (session: SessionRow) => void;
  onRequestInputPermission: () => void;
  onToggleFileShare: (enabled: boolean) => void;
  onAddShareFiles: () => void;
  onRemoveShareFile: (queueId: string) => void;
}) {
  const [confirmStopId, setConfirmStopId] = useState<number | null>(null);
  const activeSessions = snapshot.sessions.filter(
    (item) => item.state !== "stopped" && item.state !== "error" && item.state !== "unknown",
  );
  const connectedCount = snapshot.pairedState.devices.filter((device) => device.connected).length;
  const hostAddress =
    snapshot.controlPort !== null ? formatHostAddress(snapshot.lanIp, snapshot.controlPort) : null;

  return (
    <View style={styles.container}>
      <View style={styles.headerRow}>
        <View style={styles.headerCopy}>
          <Text style={[styles.heading, { color: palette.text }]}>{t.host.desktopShare}</Text>
          <Text style={[styles.subhead, { color: palette.muted }]}>
            {statusSubtitle(
              snapshot.runtime.connected,
              activeSessions.length,
              connectedCount,
              language,
              t,
            )}
          </Text>
        </View>
        <View style={styles.headerActions}>
          <Badge
            label={serviceBadgeLabel(snapshot.runtime.connected, language, t)}
            tone={serviceBadgeTone(snapshot.runtime.connected, activeSessions.length)}
            palette={palette}
          />
          <ActionButton
            label={t.common.refresh}
            glyph="refresh"
            onPress={onRefresh}
            palette={palette}
            compact
          />
        </View>
      </View>

      <HostNotices
        snapshot={snapshot}
        language={language}
        t={t}
        palette={palette}
        terminationNotice={terminationNotice}
        actionError={actionError}
        onDismissTermination={onDismissTermination}
        onRefresh={onRefresh}
        onRequestInputPermission={onRequestInputPermission}
      />

      {snapshot.runtime.connected ? (
        activeSessions.length > 0 ? (
          <View style={styles.section}>
            <Text style={[styles.sectionTitle, { color: palette.text }]}>
              {t.host.activeSectionTitle.replace("{count}", String(activeSessions.length))}
            </Text>
            {activeSessions.map((session) => (
              <SessionItemCard
                key={session.session}
                session={session}
                inputRequested={snapshot.inputRequests.some((req) => req.session === session.session)}
                busy={busySessionId === session.session}
                confirming={confirmStopId === session.session}
                language={language}
                t={t}
                palette={palette}
                onToggleInput={() => onToggleInput(session)}
                onSetQuality={(quality) => onSetSessionQuality(session, quality)}
                onRequestStop={() => setConfirmStopId(session.session)}
                onCancelStop={() => setConfirmStopId(null)}
                onConfirmStop={() => {
                  setConfirmStopId(null);
                  onForceStop(session);
                }}
              />
            ))}
          </View>
        ) : (
          <IdleHostCard
            pairedCount={snapshot.pairedState.devices.length}
            connectedCount={connectedCount}
            hostAddress={hostAddress}
            language={language}
            t={t}
            palette={palette}
            onOpenPairing={onOpenPairing}
          />
        )
      ) : null}

      {snapshot.runtime.connected && snapshot.fileShareEnabled !== null ? (
        <FileShareCard
          enabled={snapshot.fileShareEnabled}
          queue={snapshot.shareQueue}
          busy={fileShareBusy}
          rejected={rejectedShareFiles}
          language={language}
          t={t}
          palette={palette}
          onToggle={onToggleFileShare}
          onAddFiles={onAddShareFiles}
          onRemoveFile={onRemoveShareFile}
          onDismissRejected={onDismissRejectedFiles}
        />
      ) : null}

      <AvailableSourcesCard sources={snapshot.sources} language={language} palette={palette} />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { gap: 16 },
  headerRow: {
    flexDirection: "row",
    alignItems: "flex-start",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  headerCopy: { flex: 1, minWidth: 200, gap: 4 },
  headerActions: { flexDirection: "row", alignItems: "center", gap: 8 },
  heading: { fontSize: 22, fontWeight: "700", lineHeight: 28 },
  subhead: { fontSize: 13, lineHeight: 18 },
  section: { gap: 12 },
  sectionTitle: { fontSize: 15, fontWeight: "700", lineHeight: 20 },
  cardHeading: { fontSize: 18, fontWeight: "700", lineHeight: 24 },
  cardBody: { fontSize: 14, lineHeight: 20 },
  sessionTop: {
    flexDirection: "row",
    alignItems: "flex-start",
    justifyContent: "space-between",
    gap: 12,
  },
  sessionCopy: { flex: 1, gap: 2 },
  sessionName: { fontSize: 16, fontWeight: "700", lineHeight: 22 },
  sessionMeta: { fontSize: 13, lineHeight: 18 },
  metricsBar: {
    flexDirection: "row",
    gap: 16,
    paddingTop: 10,
    borderTopWidth: 1,
    flexWrap: "wrap",
  },
  metricItem: { fontSize: 13, fontWeight: "600", fontVariant: ["tabular-nums"] },
  diagBox: {
    padding: 12,
    borderRadius: 8,
    borderWidth: 1,
    gap: 10,
  },
  diagMetaRow: {
    flexDirection: "row",
    gap: 16,
    flexWrap: "wrap",
  },
  diagMeta: { fontSize: 12, fontWeight: "500" },
  diagLabel: { fontSize: 12, fontWeight: "600" },
  qualityRow: { gap: 8 },
  actionRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  confirmRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  addressBox: {
    padding: 12,
    borderRadius: 8,
    borderWidth: 1,
    gap: 4,
  },
  addressCode: { fontSize: 14, fontWeight: "600", fontVariant: ["tabular-nums"] },
  addressHint: { fontSize: 12, lineHeight: 16 },
  fileHeader: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
  },
  fileCopy: { flex: 1, gap: 2 },
  sourceList: { gap: 8 },
  sourceRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingTop: 8,
    borderTopWidth: 1,
    gap: 12,
  },
  sourceMeta: { flex: 1, gap: 2 },
  sourceName: { fontSize: 14, fontWeight: "600", lineHeight: 20 },
  tabularText: { fontSize: 13, fontVariant: ["tabular-nums"] },
});
