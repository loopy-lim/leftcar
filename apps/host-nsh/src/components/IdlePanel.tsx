import { Text, View } from "nsh";
import { hostApi } from "../bridge";
import { t } from "../i18n";
import {
  copiedFeedback,
  copyToClipboard,
  ensureHostConnected,
  hostAddressLabel,
  hostConnecting,
  hostError,
  hostPlatform,
  hostReady,
  openPairingDialog,
  pairedDevices,
  pendingPairings,
  screenPermission,
  workspaceMode,
} from "../store";
import { Button, Card, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function IdlePanel() {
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
                  label="Start leftcar-hostd"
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

      <Card class="items-center gap-4 py-8">
        <View class="h-12 w-12 items-center justify-center rounded-full bg-subtle">
          <Icon name="monitor-up" size={24} />
        </View>
        <View class="items-center gap-1">
          <Text role="header" class="text-xl font-semibold text-foreground">
            {t().host.desktopModeTitle}
          </Text>
          <Text class="text-center text-sm text-muted-foreground">
            {t().host.idleDesc}
          </Text>
        </View>

        <View class="flex-row flex-wrap items-center justify-center gap-2">
          <Button
            testID="primary-pair-btn"
            variant={needsDecision() ? "secondary" : "primary"}
            icon="qr-code"
            label={t().host.desktopShare}
            disabled={!hostReady() || needsDecision()}
            onPress={() => void openPairingDialog()}
          />
          <Button
            testID="open-viewer-mode"
            variant="secondary"
            icon="monitor-play"
            label={t().host.desktopConnect}
            onPress={() => workspaceMode.set("viewer")}
          />
        </View>

        <View class="flex-row items-center gap-2 rounded-(--radius) bg-subtle px-3 py-1.5">
          <Icon name="wifi" size={14} tone="muted" />
          <Text class="text-xs font-medium tabular-nums text-foreground">
            {hostAddressLabel()}
          </Text>
          <Button
            testID="copy-address"
            variant="ghost"
            size="compact"
            icon={copiedFeedback() ? "check" : "copy"}
            label={copiedFeedback() ? t().host.addressCopied : t().host.copyAddress}
            onPress={() => void copyToClipboard(hostAddressLabel())}
          />
        </View>
      </Card>
    </View>
  );
}
