import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import type { useHostStatus } from "../hooks/useHostStatus";
import type { useSessionActions } from "../hooks/useSessionActions";
import { DesktopModes } from "./DesktopModes";
import { IdleStudioView, type IdleStudioViewProps } from "./IdleStudioView";
import { StreamsListView } from "./StreamsListView";
import { PermissionSetupNotice } from "./PermissionSetupNotice";

type DashboardWorkspaceProps = {
  status: ReturnType<typeof useHostStatus>;
  actions: ReturnType<typeof useSessionActions>;
  deviceState: IdleStudioViewProps["deviceState"];
  language: SupportedLanguage;
  t: TranslationSchema;
  /** Pairing requests waiting for a decision on this screen. */
  pendingApprovals: number;
  onOpenPairing: () => void;
};

function useDesktopViewer() {
  const [available, setAvailable] = useState(false);
  useEffect(() => {
    let active = true;
    void invoke<boolean>("desktop_viewer_available").then((value) => {
      if (active) setAvailable(value);
    }).catch(() => {});
    return () => {
      active = false;
    };
  }, []);
  return available;
}

type IdleWorkspaceProps = Pick<
  DashboardWorkspaceProps,
  "status" | "deviceState" | "language" | "t" | "onOpenPairing"
> & { viewerAvailable: boolean; decideFirst: boolean };

function IdleWorkspace({ status, deviceState, language, t, onOpenPairing, viewerAvailable, decideFirst }: IdleWorkspaceProps) {
  // Screen recording is asked for once a paired viewer can open a screen, not
  // while the computer is still being paired or the device list is still unknown.
  const screenPermissionRequired =
    status.ready && status.platform === "macos" && !status.screenPermission &&
    (deviceState === "paired" || deviceState === "connected");
  if (screenPermissionRequired && !decideFirst) {
    return (
      <>
        <PermissionSetupNotice kind="screen" t={t} />
        {viewerAvailable && <DesktopModes language={language} t={t} />}
      </>
    );
  }
  return viewerAvailable ? (
    <DesktopModes
      language={language}
      t={t}
      onShare={onOpenPairing}
      shareDisabled={!status.ready || decideFirst}
    />
  ) : (
    <IdleStudioView
      deviceState={deviceState}
      t={t}
      onOpenPairing={onOpenPairing}
      ready={status.ready}
      paused={decideFirst}
    />
  );
}

export function DashboardWorkspace({ status, actions, deviceState, language, t, pendingApprovals, onOpenPairing }: DashboardWorkspaceProps) {
  const viewerAvailable = useDesktopViewer();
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
      toolbar={viewerAvailable ? <DesktopModes language={language} t={t} /> : undefined}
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
      language={language}
      t={t}
      onOpenPairing={onOpenPairing}
      viewerAvailable={viewerAvailable}
      decideFirst={decideFirst}
    />
  );
}
