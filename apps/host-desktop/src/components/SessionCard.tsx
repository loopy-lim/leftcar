import { useState } from "react";
import { Square } from "lucide-react";
import { interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import type { SessionRow } from "../sessionTypes";
import QualityOverride from "../QualityOverride";
import SessionInspector from "../SessionInspector";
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
    <div className="min-w-0 space-y-1">
      <div className="flex flex-wrap items-baseline gap-2">
        <h3 className="text-title text-ink font-semibold [overflow-wrap:anywhere]">
          {session.sourceName}
        </h3>
        <Text variant="code" tone="muted">
          · {sessionTransportLabel(session, t)}
        </Text>
      </div>
      {session.deviceName && (
        <Text tone="muted" className="block break-words">
          {session.deviceName}
        </Text>
      )}
      <Text variant="code" tone="muted" className="block break-all">
        {interpolate(t.host.connectedDevice, { addr: session.viewerAddr })}
      </Text>
      <Text variant="code" tone="muted" className="block tabular-nums">
        {session.fps > 0
          ? `${session.fps.toFixed(1)} FPS`
          : t.host.statusChecking}
        {` · ${(session.kbps / 1000).toFixed(1)} Mbps · `}
        {(session.dropped ?? 0) > 0 ? (
          <span className="text-warning font-semibold">
            {interpolate(t.host.droppedFrames, { count: session.dropped ?? 0 })}
          </span>
        ) : (
          t.host.stabilityStable
        )}
      </Text>
    </div>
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
  inputSetupOpen,
  onInputAction,
}: Pick<SessionCardProps, "session" | "inputBusy" | "inputRequested" | "t" | "onForceStop"> & {
  busy: boolean;
  inputBlocked: boolean;
  inputSetupOpen?: boolean;
  onInputAction: () => void;
}) {
  const inputLabel = inputBusy
    ? t.host.remoteInputProcessing
    : session.inputEnabled
      ? t.host.remoteInputAllowed
      : t.host.remoteInputOff;
  return (
    <div className="flex flex-wrap items-center gap-2">
      {inputRequested && !session.inputEnabled && (
        <Badge
          variant="outline"
          accessibilityRole="status"
          className="rounded-md border-warning bg-warning-subtle px-2.5 py-1 text-caption font-semibold text-foreground"
        >
          {t.host.remoteInputRequestedBadge}
        </Badge>
      )}
      <Button
        variant={inputRequested && !session.inputEnabled ? "primary" : "secondary"}
        size="compact"
        busy={inputBusy}
        disabled={inputBlocked || session.state !== "running" || busy}
        onClick={onInputAction}
        aria-expanded={inputSetupOpen}
        title={
          session.inputEnabled
            ? t.host.remoteInputAllowed
            : inputSetupOpen !== undefined ? t.host.setUpAccessibility : t.host.remoteInputApprovalHint
        }
      >
        {inputLabel}
      </Button>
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
    </div>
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
  const [inputSetupOpen, setInputSetupOpen] = useState(false);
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
          inputSetupOpen={inputNeedsSetup ? inputSetupOpen : undefined}
          onInputAction={() => {
            if (inputNeedsSetup) {
              void checkInputPermission().catch(() => undefined);
              setInputSetupOpen((open) => !open);
            } else {
              setInputSetupOpen(false);
              void onToggleInput(session);
            }
          }}
          onForceStop={onForceStop}
          busy={busy}
        />
      </div>
      {inputNeedsSetup && inputSetupOpen && (
        // The stream's own input button stays the primary action of this row.
        <PermissionSetupNotice kind="input" t={t} actionVariant="secondary" checkPermission={checkInputPermission} />
      )}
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
