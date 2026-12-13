import { Text, View } from "nsh";
import { t } from "../i18n";
import {
  closePairingDialog,
  copiedFeedback,
  copyToClipboard,
  pairingError,
  pairingLoading,
  pairingOffer,
  pairingOpen,
  pairingQr,
  refreshPairingOffer,
} from "../store";
import { AppDialog, Button, Notice, QrCodeView } from "../ui/primitives";

function formatPin(code: string): string {
  const digits = code.replace(/\D/g, "");
  if (digits.length === 6) {
    return `${digits.slice(0, 3)} ${digits.slice(3)}`;
  }
  return code;
}

export function PairingDialog() {
  return (
    <AppDialog
      testID="pairing-dialog"
      open={pairingOpen()}
      onOpenChange={(open) => {
        if (!open) void closePairingDialog();
      }}
      title={t().host.pairingModalTitle}
      description={t().host.pairingPanelGuide}
      closeLabel={t().common.close}
      widthClass="w-[420px]"
      footer={
        <>
          <Button
            testID="pairing-refresh"
            variant="secondary"
            icon="refresh"
            label={t().host.pairingNewCode}
            busy={pairingLoading()}
            onPress={() => void refreshPairingOffer()}
          />
          <Button
            testID="pairing-close"
            variant="primary"
            label={t().common.close}
            onPress={() => void closePairingDialog()}
          />
        </>
      }
    >
      <If when={pairingError()}>
        {(msg) => (
          <Notice
            tone="error"
            title={t().host.connectionCheckError}
            body={msg()}
            action={
              <Button
                variant="secondary"
                size="compact"
                icon="refresh"
                label={t().common.retry}
                onPress={() => void refreshPairingOffer()}
              />
            }
          />
        )}
      </If>

      <If when={pairingLoading() && !pairingOffer()}>
        <View class="items-center py-8">
          <Text class="text-sm text-muted-foreground">{t().host.pairingStarting}</Text>
        </View>
      </If>

      <If when={pairingOffer()}>
        {(offer) => (
          <View class="items-center gap-4">
            <If when={pairingQr()}>
              {(qr) => <QrCodeView size={qr().size} modules={qr().modules} pixelSize={188} />}
            </If>

            <View class="items-center gap-1 rounded-(--radius) bg-subtle px-5 py-3">
              <Text class="text-xs font-medium text-muted-foreground">
                {t().host.pairingCodeLabel}
              </Text>
              <Text
                testID="pairing-code"
                class="text-2xl font-bold tracking-widest tabular-nums text-foreground"
              >
                {formatPin(offer().code)}
              </Text>
            </View>

            <Button
              testID="copy-pairing-link"
              variant="secondary"
              size="compact"
              icon={copiedFeedback() ? "check" : "copy"}
              label={copiedFeedback() ? t().host.codeCopied : t().host.copyCode}
              onPress={() => void copyToClipboard(offer().qrPayload)}
            />
          </View>
        )}
      </If>
    </AppDialog>
  );
}
