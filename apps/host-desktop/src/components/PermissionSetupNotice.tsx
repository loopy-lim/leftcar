import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MonitorUp, MousePointer2 } from "lucide-react";
import { actionLabelVariants, type TranslationSchema } from "@leftcar/ui-tokens";
import { Button, Notice, Text } from "../ui/primitives";

type PermissionSetupProps = { t: TranslationSchema; actionVariant?: "primary" | "secondary" } & (
  { kind: "screen" } | { kind: "input"; checkPermission: () => Promise<boolean | null> }
);

export function PermissionSetupNotice(props: PermissionSetupProps) {
  const { t } = props;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showInputRecovery, setShowInputRecovery] = useState(false);
  const screen = props.kind === "screen";
  const Icon = screen ? MonitorUp : MousePointer2;

  async function setUpPermission() {
    setBusy(true);
    setError(null);
    try {
      if (props.kind === "input") {
        if ((await props.checkPermission()) !== false) return;
        const granted = await invoke<boolean>("request_input_permission");
        if (granted && (await props.checkPermission()) !== false) return;
        setShowInputRecovery(true);
      }
      await invoke("open_system_settings", { pane: screen ? "screencapture" : "accessibility" });
    } catch (cause) {
      setError(String(cause instanceof Error ? cause.message : cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Notice className="flex flex-wrap items-center gap-3">
      <div className="min-w-0 flex-[1_1_16rem]">
        <Text className="block font-semibold">
          {screen ? t.host.setupScreenStep : t.host.inputPermBannerTitle}
        </Text>
        <p className="text-caption text-muted-foreground mt-1">
          {screen ? t.host.screenPermBannerDesc : t.host.inputPermBannerDesc}
        </p>
        {showInputRecovery && (
          <p className="text-caption text-muted-foreground mt-1">{t.host.inputPermissionRestartHint}</p>
        )}
        {error && <Text role="alert" className="mt-1 block">{error}</Text>}
      </div>
      <Button
        variant={props.actionVariant}
        busy={busy}
        onClick={() => void setUpPermission()}
      >
        <Icon size={16} className={actionLabelVariants({ variant: props.actionVariant ?? "primary" })} aria-hidden="true" />
        {screen ? t.host.openScreenCaptureSettings : t.host.setUpAccessibility}
      </Button>
    </Notice>
  );
}
