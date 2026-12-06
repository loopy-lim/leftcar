import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MonitorUp, MonitorPlay } from "lucide-react";
import { actionLabelVariants, type TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Text } from "../ui/primitives";

type DesktopModesProps = {
  t: TranslationSchema;
  onShare?: () => void;
};

export function DesktopModes({ t, onShare }: DesktopModesProps) {
  const [viewer, setViewer] = useState<"closed" | "opening" | { error: string }>("closed");
  const viewVariant = onShare ? "primary" : "secondary";

  async function connect() {
    setViewer("opening");
    try {
      await invoke("viewer_open_hub");
      setViewer("closed");
    } catch (error) {
      setViewer({ error: String(error) });
    }
  }

  return (
    <section className={onShare ? "m-auto max-w-lg space-y-3 py-6 text-center" : "space-y-2 self-start"}>
      {onShare && (
        <h2 className="text-heading text-ink font-semibold">{t.host.desktopModeTitle}</h2>
      )}
      <div className={onShare ? "flex flex-wrap items-center justify-center gap-2" : "flex items-center"}>
        {onShare && (
          <Button variant="secondary" onClick={onShare}>
            <MonitorUp size={18} aria-hidden="true" />
            {t.host.desktopShare}
          </Button>
        )}
        {viewer === "opening" ? (
          <Text role="status" tone="muted">{t.host.desktopViewing}</Text>
        ) : (
          <Button variant={viewVariant} onClick={() => void connect()}>
            <MonitorPlay size={18} className={actionLabelVariants({ variant: viewVariant })} aria-hidden="true" />
            {t.host.desktopConnect}
          </Button>
        )}
      </div>
      {typeof viewer === "object" && (
        <Text role="alert">{t.host.desktopViewFailed} {viewer.error}</Text>
      )}
    </section>
  );
}
