import type { PairedDevice } from "./paired-device-state";
import { usePairingModel } from "./pairing/usePairingModel";
import { Check, Copy } from "lucide-react";
import { Text as NativeText, View } from "react-native-web";
import { Heading } from "./ui/Heading";
import { caption, code, row } from "./ui/nativeStyles";
import {
  getTranslation,
  type SupportedLanguage,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import { formatHostAddress } from "./hostState";
import RevokeConfirmDialog from "./RevokeConfirmDialog";
import PairingQrCard from "./pairing/PairingQrCard";
import PendingApprovalSection from "./pairing/PendingApprovalSection";
import PairedDeviceRow from "./pairing/PairedDeviceRow";
import { Button, Notice, Surface, Text } from "./ui/primitives";
function PairingNetworkCard({
  lanIp,
  controlPort,
  copiedIp,
  t,
  onCopyIp,
}: {
  lanIp: string;
  controlPort: number;
  copiedIp: boolean;
  t: TranslationSchema;
  onCopyIp: () => void;
}) {
  return (
    <details className="rounded-md border border-outline bg-surface px-3 text-muted-foreground">
      <summary className="cursor-pointer py-3 text-body font-medium">{t.host.computerAddressLabel}</summary>
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-outline py-2">
        <Text variant="code" className="break-all">{formatHostAddress(lanIp, controlPort)}</Text>
        <Button variant="secondary" size="compact" onClick={onCopyIp} aria-label={t.host.copyAddress}>
          {copiedIp ? <Check size={16} /> : <Copy size={16} />}
          {copiedIp ? t.host.copied : t.host.copyAddress}
        </Button>
        <span className="sr-only" role="status">{copiedIp ? t.host.copied : ""}</span>
      </div>
      <Text variant="caption" tone="muted" className="block pb-3">{t.host.remoteReadyDesc}</Text>
    </details>
  );
}
function PairedDevicesSection({
  devices,
  disabled,
  revoking,
  approvingScreens,
  language,
  t,
  onRevoke,
  onRevokeAll,
  onApproveScreens,
}: {
  devices: PairedDevice[];
  disabled: boolean;
  revoking: string | null;
  approvingScreens: string | null;
  language: SupportedLanguage;
  t: TranslationSchema;
  onRevoke: (id: string) => void;
  onRevokeAll: () => void;
  onApproveScreens: (device: PairedDevice) => void;
}) {
  return (
    <View {...{ role: "region" }} style={{ gap: 8 }} aria-label={t.host.pairedDevicesSection}>
      <View style={[row, { justifyContent: "space-between" }]}>
        <View style={[row, { alignItems: "baseline" }]}>
          <Heading level={3}>{t.host.pairedDevicesSection}</Heading>
          <NativeText style={code}>{devices.length}</NativeText>
        </View>
        {devices.length > 0 && (
          <Button
            variant="ghost"
            size="compact"
            className="-mr-2.5"
            disabled={
              disabled || revoking !== null || approvingScreens !== null
            }
            onClick={onRevokeAll}
          >
            {t.host.revokeAll}
          </Button>
        )}
      </View>
      {devices.length > 0 ? (
        <Surface variant="card" className="p-0">
          <ul className="divide-y divide-line">
            {devices.map((device) => (
              <PairedDeviceRow
                key={device.source_grants.credentialId}
                device={device}
                language={language}
                t={t}
                revoking={revoking}
                approvingScreens={approvingScreens}
                disabled={disabled}
                onRevoke={onRevoke}
                onApproveScreens={onApproveScreens}
              />
            ))}
          </ul>
        </Surface>
      ) : (
        <NativeText style={caption}>{t.host.noPairedDevices}</NativeText>
      )}
    </View>
  );
}

export default function PairingPanel({
  language: propLanguage,
  startOnOpen,
}: {
  language?: SupportedLanguage;
  startOnOpen?: boolean;
}) {
  const language =
    propLanguage ??
    (localStorage.getItem("leftcar_lang") === "en" ? "en" : "ko");
  const t = getTranslation(language);
  const {
    session,
    starting,
    cancelling,
    devices,
    pendingRequests,
    decidingId,
    error,
    pairedState,
    revokeError,
    success,
    devicesReady,
    devicesError,
    pendingError,
    revoking,
    approvingScreens,
    revokeConfirm,
    copiedCode,
    copiedIp,
    lanIp,
    controlPort,
    expired,
    remainingMs,
    progressPercent,
    setRevokeConfirm,
    setRevokeError,
    revoke,
    revokeAll,
    refreshDevices,
    refreshPending,
    approveRequest,
    denyRequest,
    startPairing,
    cancelPairing,
    copyCode,
    copyIp,
    approveScreens,
  } = usePairingModel(language, startOnOpen);
  return (
    <View style={{ gap: 16 }}>
      {(error || pairedState.administrativeError) && (
        <Notice tone="error">
          <Text>
            {[error, pairedState.administrativeError]
              .filter(Boolean)
              .join(" · ")}
          </Text>
        </Notice>
      )}
      {revokeConfirm && (
        <RevokeConfirmDialog
          confirm={revokeConfirm}
          revoking={revoking}
          error={revokeError}
          t={t}
          onCancel={() => {
            if (!revoking) setRevokeConfirm(null);
          }}
          onConfirm={() => {
            const deviceId = revokeConfirm.deviceId;
            if (deviceId) void revoke(deviceId);
            else void revokeAll();
          }}
        />
      )}
      {success && <Notice>{success}</Notice>}
      {devicesError && (
        <Notice
          tone="error"
          className="flex flex-wrap items-center justify-between gap-2"
        >
          <Text>{devicesError}</Text>
          <Button
            variant="secondary"
            size="compact"
            onClick={() => void refreshDevices()}
          >
            {t.common.retry}
          </Button>
        </Notice>
      )}
      {pendingError && (
        <Notice
          tone="error"
          className="flex flex-wrap items-center justify-between gap-2"
        >
          <Text>{pendingError}</Text>
          <Button
            variant="secondary"
            size="compact"
            onClick={() => void refreshPending()}
          >
            {t.common.retry}
          </Button>
        </Notice>
      )}
      <PendingApprovalSection
        requests={pendingRequests}
        busyId={decidingId}
        onApprove={(offerId) => void approveRequest(offerId)}
        onDeny={(offerId) => void denyRequest(offerId)}
        t={t}
      />
      <PairingQrCard
        session={session}
        expired={expired}
        starting={starting}
        cancelling={cancelling}
        remainingMs={remainingMs}
        progressPercent={progressPercent}
        copiedCode={copiedCode}
        t={t}
        onStartPairing={startPairing}
        onCancelPairing={cancelPairing}
        onCopyCode={copyCode}
      />
      {lanIp && <PairingNetworkCard lanIp={lanIp} controlPort={controlPort} copiedIp={copiedIp} t={t} onCopyIp={copyIp} />}
      {!devicesReady && !devicesError && <Notice>{t.host.deviceListLoading}</Notice>}
      {(devicesReady || pairedState.revision >= 0 || devices.length > 0) && (
        <PairedDevicesSection
          devices={devices}
          disabled={false}
          revoking={revoking}
          approvingScreens={approvingScreens}
          language={language}
          t={t}
          onRevoke={(deviceId) => {
            setRevokeError(null);
            setRevokeConfirm({
              deviceId,
              name:
                devices.find((device) => device.device_id === deviceId)?.name ??
                null,
            });
          }}
          onRevokeAll={() => {
            setRevokeError(null);
            setRevokeConfirm({ deviceId: null, name: null });
          }}
          onApproveScreens={(device) => void approveScreens(device)}
        />
      )}
    </View>
  );
}
