import { Text, View } from "nsh";
import { hostApi } from "../bridge";
import { language, t } from "../i18n";
import {
  copiedFeedback,
  copyToClipboard,
  ensureHostConnected,
  hostAddressLabel,
  hostConnecting,
  hostError,
  hostPlatform,
  hostReady,
  hostSources,
  lanIp,
  openPairingDialog,
  pairedDevices,
  pendingPairings,
  screenPermission,
  workspaceMode,
} from "../store";
import { Button, Card, DisplayMiniature, Notice, Stage } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function IdlePanel(props: { wide: boolean }) {
  const needsDecision = () => pendingPairings().length > 0 || hostError() !== null;
  const needsScreenPerm = () =>
    hostReady() &&
    hostPlatform() === "macos" &&
    !screenPermission() &&
    pairedDevices().length > 0;

  return (
    <View testID="idle-panel" class="gap-4">
      <If when={hostError()}>
        {(message) => (
          <Notice
            testID="host-error-notice"
            tone="error"
            title={t().host.connectionCheckError}
            body={message()}
            action={
              <>
                <Button
                  testID="retry-connect"
                  variant="primary"
                  size="compact"
                  icon="refresh"
                  label={t().common.retry}
                  busy={hostConnecting()}
                  onPress={() => void ensureHostConnected(false)}
                />
                <Button
                  testID="start-sidecar"
                  variant="secondary"
                  size="compact"
                  icon="monitor-up"
                  label={language() === "ko" ? "호스트 시작" : "Start host"}
                  busy={hostConnecting()}
                  onPress={() => void ensureHostConnected(true)}
                />
              </>
            }
          />
        )}
      </If>

      <If when={needsScreenPerm()}>
        <Notice
          testID="screen-perm-notice"
          tone="warning"
          title={t().host.screenPermBannerTitle}
          body={t().host.screenPermBannerDesc}
          action={
            <Button
              variant="primary"
              size="compact"
              icon="settings"
              label={t().host.btnOpenSettings}
              onPress={() => void hostApi.openSystemSettings("screen")}
            />
          }
        />
      </If>

      <Stage
        wide={props.wide}
        title={pairedDevices().length ? t().host.idlePairedTitle : t().host.desktopShare}
        description={pairedDevices().length ? t().host.idlePairedDesc : t().host.idleDesc}
      >
        <Button
          testID="primary-pair-btn"
          variant="primary"
          icon="qr-code"
          label={t().host.btnCreatePairing}
          disabled={!hostReady() || needsDecision() || needsScreenPerm()}
          onPress={() => void openPairingDialog()}
        />
      </Stage>
      <View class={props.wide ? "flex-row items-start gap-4" : "gap-3"}>
        <If when={hostSources().length > 0 && hostReady()}>
          <Card testID="local-displays" class={props.wide ? "min-w-0 flex-1 gap-3" : "gap-3"}>
            <Text class="text-sm font-semibold text-foreground">{t().viewer.screensTab}</Text>
            <Each of={hostSources()} key={(source) => source.id}>
              {(source) => (
                <View class="flex-row items-center gap-3 border-t border-line pt-3">
                  <DisplayMiniature width={source().width} height={source().height} />
                  <View class="min-w-0 flex-1 gap-1">
                    <Text class="text-sm font-medium text-foreground">{source().name}</Text>
                    <Text class="text-xs tabular-nums text-muted-foreground">
                      {`${source().width} × ${source().height}`}
                    </Text>
                  </View>
                </View>
              )}
            </Each>
          </Card>
        </If>
        <View class={props.wide ? "min-w-0 flex-1 gap-2" : "gap-2"}>
          <If when={hostReady() && lanIp()}>
            <Card class="gap-3">
              <Text class="text-sm font-semibold text-foreground">{t().desktopViewer.host}</Text>
              <View class="flex-row flex-wrap items-center justify-between gap-2 border-t border-line pt-3">
                <View class="flex-row items-center gap-2">
                  <Icon name="wifi" size={16} tone="muted" />
                  <Text class="text-sm tabular-nums text-foreground">{hostAddressLabel()}</Text>
                </View>
                <Button
                  testID="copy-address"
                  variant="ghost"
                  size="compact"
                  icon={copiedFeedback() === "address" ? "check" : "copy"}
                  label={copiedFeedback() === "address" ? t().host.codeCopied : t().host.copyAddress}
                  onPress={() => void copyToClipboard("address", hostAddressLabel())}
                />
              </View>
            </Card>
          </If>
          <View class="items-end">
            <Button
              testID="open-viewer-mode"
              variant="ghost"
              size="compact"
              icon="monitor-play"
              label={t().host.desktopConnect}
              onPress={() => workspaceMode.set("viewer")}
            />
          </View>
        </View>
      </View>
    </View>
  );
}
