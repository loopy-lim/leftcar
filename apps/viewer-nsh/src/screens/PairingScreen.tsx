import { Clipboard, Scroll, signal, Text, View } from "nsh";
import { NavPage, OtpInput } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "../hostBridge";
import { t } from "../i18n";
import { connectAndOpenCatalog, nav } from "../store";
import { Button, Card, Field, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function PairingScreen(props: { endpoint?: string }) {
  const canScan = androidHostBridge.isEmbedded();
  const mode = signal<"qr" | "code">(props.endpoint || !canScan ? "code" : "qr");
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
              variant={mode() === "qr" ? "secondary" : "ghost"}
              size="compact"
              icon={canScan ? "qr-code" : "clipboard"}
              label={canScan ? t().viewer.tabQr : t().desktopViewer.byLink}
              class="flex-1"
              onPress={() => {
                mode.set("qr");
                error.set(null);
              }}
            />
            <Button
              testID="pairing-tab-code"
              variant={mode() === "code" ? "secondary" : "ghost"}
              size="compact"
              icon="keyboard"
              label={t().viewer.tabPin}
              class="flex-1"
              onPress={() => {
                if (mode() !== "code") qrPayload.set("");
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
                <View class="gap-1.5 border-b border-line pb-4">
                  <Text class="text-base font-semibold text-foreground">
                    {t().viewer.pinTitle}
                  </Text>
                  <Text class="text-sm text-muted-foreground">
                    {t().viewer.pinDesc}
                  </Text>
                </View>

                <Field
                  testID="pairing-host-input"
                  label={t().viewer.pairingTarget}
                  value={endpointInput()}
                  placeholder={t().viewer.manualPlaceholder}
                  disabled={busy()}
                  onChange={(value) => {
                    qrPayload.set("");
                    endpointInput.set(value);
                  }}
                />

                <View class="items-center gap-3 py-1">
                  <OtpInput
                    testID="pairing-otp"
                    length={6}
                    value={code()}
                    disabled={busy()}
                    accessibilityLabel={t().viewer.pinTitle}
                    cellClass="h-12 w-9 rounded-(--radius) border border-input bg-card text-center text-lg font-bold tabular-nums text-foreground focus-visible:border-ring"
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
            <Card testID="pairing-qr-card" class="gap-4">
              <View class="w-full items-center gap-2 py-3">
                <View class="h-11 w-11 items-center justify-center rounded-(--radius) bg-subtle">
                  <Icon name={canScan ? "qr-code" : "clipboard"} size={23} tone="muted" />
                </View>
                <Text class="text-base font-semibold text-foreground">
                  {canScan ? t().viewer.btnQrConnect : t().desktopViewer.byLink}
                </Text>
                <Text class="text-center text-sm text-muted-foreground">
                  {canScan ? t().viewer.qrScanHint : t().desktopViewer.link}
                </Text>
              </View>
              <If when={canScan}>
                <Button
                  testID="pairing-scan-camera"
                  variant="primary"
                  icon="camera"
                  label={t().viewer.tabQr}
                  onPress={() => void handleScanQr()}
                />
              </If>
              <View class="w-full gap-2 border-t border-line pt-4">
                <Field
                  testID="pairing-qr-paste-input"
                  label={t().desktopViewer.byLink}
                  value={qrPayload()}
                  placeholder={t().desktopViewer.link}
                  onChange={qrPayload.set}
                />
                <Button
                  testID="pairing-use-link"
                  variant={canScan ? "secondary" : "primary"}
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
