import { ChevronDown, ChevronUp } from "lucide-react";
import { interpolate, type TranslationSchema } from "@leftcar/ui-tokens";
import type { ReactNode } from "react";
import type { SessionRow } from "../sessionTypes";
import type { SessionActionKind } from "../hooks/useSessionActions";
import { View } from "react-native-web";
import { Heading } from "../ui/Heading";
import { row } from "../ui/nativeStyles";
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
    <View {...{ role: "region" }} style={{ gap: 12 }} aria-label={label}>
      <View style={row}>
        <Heading level={2} style={{ fontSize: 16, lineHeight: 22 }}>{t.host.activeSectionHeading}</Heading>
        <View style={[row, { marginLeft: "auto", gap: 4, maxWidth: "100%" }]}>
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
        </View>
      </View>
      <View>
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
      </View>
    </View>
  );
}
export default StreamsListView;
