import { effect, Scroll, signal, Text, View } from "nsh";
import { NavPage } from "nsh/base";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import { connectedHost, kmOptions, kmStatus, nav } from "../store";
import { Badge, Button, Card, Notice, Toggle } from "../ui/primitives";

export function InputSharingScreen() {
  const busy = signal(false);
  const error = signal<string | null>(null);

  const refresh = async () => {
    try {
      const status = await androidHostBridge.getKmStatus();
      kmStatus.set(status);
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : String(cause));
    }
  };

  effect(() => {
    void refresh();
  });

  const isActive = () =>
    kmStatus().state === "armed" ||
    kmStatus().state === "macToAndroid" ||
    kmStatus().state === "androidToMac";

  const permissionsReady = () =>
    kmStatus().shizukuRunning &&
    kmStatus().shizukuGranted &&
    kmStatus().accessibilityEnabled;

  const canStart = () =>
    kmStatus().available &&
    permissionsReady() &&
    kmOptions().macToAndroid &&
    kmOptions().androidToMac &&
    connectedHost() !== null;

  const handleStart = async () => {
    const peer = connectedHost();
    if (!peer) {
      error.set(t().km.connectionRequired);
      return;
    }
    busy.set(true);
    error.set(null);
    try {
      const next = await androidHostBridge.startKmSharing(peer.host, kmOptions());
      kmStatus.set(next);
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      busy.set(false);
    }
  };

  const handleStop = async () => {
    busy.set(true);
    error.set(null);
    try {
      const next = await androidHostBridge.stopKmSharing();
      kmStatus.set(next);
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      busy.set(false);
    }
  };

  const statusText = () => {
    switch (kmStatus().state) {
      case "preparing":
        return t().km.preparing;
      case "armed":
        return t().km.armed;
      case "macToAndroid":
        return t().km.activeMacToAndroid;
      case "androidToMac":
        return t().km.activeAndroidToMac;
      case "cleanupFailed":
        return t().km.cleanupUnconfirmed;
      default:
        return t().km.off;
    }
  };

  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <Button
        testID="km-back"
        variant="ghost"
        size="compact"
        icon="chevron-left"
        label={t().common.back}
        onPress={() => nav.pop()}
      />
      <Text role="header" class="text-base font-semibold text-foreground">
        {t().km.title}
      </Text>
      <Button
        variant="ghost"
        size="icon"
        icon="refresh"
        accessibilityLabel={t().common.refresh}
        onPress={() => void refresh()}
      />
    </View>
  );

  return (
    <NavPage
      title={t().km.title}
      headerClass="bg-background text-foreground tint-foreground"
      header={header}
    >
      <Scroll class="flex-1 bg-background">
        <View class="mx-auto w-full max-w-[560px] gap-4 p-4 pb-[env(safe-area-inset-bottom)]">
          <Card class="gap-2">
            <View class="flex-row items-center justify-between gap-2">
              <Text class="text-base font-semibold text-foreground">{statusText()}</Text>
              <Badge
                label={isActive() ? "ON" : "OFF"}
                tone={isActive() ? "live" : "neutral"}
                dot
              />
            </View>
            <Text class="text-xs text-muted-foreground">{t().km.description}</Text>
            <If when={!kmStatus().available}>
              <Notice tone="warning" body={t().km.nativeUnavailable} />
            </If>
            <If when={error()}>
              {(msg) => <Notice tone="error" body={msg()} />}
            </If>
          </Card>

          <Card class="gap-3">
            <View class="flex-row items-center justify-between gap-2">
              <Text class="text-sm font-medium text-foreground">{t().km.shizuku}</Text>
              <Badge
                label={
                  kmStatus().shizukuRunning && kmStatus().shizukuGranted
                    ? t().km.ready
                    : t().km.required
                }
                tone={
                  kmStatus().shizukuRunning && kmStatus().shizukuGranted
                    ? "live"
                    : "warning"
                }
              />
            </View>
            <View class="h-px bg-line" />
            <View class="flex-row items-center justify-between gap-2">
              <Text class="text-sm font-medium text-foreground">
                {t().km.accessibility}
              </Text>
              <Badge
                label={kmStatus().accessibilityEnabled ? t().km.ready : t().km.required}
                tone={kmStatus().accessibilityEnabled ? "live" : "warning"}
              />
            </View>
            <View class="flex-row flex-wrap gap-2 pt-1">
              <Button
                variant="secondary"
                size="compact"
                label={t().km.requestShizuku}
                disabled={!kmStatus().available}
                onPress={() => void androidHostBridge.requestShizukuPermission()}
              />
              <Button
                variant="secondary"
                size="compact"
                label={t().km.openAccessibility}
                disabled={!kmStatus().available}
                onPress={() => void androidHostBridge.openAccessibilitySettings()}
              />
            </View>
          </Card>

          <Card class="gap-3">
            <Text class="text-xs text-muted-foreground">{t().km.bothRequired}</Text>
            <View class="flex-row items-center justify-between gap-3">
              <Text class="text-sm font-medium text-foreground">
                {t().km.macToAndroid}
              </Text>
              <Toggle
                checked={kmOptions().macToAndroid}
                disabled={busy()}
                accessibilityLabel={t().km.macToAndroid}
                onChange={(v) =>
                  kmOptions.update((prev) => ({ ...prev, macToAndroid: v }))
                }
              />
            </View>
            <View class="h-px bg-line" />
            <View class="flex-row items-center justify-between gap-3">
              <Text class="text-sm font-medium text-foreground">
                {t().km.androidToMac}
              </Text>
              <Toggle
                checked={kmOptions().androidToMac}
                disabled={busy()}
                accessibilityLabel={t().km.androidToMac}
                onChange={(v) =>
                  kmOptions.update((prev) => ({ ...prev, androidToMac: v }))
                }
              />
            </View>
            <View class="h-px bg-line" />
            <View class="gap-2">
              <Text class="text-xs font-medium text-muted-foreground">
                {t().km.arrangement}
              </Text>
              <View class="flex-row gap-2">
                <Button
                  variant={kmOptions().arrangementSide === "left" ? "primary" : "secondary"}
                  size="compact"
                  label={t().km.left}
                  class="flex-1"
                  disabled={busy() || isActive()}
                  onPress={() =>
                    kmOptions.update((prev) => ({ ...prev, arrangementSide: "left" }))
                  }
                />
                <Button
                  variant={kmOptions().arrangementSide === "right" ? "primary" : "secondary"}
                  size="compact"
                  label={t().km.right}
                  class="flex-1"
                  disabled={busy() || isActive()}
                  onPress={() =>
                    kmOptions.update((prev) => ({ ...prev, arrangementSide: "right" }))
                  }
                />
              </View>
            </View>
          </Card>

          <If
            when={isActive()}
            else={
              <Button
                testID="km-start-btn"
                variant="primary"
                label={t().km.start}
                busy={busy()}
                disabled={!canStart()}
                onPress={() => void handleStart()}
              />
            }
          >
            <Button
              testID="km-stop-btn"
              variant="danger"
              label={t().km.stop}
              busy={busy()}
              onPress={() => void handleStop()}
            />
          </If>
        </View>
      </Scroll>
    </NavPage>
  );
}
