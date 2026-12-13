import { Clipboard, Scroll, signal, Text, View } from "nsh";
import { NavPage, OtpInput } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import { connectAndOpenCatalog, nav } from "../store";
import { Button, Card, Field, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function PairingScreen(props: { endpoint?: string }) {
  const mode = signal<"qr" | "code">(props.endpoint ? "code" : "qr");
  const endpointInput = signal(props.endpoint ?? "");
  const qrPayload = signal("");
  const code = signal("");
  const busy = signal(false);
  const error = signal<string | null>(null);

  const handleScanQr = async () => {
    error.set(null);
    try {
      const scanned = await androidHostBridge.scanQrCode();
      if (!scanned) {
        error.set(t().viewer.cameraPermDesc);
        return;
      }
      const parsed = ViewerCore.parseQr(scanned);
      qrPayload.set(scanned);
      endpointInput.set(ViewerCore.formatEndpoint(parsed.host, parsed.port));
      mode.set("code");
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : t().viewer.invalidQrError);
    }
  };

  const handlePasteCode = async () => {
    try {
      const text = await Clipboard.readText();
      const digits = text.replace(/\D/g, "").slice(0, 6);
      if (digits.length > 0) {
        code.set(digits);
        error.set(null);
      }
    } catch {
      // Clipboard unavailable.
    }
  };

  const handleSubmit = async (codeOverride?: string) => {
    const cleanCode = (codeOverride ?? code()).replace(/\D/g, "");
    error.set(null);

    if (cleanCode.length !== 6) {
      error.set(t().viewer.invalidPinError);
      return;
    }

    busy.set(true);
    try {
      let result: { host: string; port: number; paired: boolean };
      if (qrPayload().trim().length > 0) {
        result = await ViewerCore.pairByQr(qrPayload().trim(), cleanCode);
      } else {
        const parsed = ViewerCore.parseEndpoint(endpointInput());
        if (!ViewerCore.isTrustedHost(parsed.host)) {
          error.set(t().viewer.trustedHostError);
          busy.set(false);
          return;
        }
        result = await ViewerCore.pairByCode(parsed.host, parsed.port, cleanCode);
      }
      await ViewerCore.saveRecentHost(result.host, result.host, result.port, null);
      nav.pop();
      await connectAndOpenCatalog({
        host: result.host,
        port: result.port,
        name: result.host,
      });
    } catch (cause) {
      error.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      busy.set(false);
    }
  };

  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <Button
        testID="pairing-back"
        variant="ghost"
        size="compact"
        icon="chevron-left"
        label={t().common.back}
        onPress={() => nav.pop()}
      />
      <Text role="header" class="text-base font-semibold text-foreground">
        {t().viewer.navPairing}
      </Text>
      <View class="w-16" />
    </View>
  );

  return (
    <NavPage
      title={t().viewer.navPairing}
      headerClass="bg-background text-foreground tint-foreground"
      header={header}
    >
      <Scroll class="flex-1 bg-background">
        <View class="mx-auto w-full max-w-[520px] gap-4 p-4 pb-[env(safe-area-inset-bottom)]">
          <View class="flex-row rounded-(--radius) border border-line bg-subtle p-1">
            <Button
              testID="pairing-tab-qr"
              variant={mode() === "qr" ? "primary" : "ghost"}
              size="compact"
              icon="qr-code"
              label={t().viewer.tabQr}
              class="flex-1"
              onPress={() => {
                mode.set("qr");
                error.set(null);
              }}
            />
            <Button
              testID="pairing-tab-code"
              variant={mode() === "code" ? "primary" : "ghost"}
              size="compact"
              icon="keyboard"
              label={t().viewer.tabPin}
              class="flex-1"
              onPress={() => {
                mode.set("code");
                error.set(null);
              }}
            />
          </View>

          <If when={error()}>
            {(msg) => (
              <Notice
                testID="pairing-error"
                tone="error"
                title={t().viewer.errGeneric}
                body={msg()}
              />
            )}
          </If>

          <If
            when={mode() === "qr"}
            else={
              <Card testID="pairing-code-card" class="gap-4">
                <View class="gap-1">
                  <Text class="text-base font-semibold text-foreground">
                    {t().viewer.pinTitle}
                  </Text>
                  <Text class="text-xs text-muted-foreground">
                    {t().viewer.pinDesc}
                  </Text>
                </View>

                <Field
                  testID="pairing-host-input"
                  label={t().viewer.pairingTarget}
                  value={endpointInput()}
                  placeholder={t().viewer.manualPlaceholder}
                  disabled={busy()}
                  onChange={endpointInput.set}
                />

                <View class="items-center gap-3 py-1">
                  <OtpInput
                    testID="pairing-otp"
                    length={6}
                    value={code()}
                    disabled={busy()}
                    accessibilityLabel={t().viewer.pinTitle}
                    cellClass="h-12 w-11 rounded-(--radius) border border-input bg-card text-center text-lg font-bold tabular-nums text-foreground focus-visible:border-ring"
                    groupClass="flex-row gap-2"
                    onChange={({ value }) => {
                      code.set(value);
                      if (error()) error.set(null);
                    }}
                    onComplete={({ value }) => void handleSubmit(value)}
                  />
                  <Button
                    testID="pairing-paste"
                    variant="ghost"
                    size="compact"
                    icon="clipboard"
                    label={t().viewer.pinPaste}
                    onPress={() => void handlePasteCode()}
                  />
                </View>

                <Button
                  testID="pairing-submit"
                  variant="primary"
                  icon="check"
                  label={t().viewer.btnSubmitPin}
                  busy={busy()}
                  onPress={() => void handleSubmit()}
                />
              </Card>
            }
          >
            <Card testID="pairing-qr-card" class="items-center gap-4 py-6">
              <View class="h-14 w-14 items-center justify-center rounded-full bg-subtle">
                <Icon name="camera" size={26} />
              </View>
              <View class="items-center gap-1">
                <Text class="text-base font-semibold text-foreground">
                  {t().viewer.btnQrConnect}
                </Text>
                <Text class="text-center text-xs text-muted-foreground">
                  {t().viewer.qrScanHint}
                </Text>
              </View>
              <Button
                testID="pairing-scan-camera"
                variant="primary"
                icon="camera"
                label={t().viewer.tabQr}
                onPress={() => void handleScanQr()}
              />
              <View class="w-full gap-2 border-t border-line pt-4">
                <Field
                  testID="pairing-qr-paste-input"
                  label={t().desktopViewer.byLink}
                  value={qrPayload()}
                  placeholder="leftcar://pair?..."
                  onChange={qrPayload.set}
                />
                <Button
                  testID="pairing-use-link"
                  variant="secondary"
                  label={t().viewer.tabPin}
                  disabled={!qrPayload().trim()}
                  onPress={() => {
                    try {
                      const parsed = ViewerCore.parseQr(qrPayload().trim());
                      endpointInput.set(
                        ViewerCore.formatEndpoint(parsed.host, parsed.port),
                      );
                      mode.set("code");
                      error.set(null);
                    } catch {
                      error.set(t().viewer.invalidQrError);
                    }
                  }}
                />
              </View>
            </Card>
          </If>

          <Card variant="subtle" class="gap-1.5">
            <Text class="text-xs font-semibold text-foreground">
              {t().viewer.pairingTipTitle}
            </Text>
            <Text class="text-xs text-muted-foreground">
              {t().viewer.pairingTipCode}
            </Text>
            <Text class="text-xs text-muted-foreground">
              {t().viewer.pairingTipNetwork}
            </Text>
          </Card>
        </View>
      </Scroll>
    </NavPage>
  );
}
