import { MousePointer2, Square } from "lucide-react";
import { actionLabelVariants, interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import type { SessionRow } from "../sessionTypes";
import QualityOverride from "../QualityOverride";
import SessionInspector from "../SessionInspector";
import { Text as NativeText, View } from "react-native-web";
import { Heading } from "../ui/Heading";
import { code, muted, row } from "../ui/nativeStyles";
import { Badge, Button, Notice, Text } from "../ui/primitives";
import { PermissionSetupNotice } from "./PermissionSetupNotice";
export interface SessionCardProps {
  session: SessionRow;
  inputPermission: boolean;
  canSetUpInputPermission: boolean;
  inputBusy: boolean;
  showInspector: boolean;
  inputRequested?: boolean;
  t: TranslationSchema;
  onToggleInput: (session: SessionRow) => Promise<void>;
  checkInputPermission: () => Promise<boolean | null>;
  onSetQuality: (session: SessionRow, quality: number | null) => Promise<void>;
  qualityBusy: boolean;
  stopping?: boolean;
  actionError?: string;
  onRetry?: () => void;
  onForceStop: (session: SessionRow) => void;
}
function sessionTransportLabel(session: SessionRow, t: TranslationSchema) {
  const labels: Record<string, string> = {
    usb: t.host.cableUsb,
    udp: t.host.wifiWireless,
  };
  return session.mediaTransport
    ? (labels[session.mediaTransport] ?? session.mediaTransport)
    : t.host.unknownTransport;
}
function SessionIdentity({
  session,
  t,
}: Pick<SessionCardProps, "session" | "t">) {
  return (
    <View style={{ gap: 4 }}>
      <View style={[row, { alignItems: "baseline" }]}>
        <Heading level={3} style={{ fontSize: 16, lineHeight: 22 }}>{session.sourceName}</Heading>
        <NativeText style={code}>· {sessionTransportLabel(session, t)}</NativeText>
      </View>
      {session.deviceName && <NativeText style={muted}>{session.deviceName}</NativeText>}
      <NativeText style={code}>
        {interpolate(t.host.connectedDevice, { addr: session.viewerAddr })}
      </NativeText>
      <NativeText style={code}>
        {session.fps > 0
          ? `${session.fps.toFixed(1)} FPS`
          : t.host.statusChecking}
        {` · ${(session.kbps / 1000).toFixed(1)} Mbps · `}
        {(session.dropped ?? 0) > 0 ? (
          <NativeText style={{ color: "var(--ui-warning)", fontWeight: "600" }}>
            {interpolate(t.host.droppedFrames, { count: session.dropped ?? 0 })}
          </NativeText>
        ) : (
          t.host.stabilityStable
        )}
      </NativeText>
    </View>
  );
}

function SessionActions({
  session,
  inputBusy,
  inputRequested,
  t,
  onForceStop,
  busy,
  inputBlocked,
  inputNeedsSetup,
  onToggleInput,
}: Pick<SessionCardProps, "session" | "inputBusy" | "inputRequested" | "t" | "onForceStop"> & {
  busy: boolean;
  inputBlocked: boolean;
  inputNeedsSetup: boolean;
  onToggleInput: SessionCardProps["onToggleInput"];
}) {
  const inputLabel = inputBusy
    ? t.host.remoteInputProcessing
    : session.inputEnabled
      ? t.host.remoteInputAllowed
      : t.host.remoteInputOff;
  const inputVariant = inputRequested && !session.inputEnabled ? "primary" : "secondary";
  return (
    <View style={row}>
      {inputRequested && !session.inputEnabled && (
        <Badge
          variant="outline"
          accessibilityRole="status"
          className="rounded-md border-warning bg-warning-subtle px-2.5 py-1 text-caption font-semibold text-foreground"
        >
          {t.host.remoteInputRequestedBadge}
        </Badge>
      )}
      {!inputNeedsSetup && (
        <Button
          variant={inputVariant}
          size="compact"
          busy={inputBusy}
          disabled={inputBlocked || session.state !== "running" || busy}
          onClick={() => void onToggleInput(session)}
        >
          <MousePointer2 size={16} className={actionLabelVariants({ variant: inputVariant })} aria-hidden="true" />
          {inputLabel}
        </Button>
      )}
      <Button
        variant="danger"
        size="compact"
        disabled={busy}
        onClick={() => onForceStop(session)}
        aria-label={`${session.sourceName}: ${t.host.stopShare}`}
      >
        <Square size={16} fill="currentColor" />
        {t.host.stopShare}
      </Button>
      {inputRequested && inputBlocked && (
        <Text variant="caption" tone="muted" className="basis-full">{t.host.remoteInputUnavailable}</Text>
      )}
    </View>
  );
}

function SessionActionError({
  error,
  onRetry,
  busy,
  t,
}: {
  error?: string;
  onRetry?: () => void;
  busy: boolean;
  t: TranslationSchema;
}) {
  if (!error) return null;
  return (
    <Notice
      tone="error"
      className="flex flex-wrap items-center justify-between gap-2"
    >
      <Text>{error}</Text>
      {onRetry && (
        <Button
          variant="secondary"
          size="compact"
          disabled={busy}
          onClick={onRetry}
        >
          {t.common.retry}
        </Button>
      )}
    </Notice>
  );
}

function SessionInputNotice({
  session,
  inputPermission,
  needsSetup,
  busy,
  checkInputPermission,
  t,
}: Pick<SessionCardProps, "session" | "inputPermission" | "checkInputPermission" | "t"> & {
  needsSetup: boolean;
  busy: boolean;
}) {
  if (session.state !== "running" || session.inputEnabled) return null;
  if (needsSetup) {
    return <PermissionSetupNotice kind="input" t={t} disabled={busy} checkPermission={checkInputPermission} />;
  }
  return inputPermission ? (
    <Text variant="caption" tone="muted" className="block">{t.host.remoteInputApprovalHint}</Text>
  ) : null;
}

export function SessionCard({
  session,
  inputPermission,
  canSetUpInputPermission,
  inputBusy,
  showInspector,
  inputRequested = false,
  t,
  onToggleInput,
  checkInputPermission,
  onSetQuality,
  qualityBusy,
  stopping = false,
  actionError,
  onRetry,
  onForceStop,
}: SessionCardProps) {
  const busy = inputBusy || qualityBusy || stopping;
  const inputNeedsPermission = !inputPermission && !session.inputEnabled;
  const inputNeedsSetup = inputNeedsPermission && canSetUpInputPermission;
  const qualitySupported = session.qualityHint != null;
  const qualityPercent = Math.round(
    (session.qualityOverride ?? session.qualityHint ?? 0.5) * 100,
  );
  return (
    <article
      className="space-y-3 border-t border-line py-4 first:border-0"
      aria-label={session.sourceName}
    >
      <div className="grid grid-cols-1 items-start gap-3 min-[760px]:grid-cols-[minmax(0,1fr)_auto]">
        <SessionIdentity session={session} t={t} />
        <SessionActions
          session={session}
          inputBusy={inputBusy}
          inputRequested={inputRequested}
          t={t}
          inputBlocked={inputNeedsPermission && !canSetUpInputPermission}
          inputNeedsSetup={inputNeedsSetup}
          onToggleInput={onToggleInput}
          onForceStop={onForceStop}
          busy={busy}
        />
      </div>
      <SessionInputNotice
        session={session}
        inputPermission={inputPermission}
        needsSetup={inputNeedsSetup}
        busy={busy}
        checkInputPermission={checkInputPermission}
        t={t}
      />
      {session.state !== "running" && <Notice>{t.host.statusChecking}</Notice>}
      <SessionActionError
        error={actionError}
        onRetry={onRetry}
        busy={busy}
        t={t}
      />
      {showInspector && (
        <div className="space-y-4 border-t border-line pt-4">
          {qualitySupported && (
            <QualityOverride
              session={session}
              qualitySupported={qualitySupported}
              qualityPercent={qualityPercent}
              qualityBusy={qualityBusy}
              blocked={busy}
              onSetQuality={onSetQuality}
            />
          )}
          <SessionInspector
            session={session}
            transportLabel={sessionTransportLabel(session, t)}
          />
        </div>
      )}
    </article>
  );
}
export default SessionCard;
