import { Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { hostApi } from "../bridge";
import { interpolate, t } from "../i18n";
import {
  activeSessions,
  busySessionId,
  hostPlatform,
  inputPermission,
  inputRequests,
  sessionErrors,
  setSessionQuality,
  showInspector,
  stopSession,
  toggleSessionInput,
} from "../store";
import type { SessionRow } from "../types";
import { Button, Card, Notice, Toggle } from "../ui/primitives";

const QUALITY_OPTIONS: ReadonlyArray<{ value: number | null; labelKey: "auto" | "smooth" | "balanced" | "clarity" }> = [
  { value: null, labelKey: "auto" },
  { value: 1, labelKey: "smooth" },
  { value: 2, labelKey: "balanced" },
  { value: 3, labelKey: "clarity" },
];

function qualityLabel(key: "auto" | "smooth" | "balanced" | "clarity"): string {
  switch (key) {
    case "auto":
      return t().viewer.qualityAutoLabel;
    case "smooth":
      return t().viewer.qualitySmoothLabel;
    case "balanced":
      return t().viewer.qualityBalancedLabel;
    case "clarity":
      return t().viewer.qualityClarityLabel;
  }
}

export function StreamsPanel() {
  const hasInputRequest = (sessionId: number) =>
    inputRequests().some((req) => req.session === sessionId);

  const confirmStop = async (row: SessionRow) => {
    const result = await AlertDialog.show({
      title: t().host.stopModalTitle,
      description: interpolate(t().host.stopModalSummary, {
        device: row.deviceName || row.sourceName,
        source: row.sourceName,
      }),
      actions: [
        { id: "cancel", label: t().host.btnKeepStreaming, role: "cancel" },
        { id: "stop", label: t().host.btnConfirmStop, role: "destructive" },
      ],
    });
    if (result.action === "stop") {
      await stopSession(row.session);
    }
  };

  return (
    <View testID="streams-panel" class="gap-3">
      <View class="flex-row items-center justify-between gap-2">
        <Text role="header" class="text-lg font-semibold text-foreground">
          {t().host.activeSectionHeading}
        </Text>
        <Button
          testID="toggle-inspector"
          variant="ghost"
          size="compact"
          icon={showInspector() ? "chevron-up" : "chevron-down"}
          label={showInspector() ? t().host.hideMetrics : t().host.showMetrics}
          onPress={() => showInspector.update((v) => !v)}
        />
      </View>

      <View class="gap-3">
        <Each of={activeSessions()} key={(row) => row.session}>
          {(row) => {
            const busy = () => busySessionId() === row().session;
            const err = () => sessionErrors()[row().session];
            return (
              <Card testID={`session-${row().session}`} class="gap-3">
                <View class="flex-row items-center justify-between gap-4 pb-1">
                  <View class="min-w-0 flex-1 gap-1">
                    <View class="flex-row items-center gap-2">
                      <View class="h-2 w-2 rounded-full bg-live" />
                      <Text class="text-xs font-semibold text-live">{t().host.liveBadge}</Text>
                    </View>
                    <Text class="text-lg font-semibold text-foreground">{row().sourceName}</Text>
                    <Text class="text-sm text-muted-foreground">{row().deviceName || row().viewerAddr}</Text>
                  </View>

                  <Button
                    testID={`stop-session-${row().session}`}
                    variant="danger"
                    icon="stop"
                    label={t().host.stopShare}
                    busy={busy()}
                    onPress={() => void confirmStop(row())}
                  />
                </View>

                <If when={!inputPermission() && hostPlatform() === "macos"}>
                  <Notice
                    tone="warning"
                    title={t().host.inputPermBannerTitle}
                    body={t().host.inputPermBannerDesc}
                    action={
                      <Button
                        testID={`open-accessibility-${row().session}`}
                        variant="secondary"
                        size="compact"
                        icon="settings"
                        label={t().host.btnOpenSettings}
                        onPress={() => void hostApi.openSystemSettings("accessibility").catch(() => {
                          sessionErrors.update((errors) => ({ ...errors, [row().session]: t().host.permissionErrorGuide }));
                        })}
                      />
                    }
                  />
                </If>

                <If when={hasInputRequest(row().session) && !row().inputEnabled}>
                  <Notice
                    tone="warning"
                    title={t().host.remoteInputRequestedBadge}
                    body={t().host.remoteInputApprovalHint}
                    action={
                      <Button
                        variant="primary"
                        size="compact"
                        icon="keyboard"
                        label={t().host.pairApprovalAllow}
                        disabled={!inputPermission()}
                        busy={busy()}
                        onPress={() => void toggleSessionInput(row())}
                      />
                    }
                  />
                </If>

                <View class="flex-row flex-wrap items-center justify-between gap-3 rounded-(--radius) bg-subtle px-3 py-2.5">
                  <View class="flex-row items-center gap-2.5">
                    <Toggle
                      testID={`input-toggle-${row().session}`}
                      checked={row().inputEnabled}
                      disabled={busy() || (!inputPermission() && !row().inputEnabled)}
                      accessibilityLabel={t().host.remoteControlLabel}
                      onChange={() => void toggleSessionInput(row())}
                    />
                    <View class="gap-0.5">
                      <Text class="text-xs font-medium text-foreground">
                        {t().host.remoteControlLabel}
                      </Text>
                      <Text class="text-xs tabular-nums text-muted-foreground">
                        {row().inputEnabled
                          ? `${t().host.remoteInputAllowed} · ${row().inputRateHz} Hz`
                          : t().host.remoteInputOff}
                      </Text>
                    </View>
                  </View>

                  <View class="flex-row flex-wrap items-center gap-1">
                    <Each of={QUALITY_OPTIONS} key={(opt) => opt.labelKey}>
                      {(opt) => {
                        const selected = () =>
                          (row().qualityOverride ?? null) === opt().value;
                        return (
                          <Button
                            variant={selected() ? "primary" : "ghost"}
                            size="compact"
                            label={qualityLabel(opt().labelKey)}
                            disabled={busy()}
                            onPress={() => void setSessionQuality(row(), opt().value)}
                          />
                        );
                      }}
                    </Each>
                  </View>
                </View>

                <If when={showInspector()}>
                  <View
                    testID={`inspector-${row().session}`}
                    class="flex-row flex-wrap gap-4 border-t border-line pt-2.5"
                  >
                    <View class="gap-0.5">
                      <Text class="text-xs text-muted-foreground">{row().viewerAddr}</Text>
                      <Text class="text-sm font-semibold tabular-nums text-foreground">{`${row().fps.toFixed(1)} fps`}</Text>
                    </View>
                    <View class="gap-0.5">
                      <Text class="text-xs text-muted-foreground">{t().host.bitrate}</Text>
                      <Text class="text-sm font-semibold tabular-nums text-foreground">
                        {`${Math.round(row().kbps)} kbps`}
                      </Text>
                    </View>
                    <View class="gap-0.5">
                      <Text class="text-xs text-muted-foreground">RTT</Text>
                      <Text class="text-sm font-semibold tabular-nums text-foreground">
                        {row().receiverRttMs != null
                          ? `${row().receiverRttMs!.toFixed(1)} ms`
                          : "—"}
                      </Text>
                    </View>
                    <View class="gap-0.5">
                      <Text class="text-xs text-muted-foreground">{t().desktopViewer.drops}</Text>
                      <Text class="text-sm font-semibold tabular-nums text-foreground">
                        {`${(row().dropped ?? 0) + (row().networkDropped ?? 0)}`}
                      </Text>
                    </View>
                    <View class="gap-0.5">
                      <Text class="text-xs text-muted-foreground">Transport</Text>
                      <Text class="text-sm font-semibold tabular-nums text-foreground">
                        {row().mediaTransport || "UDP"}
                      </Text>
                    </View>
                  </View>
                </If>

                <If when={err()}>
                  {(message) => (
                    <Notice
                      tone="error"
                      title={t().host.stopFailed}
                      body={message()}
                    />
                  )}
                </If>
              </Card>
            );
          }}
        </Each>
      </View>
    </View>
  );
}
