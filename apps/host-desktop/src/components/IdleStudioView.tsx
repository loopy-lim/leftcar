import { ArrowRight, Laptop, MonitorCheck, QrCode, Smartphone } from "lucide-react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import { Button } from "../ui/primitives";
export interface IdleStudioViewProps {
  t: TranslationSchema;
  onOpenPairing: () => void;
  deviceState: "unknown" | "unpaired" | "paired" | "connected";
  /** The host has answered at least once; until then the action cannot work. */
  ready: boolean;
  /** Another decision or failure on this screen takes precedence over pairing. */
  paused: boolean;
}
export function IdleStudioView({
  t,
  onOpenPairing,
  deviceState,
  ready,
  paused,
}: IdleStudioViewProps) {
  const [title, description] = {
    unknown: [t.host.checkingHost],
    unpaired: [t.host.idleTitle, t.host.idleDesc],
    paired: [t.host.idlePairedTitle, t.host.idlePairedDesc],
    connected: [t.host.idleConnectedTitle, t.host.idleConnectedDesc],
  }[deviceState];
  const DeviceIcon = deviceState === "connected" ? MonitorCheck : Laptop;
  // Pairing is the only action this window starts itself: a viewer opens the
  // screen to share, so a paired computer waits instead of offering "share".
  const pairingAction =
    deviceState === "unpaired" ? "primary" : deviceState === "paired" || deviceState === "connected" ? "secondary" : null;
  return (
    <section className={deviceState !== "unknown"
      ? "mx-auto flex w-full max-w-2xl flex-1 flex-col items-center justify-center gap-3 py-4 text-center"
      : "flex w-full max-w-lg flex-col items-start gap-3 py-2"
    }>
      {deviceState !== "unknown" && (
        <div className="flex items-center gap-3 text-ink" aria-hidden="true">
          <span className="grid size-10 place-items-center rounded-lg border border-outline bg-surface"><DeviceIcon size={20} /></span>
          <ArrowRight size={16} className="text-muted-foreground" />
          <span className="grid size-10 place-items-center rounded-lg border border-outline bg-surface"><Smartphone size={18} /></span>
        </div>
      )}
      <div className="space-y-1">
        <h2 className="text-heading text-ink font-semibold">{title}</h2>
        {description && <p className="text-body text-muted-foreground">{description}</p>}
      </div>
      {pairingAction && (
        <Button
          variant={pairingAction}
          disabled={!ready || paused}
          onClick={onOpenPairing}
          title={`${t.host.btnCreatePairing} (${t.host.shortcutPair})`}
        >
          <QrCode size={18} aria-hidden="true" />
          {t.host.btnCreatePairing}
        </Button>
      )}
    </section>
  );
}
export default IdleStudioView;
