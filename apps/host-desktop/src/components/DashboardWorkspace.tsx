import { useState } from "react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import type { useHostStatus } from "../hooks/useHostStatus";
import type { useSessionActions } from "../hooks/useSessionActions";
import { DesktopModes } from "./DesktopModes";
import type { IdleStudioViewProps } from "./IdleStudioView";
import { StreamsListView } from "./StreamsListView";
import { PermissionSetupNotice } from "./PermissionSetupNotice";

type DashboardWorkspaceProps = {
  status: ReturnType<typeof useHostStatus>;
  actions: ReturnType<typeof useSessionActions>;
  deviceState: IdleStudioViewProps["deviceState"];
  t: TranslationSchema;
  /** Pairing requests waiting for a decision on this screen. */
  pendingApprovals: number;
  onOpenPairing: () => void;
};

type IdleWorkspaceProps = Pick<
  DashboardWorkspaceProps,
  "status" | "deviceState" | "t" | "onOpenPairing"
> & { decideFirst: boolean };

function IdleWorkspace({ status, deviceState, t, onOpenPairing, decideFirst }: IdleWorkspaceProps) {
  // Screen recording is asked for once a paired viewer can open a screen, not
  // while the computer is still being paired or the device list is still unknown.
  const screenPermissionRequired =
    status.ready && status.platform === "macos" && !status.screenPermission &&
    (deviceState === "paired" || deviceState === "connected");
  if (screenPermissionRequired && !decideFirst) {
    return (
      <>
        <PermissionSetupNotice kind="screen" t={t} />
        <DesktopModes t={t} />
      </>
    );
  }
  return <DesktopModes t={t} onShare={onOpenPairing} shareDisabled={!status.ready || decideFirst} />;
}

export function DashboardWorkspace({ status, actions, deviceState, t, pendingApprovals, onOpenPairing }: DashboardWorkspaceProps) {
  const [showInspector, setShowInspector] = useState(false);
  const isStreaming = status.sessions.length > 0;
  const decideFirst = pendingApprovals > 0 || status.error !== null;
  return isStreaming ? (
    <StreamsListView
      sessions={status.sessions}
      inputPermission={status.inputPermission}
      canSetUpInputPermission={status.ready && status.platform === "macos"}
      inputBusy={actions.inputBusy}
      showInspector={showInspector}
      inputRequestSessions={status.inputRequests.map((request) => request.session)}
      t={t}
      toolbar={<DesktopModes t={t} />}
      onToggleInspector={() => setShowInspector((prev) => !prev)}
      onToggleInput={actions.toggleSessionInput}
      checkInputPermission={status.refreshInputPermission}
      onSetQuality={actions.setSessionQuality}
      qualityBusy={actions.qualityBusy}
      actionsBusy={actions.actionsBusy}
      actionErrors={actions.actionErrors}
      onRetryAction={actions.retrySessionAction}
      onForceStop={actions.setPendingStopSession}
    />
  ) : (
    <IdleWorkspace
      status={status}
      deviceState={deviceState}
      t={t}
      onOpenPairing={onOpenPairing}
      decideFirst={decideFirst}
    />
  );
}
