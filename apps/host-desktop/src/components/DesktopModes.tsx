import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MonitorUp, MonitorPlay } from "lucide-react";
import { actionLabelVariants, type SupportedLanguage, type TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Text } from "../ui/primitives";

type DesktopModesProps = {
  language: SupportedLanguage;
  t: TranslationSchema;
  onShare?: () => void;
  shareDisabled?: boolean;
};

export function DesktopModes({ language, t, onShare, shareDisabled }: DesktopModesProps) {
  const [viewer, setViewer] = useState<"closed" | "open" | "failed">("closed");

  async function connect() {
    setViewer("open");
    try {
      await invoke("open_desktop_viewer", { language });
      setViewer("closed");
    } catch {
      setViewer("failed");
    }
  }

  const connectAction = viewer === "open" ? (
    <Text role="status" tone="muted">{t.host.desktopViewing}</Text>
  ) : (
    <Button variant={onShare ? "primary" : "secondary"} onClick={() => void connect()}>
      <MonitorPlay size={18} className={actionLabelVariants({ variant: onShare ? "primary" : "secondary" })} aria-hidden="true" />
      {t.host.desktopConnect}
    </Button>
  );
  if (!onShare) {
    // While a stream is running the other role is a shortcut beside the list,
    // not a second heading above it.
    return (
      <div className="flex flex-wrap items-center gap-2">
        {connectAction}
        {viewer === "failed" && <Text role="alert">{t.host.desktopViewFailed}</Text>}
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
      {viewer === "failed" && <Text role="alert">{t.host.desktopViewFailed}</Text>}
    </section>
  );
}
