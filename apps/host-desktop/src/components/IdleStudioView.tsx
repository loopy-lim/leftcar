import { ArrowRight, Laptop, MonitorCheck, QrCode, Smartphone } from "lucide-react";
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
  const DeviceIcon = deviceState === "connected" ? MonitorCheck : Laptop;
  const ready = deviceState !== "unknown" && screenReady;
  return (
    <section className={ready
      ? "mx-auto flex w-full max-w-2xl flex-1 flex-col items-center justify-center gap-4 py-6 text-center"
      : "flex w-full max-w-lg flex-col items-start gap-4 py-2"
    }>
      {ready && (
        <div className="flex items-center gap-3 text-ink" aria-hidden="true">
          <span className="grid size-14 place-items-center rounded-xl border border-outline bg-surface"><DeviceIcon size={26} /></span>
          <ArrowRight size={16} className="text-muted-foreground" />
          <span className="grid size-14 place-items-center rounded-xl border border-outline bg-surface"><Smartphone size={24} /></span>
        </div>
      )}
      <div className="space-y-1">
        <h2 className="text-heading text-ink font-semibold">{title}</h2>
        {description && <p className="text-body text-muted-foreground">{description}</p>}
      </div>
      {deviceState === "unpaired" && (
        <div className="flex flex-col items-start gap-2">
          <Button
            variant={screenReady ? "primary" : "secondary"}
            onClick={onOpenPairing}
            title={`${t.host.btnCreatePairing} (${t.host.shortcutPair})`}
          >
            <QrCode size={18} aria-hidden="true" />
            {t.host.btnCreatePairing}
          </Button>
          {!screenReady && <Text variant="caption" tone="muted">{t.host.setupPairStep}</Text>}
        </div>
      )}
    </section>
  );
}
export default IdleStudioView;
