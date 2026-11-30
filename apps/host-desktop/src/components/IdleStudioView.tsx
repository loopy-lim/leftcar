import type { TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Text } from "../ui/primitives";
export interface IdleStudioViewProps {
  t: TranslationSchema;
  onOpenPairing: () => void;
  screenReady?: boolean;
  deviceState: "unknown" | "unpaired" | "paired" | "connected";
}
export function IdleStudioView({
  t,
  onOpenPairing,
  screenReady = true,
  deviceState,
}: IdleStudioViewProps) {
  const [title, description] = {
    unknown: [t.host.checkingHost],
    unpaired: [t.host.idleTitle, t.host.idleDesc],
    paired: [t.host.idlePairedTitle, t.host.idlePairedDesc],
    connected: [t.host.idleConnectedTitle, t.host.idleConnectedDesc],
  }[deviceState];
  return (
    <section className="w-full max-w-lg space-y-4">
      <div className="space-y-1">
        <h2 className="text-title text-ink font-semibold">{title}</h2>
        {description && <p className="text-body text-muted">{description}</p>}
      </div>
      {deviceState === "unpaired" && (
        <div className="flex flex-col items-start gap-2">
          <Button
            variant={screenReady ? "primary" : "secondary"}
            onClick={onOpenPairing}
            title={`${t.host.btnCreatePairing} (${t.host.shortcutPair})`}
          >
            {t.host.btnCreatePairing}
          </Button>
          <Text variant="caption" tone="muted">
            {screenReady ? t.host.idleHint : t.host.setupPairStep}
          </Text>
        </div>
      )}
    </section>
  );
}
export default IdleStudioView;
