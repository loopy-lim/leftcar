import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MonitorUp, MonitorPlay } from "lucide-react";
import { actionLabelVariants, type TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Text } from "../ui/primitives";

type DesktopModesProps = {
  t: TranslationSchema;
  onShare?: () => void;
  shareDisabled?: boolean;
};

export function DesktopModes({ t, onShare, shareDisabled }: DesktopModesProps) {
  const [viewer, setViewer] = useState<"closed" | "opening" | { error: string }>("closed");
  const viewVariant = onShare ? "primary" : "secondary";
  const failure = typeof viewer === "object" ? viewer.error : null;

  async function connect() {
    setViewer("opening");
    try {
      await invoke("viewer_open_hub");
      setViewer("closed");
    } catch (error) {
      setViewer({ error: String(error) });
    }
  }

  const connectAction = viewer === "opening" ? (
    <Text role="status" tone="muted">{t.host.desktopViewing}</Text>
  ) : (
    <Button variant={viewVariant} onClick={() => void connect()}>
      <MonitorPlay size={18} className={actionLabelVariants({ variant: viewVariant })} aria-hidden="true" />
      {t.host.desktopConnect}
    </Button>
  );
  const failureNotice = failure && <Text role="alert">{t.host.desktopViewFailed} {failure}</Text>;

  if (!onShare) {
    // While a stream is running the other role is a shortcut beside the list,
    // not a second heading above it.
    return (
      <div className="flex flex-wrap items-center gap-2">
        {connectAction}
        {failureNotice}
      </div>
    );
  }
  return (
    <section className="m-auto flex w-full max-w-lg flex-col items-center gap-3 py-6 text-center">
      <h2 className="text-heading text-ink font-semibold">{t.host.desktopModeTitle}</h2>
      <div className="flex flex-wrap items-center justify-center gap-2">
        <Button variant="secondary" onClick={onShare} disabled={shareDisabled}>
          <MonitorUp size={18} aria-hidden="true" />
          {t.host.desktopShare}
        </Button>
        {connectAction}
      </div>
      {failureNotice}
    </section>
  );
}
