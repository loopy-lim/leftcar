import { Scroll, Text, View, windowSize } from "nsh";
import { AlertDialog, NavPage } from "nsh/base";
import { androidHostBridge } from "../hostBridge";
import { language, t, toggleLanguage } from "../i18n";
import {
  clearAllSavedHosts,
  connectAndOpenCatalog,
  cycleThemeMode,
  discoveredHosts,
  nav,
  recentHosts,
  recentLoading,
  removeSavedHost,
  themeMode,
  usbState,
} from "../store";
import type { RecentHost } from "../types";
import { Badge, Button, Card } from "../ui/primitives";
import { DisplaySketch, FrameMark } from "../ui/Frames";
import { Icon, type IconName } from "../ui/icons";

export function HomeScreen() {
  const embedded = androidHostBridge.isEmbedded();
  const wide = () => windowSize().width >= 720;

  const themeIcon = (): IconName => {
    const mode = themeMode();
    if (mode === "light") return "sun";
    if (mode === "dark") return "moon";
    return "laptop";
  };

  const confirmRemove = async (hostItem: RecentHost) => {
    const res = await AlertDialog.show({
      title: t().viewer.deleteHost,
      description: `${hostItem.name} (${hostItem.host}:${hostItem.port})`,
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "remove", label: t().viewer.deleteHost, role: "destructive" },
      ],
    });
    if (res.action === "remove") {
      await removeSavedHost(hostItem.host, hostItem.port);
    }
  };

  const confirmClearAll = async () => {
    const res = await AlertDialog.show({
      title: t().viewer.clearRecentAlertTitle,
      description: t().viewer.clearRecentAlertDesc,
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "clear", label: t().viewer.clearRecentHosts, role: "destructive" },
      ],
    });
    if (res.action === "clear") {
      await clearAllSavedHosts();
    }
  };

  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <View class="flex-row items-center gap-2">
        <FrameMark />
        <Text role="header" class="text-base font-semibold text-foreground">Leftcar</Text>
      </View>
      <View class="flex-row items-center gap-1">
        <Button
          testID="viewer-toggle-lang"
          variant="ghost"
          size="compact"
          label={language() === "ko" ? "EN" : "한국어"}
          accessibilityLabel={t().common.toggleLanguage}
          onPress={toggleLanguage}
        />
        <Button
          testID="viewer-toggle-theme"
          variant="ghost"
          size="icon"
          icon={themeIcon()}
          accessibilityLabel={t().common.theme}
          onPress={cycleThemeMode}
        />
        <Button
          testID="viewer-open-help"
          variant="ghost"
          size="icon"
          icon="globe"
          accessibilityLabel={t().viewer.remoteHelpTitle}
          onPress={() => nav.push({ name: "help" })}
        />
      </View>
    </View>
  );

  return (
    <NavPage
      title={t().viewer.computersTitle}
      headerVisible={false}
    >
      {header}
      <Scroll class="flex-1 bg-background">
        <View
          class={`mx-auto w-full gap-4 p-4 pb-[env(safe-area-inset-bottom)] ${
            wide() ? "max-w-[760px]" : "max-w-[500px]"
          }`}
        >
          <If when={usbState().attached}>
            <Card testID="usb-ready-card" class="flex-row items-center justify-between gap-3">
              <View class="flex-row items-center gap-3">
                <Icon name="usb" size={20} tone="live" />
                <View class="gap-0.5">
                  <Text class="text-sm font-semibold text-foreground">
                    {t().viewer.usbAttached}
                  </Text>
                  <Text class="text-xs tabular-nums text-muted-foreground">
                    {usbState().hostAddress ?? "127.0.0.1:7777"}
                  </Text>
                </View>
              </View>
              <Button
                variant="primary"
                size="compact"
                icon="monitor-play"
                label={t().common.connect}
                onPress={() =>
                  void connectAndOpenCatalog({
                    host: usbState().hostAddress ?? "127.0.0.1",
                    port: 7777,
                    name: "USB Host",
                  })
                }
              />
            </Card>
          </If>

          <If
            when={!recentLoading()}
            else={
              <Card class="items-center py-8">
                <Text class="text-sm text-muted-foreground">
                  {t().viewer.computersLoading}
                </Text>
              </Card>
            }
          >
            <If
              when={recentHosts().length > 0}
              else={
                <View
                  testID="home-first-run"
                  class={`gap-5 rounded-(--radius-card) border border-border bg-card ${wide() ? "flex-row items-center p-7" : "p-5"}`}
                >
                  <View class="items-center justify-center">
                    <DisplaySketch />
                  </View>
                  <View class={`gap-4 ${wide() ? "min-w-0 flex-1" : ""}`}>
                    <View class="gap-1.5">
                      <Text class="text-xl font-semibold text-foreground">
                        {t().viewer.emptyComputersTitle}
                      </Text>
                      <Text class="text-sm leading-5 text-muted-foreground">
                        {t().viewer.emptyComputersDescription}
                      </Text>
                    </View>
                    <View class={`gap-2 ${wide() ? "flex-row flex-wrap" : ""}`}>
                      <Button
                        testID="home-primary-add"
                        variant={usbState().attached ? "secondary" : "primary"}
                        icon={embedded ? "qr-code" : "plus"}
                        label={t().viewer.addComputer}
                        onPress={() => nav.push({ name: "pairing" })}
                      />
                      <Button
                        testID="home-find-host"
                        variant="secondary"
                        icon="wifi"
                        label={t().viewer.findComputers}
                        onPress={() => nav.push({ name: "host" })}
                      />
                    </View>
                  </View>
                </View>
              }
            >
              <View class="gap-2.5">
                <View class="flex-row flex-wrap items-center justify-between gap-2">
                  <Text class="text-lg font-semibold text-foreground">
                    {t().viewer.recentHostsTitle}
                  </Text>
                  <View class="flex-row items-center gap-1.5">
                    <Button
                      testID="home-add-computer"
                      variant="secondary"
                      size="compact"
                      icon="plus"
                      label={t().viewer.addComputer}
                      onPress={() => nav.push({ name: "host" })}
                    />
                    <Button
                      testID="home-clear-recent"
                      variant="ghost"
                      size="compact"
                      label={t().viewer.clearRecentHosts}
                      onPress={() => void confirmClearAll()}
                    />
                  </View>
                </View>

                <Card class="py-1">
                  <Each of={recentHosts()} key={(h) => `${h.host}:${h.port}`}>
                    {(h) => (
                      <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                        <View class="min-w-0 flex-1 flex-row items-center gap-3">
                          <View class="h-11 w-11 items-center justify-center rounded-(--radius) bg-subtle">
                            <Icon name="laptop" size={23} tone="live" />
                          </View>
                          <View class="min-w-0 flex-1 gap-0.5">
                            <Text class="text-sm font-semibold text-foreground">
                              {h().name}
                            </Text>
                            <Text class="text-xs tabular-nums text-muted-foreground">
                              {`${h().host}:${h().port}`}
                            </Text>
                          </View>
                        </View>
                        <View class="flex-row items-center gap-1">
                          <Button
                            testID={`open-host-${h().host}`}
                            variant="primary"
                            size="compact"
                            icon="arrow-right"
                            label={t().common.connect}
                            onPress={() =>
                              void connectAndOpenCatalog({
                                host: h().host,
                                port: h().port,
                                name: h().name,
                              })
                            }
                          />
                          <Button
                            variant="ghost"
                            size="icon"
                            icon="trash"
                            accessibilityLabel={t().viewer.deleteHost}
                            onPress={() => void confirmRemove(h())}
                          />
                        </View>
                      </View>
                    )}
                  </Each>
                </Card>
              </View>
            </If>
          </If>

          <If when={discoveredHosts().length > 0}>
            <View class="gap-2">
              <Text class="text-xs font-semibold text-muted-foreground">
                {t().desktopViewer.nearby}
              </Text>
              <Card class="py-1">
                <Each of={discoveredHosts()} key={(d) => `${d.host}:${d.port}`}>
                  {(d) => (
                    <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                      <View class="min-w-0 flex-1 gap-0.5">
                        <View class="flex-row items-center gap-2">
                          <Text class="text-sm font-medium text-foreground">
                            {d().name}
                          </Text>
                          <Badge label="LAN" tone="live" dot />
                        </View>
                        <Text class="text-xs tabular-nums text-muted-foreground">
                          {`${d().host}:${d().port}`}
                        </Text>
                      </View>
                      <Button
                        variant="secondary"
                        size="compact"
                        icon="arrow-right"
                        label={t().common.connect}
                        onPress={() =>
                          void connectAndOpenCatalog({
                            host: d().host,
                            port: d().port,
                            name: d().name,
                          })
                        }
                      />
                    </View>
                  )}
                </Each>
              </Card>
            </View>
          </If>

          <Card class="flex-row items-center justify-between gap-3">
            <View class="min-w-0 flex-1 flex-row items-center gap-3">
              <Icon name="keyboard" size={20} tone="muted" />
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-semibold text-foreground">
                  {t().km.title}
                </Text>
                <Text class="text-xs text-muted-foreground">
                  {t().km.description}
                </Text>
              </View>
            </View>
            <Button
              testID="home-open-km"
              variant="secondary"
              size="compact"
              icon="chevron-right"
              label={t().common.open}
              onPress={() => nav.push({ name: "input-sharing" })}
            />
          </Card>
        </View>
      </Scroll>
    </NavPage>
  );
}
