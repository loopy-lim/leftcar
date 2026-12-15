import { Scroll, signal, Text, View } from "nsh";
import { AlertDialog, NavPage } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import {
  activeStreams,
  catalog,
  catalogError,
  catalogLoading,
  catalogUnauthorized,
  launchDisplayStream,
  nav,
  preferences,
  refreshCatalog,
  removeSavedHost,
  requestRemoteInput,
  settingsSheetOpen,
  stopDisplayStream,
  updatePreferences,
} from "../store";
import type { DisplayInfo, QualityPreset } from "../types";
import { AppSheet, Badge, Button, Card, DisplayMiniature, Notice, Toggle } from "../ui/primitives";
import { Icon } from "../ui/icons";

const QUALITY_PRESETS: readonly QualityPreset[] = [
  "auto",
  "latency",
  "smooth",
  "balanced",
  "clarity",
];

function presetLabel(preset: QualityPreset): string {
  switch (preset) {
    case "auto":
      return t().viewer.qualityAutoLabel;
    case "latency":
      return t().viewer.qualityLatencyLabel;
    case "smooth":
      return t().viewer.qualitySmoothLabel;
    case "balanced":
      return t().viewer.qualityBalancedLabel;
    case "clarity":
      return t().viewer.qualityClarityLabel;
  }
}

export function CatalogScreen(props: { host: string; port: number; hostName: string }) {
  const openingIndex = signal<number | null>(null);
  const actionError = signal<string | null>(null);
  const diagnosticsResult = signal<string | null>(null);

  const handleOpenDisplay = async (display: DisplayInfo) => {
    openingIndex.set(display.index);
    actionError.set(null);
    try {
      await launchDisplayStream(props.host, props.port, display);
    } catch (cause) {
      actionError.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      openingIndex.set(null);
    }
  };

  const handleRequestInput = async (sessionId: number) => {
    actionError.set(null);
    try {
      await requestRemoteInput(props.host, props.port, sessionId);
    } catch (cause) {
      actionError.set(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const handleForgetHost = async () => {
    const res = await AlertDialog.show({
      title: t().viewer.clearTokenAlertTitle,
      description: t().viewer.clearTokenAlertDesc,
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "clear", label: t().viewer.btnClearToken, role: "destructive" },
      ],
    });
    if (res.action === "clear") {
      await removeSavedHost(props.host, props.port);
      settingsSheetOpen.set(false);
      nav.popToRoot();
    }
  };

  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <Button
        testID="catalog-back"
        variant="ghost"
        size="compact"
        icon="chevron-left"
        label={t().common.back}
        onPress={() => nav.pop()}
      />
      <View class="min-w-0 flex-1 items-center">
        <Text role="header" class="text-sm font-semibold text-foreground">
          {catalog()?.hostName || props.hostName}
        </Text>
        <Text class="text-xs tabular-nums text-muted-foreground">
          {ViewerCore.formatEndpoint(props.host, props.port)}
        </Text>
      </View>
      <View class="flex-row items-center gap-1">
        <Button
          testID="catalog-refresh"
          variant="ghost"
          size="icon"
          icon="refresh"
          accessibilityLabel={t().common.refresh}
          onPress={() => void refreshCatalog(props.host, props.port, props.hostName)}
        />
        <Button
          testID="catalog-settings"
          variant="ghost"
          size="icon"
          icon="settings"
          accessibilityLabel={t().viewer.btnSettings}
          onPress={() => settingsSheetOpen.set(true)}
        />
      </View>
    </View>
  );

  return (
    <NavPage
      title={props.hostName}
      headerClass="bg-background text-foreground tint-foreground"
      headerRight={
        <Button
          variant="ghost"
          size="icon"
          icon="settings"
          accessibilityLabel={t().viewer.btnSettings}
          onPress={() => settingsSheetOpen.set(true)}
        />
      }
      header={header}
    >
      <Scroll class="flex-1 bg-background">
        <View class="mx-auto w-full max-w-[680px] gap-4 p-4 pb-[env(safe-area-inset-bottom)]">
          <If when={catalogError()}>
            {(msg) => (
              <Notice
                testID="catalog-error"
                tone="error"
                title={
                  catalogUnauthorized()
                    ? t().viewer.pairingRequiredTitle
                    : t().viewer.errConnectFailed
                }
                body={catalogUnauthorized()
                  ? t().viewer.pairingRequiredDesc
                  : msg().startsWith("control connection error:")
                    ? t().viewer.troubleshootWifiDesc
                    : msg()}
                action={
                  <>
                    <If when={catalogUnauthorized()}>
                      <Button
                        testID="catalog-repair-btn"
                        variant="primary"
                        size="compact"
                        icon="qr-code"
                        label={t().viewer.tabPin}
                        onPress={() =>
                          nav.push({
                            name: "pairing",
                            endpoint: ViewerCore.formatEndpoint(props.host, props.port),
                          })
                        }
                      />
                    </If>
                    <Button
                      testID="catalog-retry-btn"
                      variant="secondary"
                      size="compact"
                      icon="refresh"
                      label={t().common.retry}
                      onPress={() =>
                        void refreshCatalog(props.host, props.port, props.hostName)
                      }
                    />
                  </>
                }
              />
            )}
          </If>

          <If when={actionError()}>
            {(msg) => <Notice tone="error" title={t().viewer.errGeneric} body={msg()} />}
          </If>

          <If when={activeStreams().length > 0}>
            <View testID="active-streams-section" class="gap-2">
              <Text class="text-xs font-semibold text-muted-foreground">
                {t().viewer.activeStreamsSection}
              </Text>
              <Card class="py-1">
                <Each of={activeStreams()} key={(s) => s.sourceKey}>
                  {(s) => (
                    <View class="flex-row items-center justify-between gap-2 border-b border-line py-3">
                      <View class="min-w-0 flex-1 gap-0.5">
                        <View class="flex-row items-center gap-2">
                          <Text class="text-sm font-semibold text-foreground">
                            {s().displayName}
                          </Text>
                          <Badge label="LIVE" tone="live" dot />
                        </View>
                        <Text class="text-xs tabular-nums text-muted-foreground">
                          {`${s().width} × ${s().height}`}
                        </Text>
                      </View>
                      <View class="flex-row items-center gap-1.5">
                        <Button
                          testID={`request-input-${s().sourceKey}`}
                          variant="secondary"
                          size="compact"
                          icon="keyboard"
                          label={t().desktopViewer.request}
                          onPress={() => void handleRequestInput(s().sessionId)}
                        />
                        <Button
                          testID={`stop-stream-${s().sourceKey}`}
                          variant="danger"
                          size="compact"
                          icon="stop"
                          label={t().common.stop}
                          onPress={() =>
                            void stopDisplayStream(
                              s().sourceKey,
                              props.host,
                              props.port,
                              s().sessionId,
                            )
                          }
                        />
                      </View>
                    </View>
                  )}
                </Each>
              </Card>
            </View>
          </If>

          <If when={!catalogError()}>
            <View testID="display-list" class="gap-3">
              <Text class="text-xl font-bold text-foreground">
                {t().viewer.displaysSectionTitle}
              </Text>

              <If
                when={!catalogLoading()}
                else={
                  <Card class="items-center py-8">
                    <Text class="text-sm text-muted-foreground">
                      {t().viewer.searchingDisplays}
                    </Text>
                  </Card>
                }
              >
                <If
                  when={(catalog()?.displays?.length ?? 0) > 0}
                  else={
                    <Card class="items-center gap-2 py-8">
                      <Icon name="monitor" size={24} tone="muted" />
                      <Text class="text-sm text-muted-foreground">
                        {t().viewer.emptyDisplays}
                      </Text>
                    </Card>
                  }
                >
                  <View class="gap-3">
                    <Each
                      of={catalog()?.displays ?? []}
                      key={(d) => d.sourceId ?? String(d.index)}
                    >
                      {(d) => {
                        const isLive = () =>
                          activeStreams().some(
                            (s) =>
                              s.sourceKey === (d().sourceId ?? `display-${d().index}`),
                          );
                        return (
                          <Card class="flex-row flex-wrap items-center justify-between gap-3">
                            <View class="min-w-0 flex-1 flex-row items-center gap-3">
                              <DisplayMiniature
                                width={d().width}
                                height={d().height}
                                active={isLive()}
                              />
                              <View class="min-w-0 flex-1 gap-0.5">
                                <Text class="text-sm font-semibold text-foreground">
                                  {d().name}
                                </Text>
                                <Text class="text-xs tabular-nums text-muted-foreground">
                                  {`${d().width} × ${d().height}`}
                                </Text>
                              </View>
                            </View>
                            <Button
                              testID={`open-display-${d().index}`}
                              variant={isLive() || d().index !== catalog()?.displays?.[0]?.index ? "secondary" : "primary"}
                              size="compact"
                              icon="monitor-play"
                              label={t().common.open}
                              busy={openingIndex() === d().index}
                              onPress={() => void handleOpenDisplay(d())}
                            />
                          </Card>
                        );
                      }}
                    </Each>
                  </View>
                </If>
              </If>
            </View>
          </If>
        </View>
      </Scroll>

      <AppSheet
        testID="catalog-settings-sheet"
        open={settingsSheetOpen()}
        onOpenChange={settingsSheetOpen.set}
        title={t().viewer.settingsTitle}
        closeLabel={t().viewer.settingsModalClose}
      >
        <Scroll class="max-h-[440px]">
          <View class="gap-4">
            <View class="gap-2">
              <Text class="text-xs font-semibold text-muted-foreground">
                {t().viewer.qualitySettings}
              </Text>
              <View class="flex-row flex-wrap gap-1.5">
                <Each of={QUALITY_PRESETS} key={(p) => p}>
                  {(preset) => (
                    <Button
                      testID={`quality-${preset()}`}
                      variant={
                        preferences().quality === preset() ? "primary" : "secondary"
                      }
                      size="compact"
                      label={presetLabel(preset())}
                      onPress={() => updatePreferences({ quality: preset() })}
                    />
                  )}
                </Each>
              </View>
            </View>

            <Card class="py-1">
              <View class="flex-row items-center justify-between gap-3 py-2.5">
                <Text class="text-sm text-foreground">{t().viewer.audioToggleLabel}</Text>
                <Toggle
                  testID="pref-audio"
                  checked={preferences().audioEnabled}
                  accessibilityLabel={t().viewer.audioToggleLabel}
                  onChange={(v) => updatePreferences({ audioEnabled: v })}
                />
              </View>
              <View class="h-px bg-line" />
              <View class="flex-row items-center justify-between gap-3 py-2.5">
                <Text class="text-sm text-foreground">
                  {t().viewer.cursorOverlayLabel}
                </Text>
                <Toggle
                  testID="pref-cursor"
                  checked={preferences().cursorOverlay}
                  accessibilityLabel={t().viewer.cursorOverlayLabel}
                  onChange={(v) => updatePreferences({ cursorOverlay: v })}
                />
              </View>
              <View class="h-px bg-line" />
              <View class="flex-row items-center justify-between gap-3 py-2.5">
                <Text class="text-sm text-foreground">{t().viewer.fpsToggleLabel}</Text>
                <Toggle
                  testID="pref-fps"
                  checked={preferences().showFps}
                  accessibilityLabel={t().viewer.fpsToggleLabel}
                  onChange={(v) => updatePreferences({ showFps: v })}
                />
              </View>
              <View class="h-px bg-line" />
              <View class="flex-row items-center justify-between gap-3 py-2.5">
                <Text class="text-sm text-foreground">
                  {t().viewer.clipboardShareLabel}
                </Text>
                <Toggle
                  testID="pref-clipboard"
                  checked={preferences().clipboardSync}
                  accessibilityLabel={t().viewer.clipboardShareLabel}
                  onChange={(v) => updatePreferences({ clipboardSync: v })}
                />
              </View>
            </Card>

            <If when={diagnosticsResult()}>
              {(path) => <Notice tone="info" title={t().viewer.diagnosticsExportDone} body={path()} />}
            </If>

            <View class="flex-row flex-wrap gap-2">
              <Button
                variant="secondary"
                size="compact"
                icon="sliders"
                label={t().viewer.diagnosticsExport}
                onPress={async () => {
                  const res = await androidHostBridge.exportDiagnostics();
                  diagnosticsResult.set(res.path);
                }}
              />
              <Button
                testID="forget-host-btn"
                variant="danger"
                size="compact"
                icon="trash"
                label={t().viewer.btnClearToken}
                onPress={() => void handleForgetHost()}
              />
            </View>
          </View>
        </Scroll>
      </AppSheet>
    </NavPage>
  );
}
