import { useState } from "react";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import type { useHostStatus } from "../hooks/useHostStatus";
import type { useSessionActions } from "../hooks/useSessionActions";
import { DesktopModes } from "./DesktopModes";
import { StreamsListView } from "./StreamsListView";
import { TerminationBanner } from "./SystemAlertBanners";

type DashboardWorkspaceProps = {
  status: ReturnType<typeof useHostStatus>;
  actions: ReturnType<typeof useSessionActions>;
  language: SupportedLanguage;
  t: TranslationSchema;
  onOpenPairing: () => void;
};

export function DashboardWorkspace({ status, actions, language, t, onOpenPairing }: DashboardWorkspaceProps) {
  const [showInspector, setShowInspector] = useState(false);
  const isStreaming = status.sessions.length > 0;
  return (
    <>
      <DesktopModes t={t} onShare={isStreaming ? undefined : onOpenPairing} />
      {isStreaming && (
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
