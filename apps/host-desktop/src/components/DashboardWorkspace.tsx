import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import type { useHostStatus } from "../hooks/useHostStatus";
import type { useSessionActions } from "../hooks/useSessionActions";
import { DesktopModes } from "./DesktopModes";
import { IdleStudioView, type IdleStudioViewProps } from "./IdleStudioView";
import { StreamsListView } from "./StreamsListView";
import { TerminationBanner } from "./SystemAlertBanners";

type DashboardWorkspaceProps = {
  status: ReturnType<typeof useHostStatus>;
  actions: ReturnType<typeof useSessionActions>;
  deviceState: IdleStudioViewProps["deviceState"];
  language: SupportedLanguage;
  t: TranslationSchema;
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

export function DashboardWorkspace({ status, actions, deviceState, language, t, onOpenPairing }: DashboardWorkspaceProps) {
  const viewerAvailable = useDesktopViewer();
  const [showInspector, setShowInspector] = useState(false);
  const isStreaming = status.sessions.length > 0;
  return (
    <>
      {viewerAvailable && (
        <DesktopModes language={language} t={t} onShare={isStreaming ? undefined : onOpenPairing} />
      )}
      {isStreaming ? (
        <StreamsListView
          sessions={status.sessions}
          inputPermission={status.inputPermission}
          inputBusy={actions.inputBusy}
          showInspector={showInspector}
          inputRequestSessions={status.inputRequests.map((request) => request.session)}
          t={t}
          onToggleInspector={() => setShowInspector((prev) => !prev)}
          onToggleInput={actions.toggleSessionInput}
          onSetQuality={actions.setSessionQuality}
          qualityBusy={actions.qualityBusy}
          actionsBusy={actions.actionsBusy}
          actionErrors={actions.actionErrors}
          onRetryAction={actions.retrySessionAction}
          onForceStop={actions.setPendingStopSession}
        />
      ) : !viewerAvailable && (
        <IdleStudioView
          screenReady={status.ready && (status.platform !== "macos" || status.screenPermission)}
          deviceState={deviceState}
          t={t}
          onOpenPairing={onOpenPairing}
        />
      )}
      {status.terminationNotice && (
        <TerminationBanner
          notice={status.terminationNotice}
          language={language}
          t={t}
          onDismiss={status.dismissTerminationNotice}
        />
      )}
    </>
  );
}
