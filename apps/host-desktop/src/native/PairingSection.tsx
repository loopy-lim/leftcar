import { useEffect, useMemo, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import { formatHostAddress } from "../hostState";
import type { PairedDevice } from "../paired-device-state";
import type { PendingPairingView } from "../pairing/PendingApprovalSection";
import {
  extractGrantableSourceIds,
  type HostDesktopBridge,
  type HostSourceView,
  type PairingOfferView,
  type QrMatrixView,
} from "./bridge";
import { ActionButton, Badge, Card, FitText, InlineNotice } from "./primitives";
import type { DesktopPalette } from "./theme";

export interface ActivePairingOffer {
  offer: PairingOfferView;
  expiresAt: number;
  qr: QrMatrixView | null;
}

interface QrCell {
  id: string;
  left: number;
  top: number;
}

const QR_CANVAS_SIZE = 148;

function formatCountdown(remainingSecs: number): string {
  const safe = Math.max(0, Math.floor(remainingSecs));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

function QrMatrixBox({
  qr,
  label,
}: {
  qr: QrMatrixView;
  label: string;
}) {
  const { cellSize, cells } = useMemo(() => {
    const size = Math.max(1, qr.size);
    const step = Math.floor(QR_CANVAS_SIZE / size);
    const list: QrCell[] = [];
    for (let y = 0; y < size; y += 1) {
      for (let x = 0; x < size; x += 1) {
        if (qr.modules[y * size + x] === "1") {
          list.push({ id: `${x}x${y}`, left: x * step, top: y * step });
        }
      }
    }
    return { cellSize: step, cells: list };
  }, [qr]);

  const boxEdge = cellSize * Math.max(1, qr.size);
  return (
    <View
      accessibilityRole="image"
      accessibilityLabel={label}
      style={[styles.qrFrame, { width: boxEdge + 16, height: boxEdge + 16 }]}
    >
      <View style={[styles.qrInner, { width: boxEdge, height: boxEdge }]}>
        {cells.map((cell) => (
          <View
            key={cell.id}
            style={[
              styles.qrPixel,
              {
                width: cellSize,
                height: cellSize,
                left: cell.left,
                top: cell.top,
              },
            ]}
          />
        ))}
      </View>
    </View>
  );
}

function ActiveOfferBody({
  formattedCode,
  qr,
  remainingSecs,
  copied,
  codeGuide,
  busy,
  connected,
  language,
  t,
  palette,
  onCopyCode,
  onStart,
  onCancel,
}: {
  formattedCode: string;
  qr: QrMatrixView | null;
  remainingSecs: number;
  copied: boolean;
  codeGuide: string;
  busy: boolean;
  connected: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onCopyCode: () => void;
  onStart: () => void;
  onCancel: () => void;
}) {
  return (
    <View style={styles.offerBox}>
      <View style={styles.offerVisualRow}>
        {qr ? (
          <QrMatrixBox
            qr={qr}
            label={language === "ko" ? "기기 연결 QR 코드" : "Device pairing QR code"}
          />
        ) : null}
        <View style={styles.offerDetails}>
          <View style={styles.codeRow}>
            <FitText style={[styles.codeDisplay, { color: palette.text }]} selectable>
              {formattedCode}
            </FitText>
            <Badge
              label={formatCountdown(remainingSecs)}
              tone={remainingSecs <= 30 ? "warning" : "neutral"}
              palette={palette}
            />
          </View>
          <Text style={[styles.subhead, { color: palette.muted }]}>{codeGuide}</Text>
          <View style={styles.actionRow}>
            <ActionButton
              label={copied ? (language === "ko" ? "복사됨" : "Copied") : t.host.copyCode}
              glyph={copied ? "check" : undefined}
              onPress={onCopyCode}
              palette={palette}
              compact
            />
            <ActionButton
              label={t.host.regenerateCode}
              glyph="refresh"
              onPress={onStart}
              disabled={busy || !connected}
              palette={palette}
              variant="secondary"
              compact
            />
            <ActionButton
              label={t.common.close}
              glyph="close"
              onPress={onCancel}
              disabled={busy}
              palette={palette}
              variant="ghost"
              compact
            />
          </View>
        </View>
      </View>
    </View>
  );
}

function IdleOfferBody({
  expired,
  busy,
  connected,
  hasPendingApprovals,
  language,
  t,
  palette,
  onStart,
}: {
  expired: boolean;
  busy: boolean;
  connected: boolean;
  hasPendingApprovals: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onStart: () => void;
}) {
  return (
    <View style={styles.offerBox}>
      {expired ? (
        <Text style={[styles.subhead, { color: palette.danger }]}>
          {language === "ko"
            ? "연결 코드가 만료되었습니다. 새 코드를 만드세요."
            : "Pairing code expired. Create a new code."}
        </Text>
      ) : null}
      <View style={styles.actionRow}>
        <ActionButton
          label={busy ? t.host.pairingStarting : t.host.btnCreatePairing}
          glyph="plus"
          onPress={onStart}
          disabled={busy || !connected}
          palette={palette}
          variant={hasPendingApprovals ? "secondary" : "primary"}
        />
      </View>
    </View>
  );
}

function PairingOfferCard({
  activeOffer,
  remainingSecs,
  copied,
  busy,
  connected,
  hasPendingApprovals,
  lanIp,
  controlPort,
  language,
  t,
  palette,
  onCopyCode,
  onStart,
  onCancel,
}: {
  activeOffer: ActivePairingOffer | null;
  remainingSecs: number;
  copied: boolean;
  busy: boolean;
  connected: boolean;
  hasPendingApprovals: boolean;
  lanIp: string | null;
  controlPort: number | null;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onCopyCode: () => void;
  onStart: () => void;
  onCancel: () => void;
}) {
  const offer = activeOffer?.offer ?? null;
  const expired = activeOffer !== null && remainingSecs <= 0;
  const addressText = controlPort !== null ? formatHostAddress(lanIp, controlPort) : "";
  const codeGuide = activeOffer?.qr
    ? language === "ko"
      ? "다른 기기의 Leftcar로 QR 코드를 스캔하거나 6자리 연결 코드를 입력한 뒤 여기서 승인하세요."
      : "Scan this QR code or enter the 6-digit code in Leftcar on your other device, then approve here."
    : language === "ko"
      ? "다른 기기의 Leftcar에서 이 6자리 연결 코드를 입력한 뒤 여기서 승인하세요."
      : "Enter this 6-digit pairing code in Leftcar on your other device, then approve here.";

  return (
    <Card palette={palette}>
      <View style={styles.cardHeader}>
        <FitText style={[styles.sectionTitle, { color: palette.text }]}>
          {language === "ko" ? "새 기기 연결" : "Pair a new device"}
        </FitText>
        {addressText ? (
          <FitText style={[styles.addressText, { color: palette.muted }]}>{addressText}</FitText>
        ) : null}
      </View>
      {offer && !expired ? (
        <ActiveOfferBody
          formattedCode={`${offer.code.slice(0, 3)} ${offer.code.slice(3)}`}
          qr={activeOffer?.qr ?? null}
          remainingSecs={remainingSecs}
          copied={copied}
          codeGuide={codeGuide}
          busy={busy}
          connected={connected}
          language={language}
          t={t}
          palette={palette}
          onCopyCode={onCopyCode}
          onStart={onStart}
          onCancel={onCancel}
        />
      ) : (
        <IdleOfferBody
          expired={expired}
          busy={busy}
          connected={connected}
          hasPendingApprovals={hasPendingApprovals}
          language={language}
          t={t}
          palette={palette}
          onStart={onStart}
        />
      )}
    </Card>
  );
}

function PendingApprovalsCard({
  pendingPairings,
  decidingId,
  t,
  palette,
  onDecision,
}: {
  pendingPairings: PendingPairingView[];
  decidingId: string | null;
  t: TranslationSchema;
  palette: DesktopPalette;
  onDecision: (offerId: string, approve: boolean) => void;
}) {
  if (pendingPairings.length === 0) return null;
  return (
    <Card palette={palette} accent="warning">
      <View style={styles.warningHeader}>
        <View style={[styles.warningMarker, { backgroundColor: palette.warning }]} accessibilityElementsHidden />
        <FitText style={[styles.sectionTitle, { color: palette.text }]}>
          {`${t.host.pairApprovalCardTitle} (${pendingPairings.length})`}
        </FitText>
      </View>
      <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.pairApprovalCardHint}</Text>
      {pendingPairings.map((item) => {
        const deciding = decidingId === item.offer_id;
        return (
          <View key={item.offer_id} style={[styles.rowItem, { borderTopColor: palette.line }]}>
            <View style={styles.rowCopy}>
              <Text style={[styles.rowTitle, { color: palette.text }]}>{item.device_name}</Text>
              <Text style={[styles.rowMeta, { color: palette.muted }]}>{item.requested_at}</Text>
            </View>
            <View style={styles.actionRow}>
              <ActionButton
                label={t.host.pairApprovalAllow}
                glyph="check"
                accessibilityLabel={`${t.host.pairApprovalAllow}: ${item.device_name}`}
                onPress={() => onDecision(item.offer_id, true)}
                disabled={deciding}
                palette={palette}
                variant="primary"
                compact
              />
              <ActionButton
                label={t.host.pairApprovalDeny}
                glyph="close"
                accessibilityLabel={`${t.host.pairApprovalDeny}: ${item.device_name}`}
                onPress={() => onDecision(item.offer_id, false)}
                disabled={deciding}
                palette={palette}
                variant="danger"
                compact
              />
            </View>
          </View>
        );
      })}
    </Card>
  );
}

function deviceGrantSummary(device: PairedDevice, t: TranslationSchema): string {
  const count = device.source_grants.sourceIds.length;
  const screens = device.source_grants.reviewRequired
    ? t.host.deviceGrantsPending
    : count > 0
      ? t.host.deviceGrantsScreens.replace("{count}", String(count))
      : t.host.deviceGrantsNone;
  return device.source_grants.input ? `${screens} · ${t.host.deviceGrantsInputOn}` : screens;
}

function PairedDevicesCard({
  devices,
  grantableCount,
  connected,
  revokingId,
  language,
  t,
  palette,
  onApproveScreens,
  onRevoke,
  onRevokeAll,
}: {
  devices: PairedDevice[];
  grantableCount: number;
  connected: boolean;
  revokingId: string | null;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onApproveScreens: (device: PairedDevice) => void;
  onRevoke: (deviceId: string) => void;
  onRevokeAll: () => void;
}) {
  const [confirmRevokeAll, setConfirmRevokeAll] = useState(false);

  return (
    <Card palette={palette}>
      <View style={styles.cardHeader}>
        <FitText style={[styles.sectionTitle, { color: palette.text }]}>
          {`${t.host.pairedDevicesSection} (${devices.length})`}
        </FitText>
        {devices.length > 0 ? (
          confirmRevokeAll ? (
            <View style={styles.actionRow}>
              <ActionButton
                label={t.common.close}
                onPress={() => setConfirmRevokeAll(false)}
                palette={palette}
                compact
              />
              <ActionButton
                label={language === "ko" ? "전체 연결 삭제 확인" : "Confirm revoke all"}
                glyph="close"
                onPress={() => {
                  setConfirmRevokeAll(false);
                  onRevokeAll();
                }}
                disabled={revokingId !== null}
                palette={palette}
                variant="danger"
                compact
              />
            </View>
          ) : (
            <ActionButton
              label={language === "ko" ? "모두 삭제" : "Revoke all"}
              onPress={() => setConfirmRevokeAll(true)}
              disabled={revokingId !== null || !connected}
              palette={palette}
              variant="ghost"
              compact
            />
          )
        ) : null}
      </View>

      {devices.length === 0 ? (
        <Text style={[styles.subhead, { color: palette.muted }]}>{t.host.noPairedDevices}</Text>
      ) : (
        devices.map((device) => {
          const working = revokingId === device.device_id;
          const needsGrant =
            grantableCount > 0 &&
            (device.source_grants.reviewRequired || device.source_grants.sourceIds.length === 0);
          return (
            <View key={device.device_id} style={[styles.rowItem, { borderTopColor: palette.line }]}>
              <View style={styles.rowCopy}>
                <View style={styles.titleLine}>
                  <FitText style={[styles.rowTitle, { color: palette.text }]}>{device.name}</FitText>
                  {device.connected ? (
                    <Badge label={t.host.deviceLiveLabel} tone="live" palette={palette} />
                  ) : null}
                </View>
                <Text style={[styles.rowMeta, { color: palette.muted }]}>
                  {deviceGrantSummary(device, t)}
                </Text>
              </View>
              <View style={styles.actionRow}>
                {needsGrant ? (
                  <ActionButton
                    label={t.host.deviceGrantsApprove}
                    glyph="check"
                    accessibilityLabel={`${t.host.deviceGrantsApprove}: ${device.name}`}
                    onPress={() => onApproveScreens(device)}
                    disabled={working}
                    palette={palette}
                    compact
                  />
                ) : null}
                <ActionButton
                  label={working ? t.host.revoking : language === "ko" ? "삭제" : "Revoke"}
                  glyph="close"
                  accessibilityLabel={`${language === "ko" ? "삭제" : "Revoke"}: ${device.name}`}
                  onPress={() => onRevoke(device.device_id)}
                  disabled={working}
                  palette={palette}
                  variant="danger"
                  compact
                />
              </View>
            </View>
          );
        })
      )}
    </Card>
  );
}

export function PairingSection({
  bridge,
  connected,
  lanIp,
  controlPort,
  pendingPairings,
  devices,
  sources,
  activeOffer,
  startingPairing,
  language,
  t,
  palette,
  onStartPairing,
  onActiveOfferChange,
  onRefresh,
}: {
  bridge: HostDesktopBridge;
  connected: boolean;
  lanIp: string | null;
  controlPort: number | null;
  pendingPairings: PendingPairingView[];
  devices: PairedDevice[];
  sources: HostSourceView[];
  activeOffer: ActivePairingOffer | null;
  startingPairing: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onStartPairing: () => Promise<void>;
  onActiveOfferChange: (offer: ActivePairingOffer | null) => void;
  onRefresh: () => void;
}) {
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [copiedCode, setCopiedCode] = useState(false);
  const [busy, setBusy] = useState(false);
  const [decidingId, setDecidingId] = useState<string | null>(null);
  const [revokingId, setRevokingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const grantableSourceIds = extractGrantableSourceIds(sources);

  useEffect(() => {
    if (!activeOffer) return;
    const timer = setInterval(() => {
      setNowMs(Date.now());
    }, 1_000);
    return () => clearInterval(timer);
  }, [activeOffer]);

  useEffect(() => {
    if (!copiedCode) return;
    const timer = setTimeout(() => setCopiedCode(false), 1_800);
    return () => clearTimeout(timer);
  }, [copiedCode]);

  const remainingSecs = activeOffer ? Math.ceil((activeOffer.expiresAt - nowMs) / 1_000) : 0;

  const runAction = async (work: () => Promise<void>) => {
    setError(null);
    try {
      await work();
    } catch (cause) {
      setError(String(cause instanceof Error ? cause.message : cause));
    }
  };

  const handleStartPairing = () => {
    setBusy(true);
    setStatusMessage(null);
    void runAction(async () => {
      await onStartPairing();
      setNowMs(Date.now());
    }).finally(() => setBusy(false));
  };

  const handleCancelPairing = () => {
    if (!activeOffer) return;
    setBusy(true);
    void runAction(async () => {
      await bridge.cancelPairing(activeOffer.offer.offer_id);
      onActiveOfferChange(null);
    }).finally(() => setBusy(false));
  };

  const handleCopyCode = () => {
    if (!activeOffer) return;
    if (bridge.copyText(activeOffer.offer.code)) {
      setCopiedCode(true);
    }
  };

  const handleDecision = (offerId: string, approve: boolean) => {
    setDecidingId(offerId);
    setStatusMessage(null);
    void runAction(async () => {
      if (approve) {
        await bridge.approvePendingPairing(offerId);
      } else {
        await bridge.rejectPendingPairing(offerId);
      }
      onActiveOfferChange(null);
      onRefresh();
    }).finally(() => setDecidingId(null));
  };

  const handleApproveAllScreens = (device: PairedDevice) => {
    if (grantableSourceIds.length === 0) return;
    setRevokingId(device.device_id);
    setStatusMessage(null);
    void runAction(async () => {
      await bridge.setSourceGrants(
        device.device_id,
        grantableSourceIds,
        device.source_grants.credentialId,
      );
      setStatusMessage(
        language === "ko"
          ? `${device.name}에 화면 ${grantableSourceIds.length}개를 허용했습니다.`
          : `Allowed ${grantableSourceIds.length} display(s) for ${device.name}.`,
      );
      onRefresh();
    }).finally(() => setRevokingId(null));
  };

  const handleRevoke = (deviceId: string) => {
    setRevokingId(deviceId);
    setStatusMessage(null);
    void runAction(async () => {
      const outcome = await bridge.revokePairedDevice(deviceId);
      setStatusMessage(
        language === "ko"
          ? `기기 연결을 삭제했습니다 (${outcome.removedDevices.length}대).`
          : `Revoked ${outcome.removedDevices.length} device(s).`,
      );
      onRefresh();
    }).finally(() => setRevokingId(null));
  };

  const handleRevokeAll = () => {
    setRevokingId("__all__");
    setStatusMessage(null);
    void runAction(async () => {
      const outcome = await bridge.revokeAllDevices();
      setStatusMessage(
        language === "ko"
          ? `모든 기기 연결을 삭제했습니다 (${outcome.removedDevices.length}대).`
          : `Revoked all ${outcome.removedDevices.length} device(s).`,
      );
      onRefresh();
    }).finally(() => setRevokingId(null));
  };

  return (
    <View style={styles.container}>
      <View style={styles.header}>
        <Text style={[styles.heading, { color: palette.text }]}>{t.host.btnManageDevices}</Text>
        <Text style={[styles.subhead, { color: palette.muted }]}>
          {language === "ko"
            ? "다른 기기를 연결하고 허용된 기기의 접근 권한을 관리합니다."
            : "Pair new devices and manage access permissions for trusted devices."}
        </Text>
      </View>

      {error ? <InlineNotice tone="danger" palette={palette} title={error} /> : null}
      {statusMessage ? <InlineNotice tone="live" palette={palette} title={statusMessage} /> : null}

      {!connected ? (
        <InlineNotice
          tone="danger"
          palette={palette}
          title={
            language === "ko" ? "호스트 서비스에 연결할 수 없습니다" : "Cannot reach the host service"
          }
          detail={
            language === "ko"
              ? "호스트 서비스(leftcar-hostd)에 연결된 뒤 기기 연결과 승인을 관리할 수 있습니다."
              : "Start the host service (leftcar-hostd) and retry to create pairing codes or approve devices."
          }
          actionLabel={language === "ko" ? "다시 시도" : "Retry"}
          actionGlyph="refresh"
          actionVariant="secondary"
          onAction={onRefresh}
        />
      ) : (
        <>
          <PendingApprovalsCard
            pendingPairings={pendingPairings}
            decidingId={decidingId}
            t={t}
            palette={palette}
            onDecision={handleDecision}
          />

          <PairingOfferCard
            activeOffer={activeOffer}
            remainingSecs={remainingSecs}
            copied={copiedCode}
            busy={busy || startingPairing}
            connected={connected}
            hasPendingApprovals={pendingPairings.length > 0}
            lanIp={lanIp}
            controlPort={controlPort}
            language={language}
            t={t}
            palette={palette}
            onCopyCode={handleCopyCode}
            onStart={handleStartPairing}
            onCancel={handleCancelPairing}
          />
        </>
      )}

      <PairedDevicesCard
        devices={devices}
        grantableCount={grantableSourceIds.length}
        connected={connected}
        revokingId={revokingId}
        language={language}
        t={t}
        palette={palette}
        onApproveScreens={handleApproveAllScreens}
        onRevoke={handleRevoke}
        onRevokeAll={handleRevokeAll}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  container: { gap: 16 },
  header: { gap: 4 },
  heading: { fontSize: 22, fontWeight: "700", lineHeight: 28 },
  subhead: { fontSize: 13, lineHeight: 18 },
  cardHeader: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    flexWrap: "wrap",
  },
  warningHeader: { flexDirection: "row", alignItems: "center", gap: 8 },
  warningMarker: { width: 8, height: 8, borderRadius: 4 },
  sectionTitle: { fontSize: 15, fontWeight: "700", lineHeight: 20 },
  addressText: { fontSize: 13, fontVariant: ["tabular-nums"] },
  offerBox: { gap: 10 },
  offerVisualRow: {
    flexDirection: "row",
    alignItems: "flex-start",
    gap: 16,
    flexWrap: "wrap",
  },
  offerDetails: { flex: 1, minWidth: 200, gap: 10 },
  qrFrame: {
    backgroundColor: "#FFFFFF",
    padding: 8,
    borderRadius: 10,
    borderWidth: 1,
    borderColor: "#E4E4E7",
    alignItems: "center",
    justifyContent: "center",
  },
  qrInner: { position: "relative" },
  qrPixel: { position: "absolute", backgroundColor: "#18181B" },
  codeRow: { flexDirection: "row", alignItems: "center", gap: 10, flexWrap: "wrap" },
  codeDisplay: {
    fontSize: 32,
    fontWeight: "700",
    letterSpacing: 4,
    fontVariant: ["tabular-nums"],
  },
  rowItem: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    paddingTop: 10,
    borderTopWidth: 1,
    flexWrap: "wrap",
  },
  rowCopy: { flex: 1, minWidth: 180, gap: 4 },
  titleLine: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  rowTitle: { fontSize: 15, fontWeight: "600", lineHeight: 20 },
  rowMeta: { fontSize: 12, lineHeight: 16 },
  actionRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
});
