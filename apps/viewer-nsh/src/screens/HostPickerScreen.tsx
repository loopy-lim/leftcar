import { cleanup, Scroll, signal, Text, View } from "nsh";
import { NavPage } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import { connectAndOpenCatalog, discoveredHosts, nav } from "../store";
import { Button, Card, Field, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function HostPickerScreen() {
  const embedded = androidHostBridge.isEmbedded();
  const address = signal("");
  const displayName = signal("");
  const error = signal<string | null>(null);
  const connecting = signal(false);

  const searching = signal(false);
  const searchFailed = signal(false);
  let disposed = false;

  async function search() {
    if (searching()) return;
    searching.set(true);
    searchFailed.set(false);
    try {
      if (embedded) {
        await androidHostBridge.startDiscovery();
      } else {
        const results = await ViewerCore.nearby();
        if (!disposed) discoveredHosts.set(results);
      }
    } catch {
      if (!disposed) searchFailed.set(true);
    } finally {
      if (!disposed) searching.set(false);
    }
  }

  void search();
  cleanup(() => {
    disposed = true;
    if (embedded) void androidHostBridge.stopDiscovery().catch(() => undefined);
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
        icon={embedded ? "qr-code" : "plus"}
        label={embedded ? t().viewer.tabQr : t().viewer.addComputer}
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
          <View class="gap-2">
            <View class="flex-row items-center justify-between">
              <Text class="text-lg font-bold text-foreground">
                {t().viewer.searchTitle}
              </Text>
              <Button
                variant="ghost"
                size="compact"
                icon="refresh"
                label={t().common.refresh}
                busy={searching()}
                onPress={() => void search()}
              />
            </View>

            <If
              when={discoveredHosts().length > 0}
              else={
                <Notice
                  tone="info"
                  title={searching() ? t().viewer.searching : searchFailed() ? t().viewer.discoveryFailed : t().viewer.discoveryEmpty}
                  body={t().viewer.troubleshootWifiDesc}
                  action={
                    <Button
                      testID="host-fallback-pair"
                      variant="secondary"
                      size="compact"
                      icon={embedded ? "qr-code" : "keyboard"}
                      label={embedded ? t().viewer.btnQrConnect : t().viewer.tabPin}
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
                      <View class="min-w-0 flex-1 flex-row items-center gap-3">
                        <Icon name="laptop" size={18} tone="muted" />
                        <View class="min-w-0 flex-1 gap-0.5">
                          <Text class="text-sm font-medium text-foreground">
                            {d().name}
                          </Text>
                          <Text class="text-xs tabular-nums text-muted-foreground">
                            {`${d().host}:${d().port}`}
                          </Text>
                        </View>
                      </View>
                      <Button
                        testID={`nearby-${d().host}`}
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
            </If>
          </View>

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
        </View>
      </Scroll>
    </NavPage>
  );
}
