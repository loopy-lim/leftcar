import { ChevronDown, ChevronUp } from "lucide-react";
import { interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import type { ReactNode } from "react";
import type { SessionRow } from "../sessionTypes";
import type { SessionActionKind } from "../hooks/useSessionActions";
import { Button } from "../ui/primitives";
import { SessionCard } from "./SessionCard";
export interface StreamsListViewProps {
  sessions: SessionRow[];
  inputPermission: boolean;
  canSetUpInputPermission: boolean;
  inputBusy: number | null;
  showInspector: boolean;
  inputRequestSessions?: number[];
  /** Another way to use this computer, offered beside the list heading. */
  toolbar?: ReactNode;
  t: TranslationSchema;
  onToggleInspector: () => void;
  onToggleInput: (session: SessionRow) => Promise<void>;
  checkInputPermission: () => Promise<boolean | null>;
  onSetQuality: (session: SessionRow, quality: number | null) => Promise<void>;
  qualityBusy: number | null;
  actionsBusy?: Record<number, SessionActionKind>;
  actionErrors?: Record<number, string>;
  onRetryAction?: (session: number) => void;
  onForceStop: (session: SessionRow) => void;
}
export function StreamsListView({
  sessions,
  inputPermission,
  canSetUpInputPermission,
  inputBusy,
  showInspector,
  inputRequestSessions = [],
  toolbar,
  t,
  onToggleInspector,
  onToggleInput,
  checkInputPermission,
  onSetQuality,
  qualityBusy,
  actionsBusy = {},
  actionErrors = {},
  onRetryAction,
  onForceStop,
}: StreamsListViewProps) {
  const requestedSessions = new Set(inputRequestSessions);
  const label = interpolate(t.host.activeSectionTitle, { count: sessions.length });
  return (
    <section className="space-y-3" aria-label={label}>
      <div className="flex flex-wrap items-center gap-2">
        {/* The live count stays in the title bar; repeating it here is noise. */}
        <h2 className="text-title text-ink font-semibold">{t.host.activeSectionHeading}</h2>
        <div className="ml-auto flex flex-wrap items-center gap-1">
          {toolbar}
          <Button
            variant="ghost"
            size="compact"
            className="-mr-2.5"
            onClick={onToggleInspector}
            aria-expanded={showInspector}
          >
            {showInspector ? t.host.hideMetrics : t.host.showMetrics}
            {showInspector ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
          </Button>
        </div>
      </div>
      <div>
        {sessions.map((session) => (
          <SessionCard
            key={session.session}
            session={session}
            inputPermission={inputPermission}
            canSetUpInputPermission={canSetUpInputPermission}
            inputBusy={
              actionsBusy[session.session] === "input" ||
              inputBusy === session.session
            }
            showInspector={showInspector}
            inputRequested={requestedSessions.has(session.session)}
            t={t}
            onToggleInput={onToggleInput}
            checkInputPermission={checkInputPermission}
            onSetQuality={onSetQuality}
            qualityBusy={
              actionsBusy[session.session] === "quality" ||
              qualityBusy === session.session
            }
            stopping={actionsBusy[session.session] === "stop"}
            actionError={actionErrors[session.session]}
            onRetry={
              onRetryAction ? () => onRetryAction(session.session) : undefined
            }
            onForceStop={onForceStop}
          />
        ))}
      </div>
    </section>
  );
}
export default StreamsListView;
