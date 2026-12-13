import { cleanup, effect, Scroll, signal, Text, View } from "nsh";
import { NavPage } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import { connectAndOpenCatalog, discoveredHosts, nav } from "../store";
import { Button, Card, Field, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function HostPickerScreen() {
  const address = signal("");
  const displayName = signal("");
  const error = signal<string | null>(null);
  const connecting = signal(false);

  effect(() => {
    void androidHostBridge.startDiscovery().catch(() => undefined);
    cleanup(() => {
      void androidHostBridge.stopDiscovery().catch(() => undefined);
    });
  });

  const submitManual = async () => {
    error.set(null);
    let parsed: { host: string; port: number };
    try {
      parsed = ViewerCore.parseEndpoint(address());
    } catch {
      error.set(t().viewer.invalidHostError);
      return;
    }
    if (!ViewerCore.isTrustedHost(parsed.host)) {
      error.set(t().viewer.trustedHostError);
      return;
    }
    connecting.set(true);
    try {
      const name = displayName().trim() || parsed.host;
      await connectAndOpenCatalog({ host: parsed.host, port: parsed.port, name });
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      connecting.set(false);
    }
  };

  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <Button
        testID="host-back"
        variant="ghost"
        size="compact"
        icon="chevron-left"
        label={t().common.back}
        onPress={() => nav.pop()}
      />
      <Text role="header" class="text-base font-semibold text-foreground">
        {t().viewer.navHost}
      </Text>
      <Button
        testID="host-open-qr"
        variant="ghost"
        size="compact"
        icon="qr-code"
        label={t().viewer.tabQr}
        onPress={() => nav.push({ name: "pairing" })}
      />
    </View>
  );

  return (
    <NavPage
      title={t().viewer.navHost}
      headerClass="bg-background text-foreground tint-foreground"
      header={header}
    >
      <Scroll class="flex-1 bg-background">
        <View class="mx-auto w-full max-w-[560px] gap-4 p-4 pb-[env(safe-area-inset-bottom)]">
          <Card class="gap-3">
            <View class="gap-0.5">
              <Text class="text-sm font-semibold text-foreground">
                {t().viewer.manualTitle}
              </Text>
              <Text class="text-xs text-muted-foreground">
                {t().viewer.manualDesc}
              </Text>
            </View>
            <Field
              testID="manual-name-input"
              label={t().common.myComputer}
              value={displayName()}
              placeholder="MacBook Pro"
              onChange={displayName.set}
            />
            <Field
              testID="manual-host-input"
              label={t().desktopViewer.host}
              value={address()}
              placeholder={t().viewer.manualPlaceholder}
              error={error()}
              returnKeyType="done"
              onChange={(v) => {
                address.set(v);
                if (error()) error.set(null);
              }}
              onSubmit={() => void submitManual()}
            />
            <Button
              testID="manual-connect-btn"
              variant="primary"
              icon="arrow-right"
              label={t().viewer.btnConnectAction}
              busy={connecting()}
              onPress={() => void submitManual()}
            />
          </Card>

          <View class="gap-2">
            <View class="flex-row items-center justify-between">
              <Text class="text-xs font-semibold text-muted-foreground">
                {t().viewer.searchTitle}
              </Text>
              <Button
                variant="ghost"
                size="compact"
                icon="refresh"
                label={t().common.refresh}
                onPress={() => void androidHostBridge.startDiscovery().catch(() => undefined)}
              />
            </View>

            <If
              when={discoveredHosts().length > 0}
              else={
                <Notice
                  tone="info"
                  title={t().viewer.discoveryEmpty}
                  body={t().viewer.troubleshootWifiDesc}
                  action={
                    <Button
                      testID="host-fallback-pair"
                      variant="secondary"
                      size="compact"
                      icon="qr-code"
                      label={t().viewer.btnQrConnect}
                      onPress={() => nav.push({ name: "pairing" })}
                    />
                  }
                />
              }
            >
              <Card class="py-1">
                <Each of={discoveredHosts()} key={(d) => `${d.host}:${d.port}`}>
                  {(d) => (
                    <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                      <View class="flex-row items-center gap-3">
                        <Icon name="laptop" size={18} tone="muted" />
                        <View class="gap-0.5">
                          <Text class="text-sm font-medium text-foreground">
                            {d().name}
                          </Text>
                          <Text class="text-xs tabular-nums text-muted-foreground">
                            {`${d().host}:${d().port}`}
                          </Text>
                        </View>
                      </View>
                      <Button
                        variant="secondary"
                        size="compact"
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
            </If>
          </View>
        </View>
      </Scroll>
    </NavPage>
  );
}
