import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { MonitorUp, MonitorPlay } from "lucide-react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import { Text, View } from "react-native-web";
import { NativeAction } from "../ui/NativeAction";
import { Heading } from "../ui/Heading";
import { body, muted, row } from "../ui/nativeStyles";

type DesktopModesProps = {
  t: TranslationSchema;
  onShare?: () => void;
  shareDisabled?: boolean;
};

export function DesktopModes({ t, onShare, shareDisabled }: DesktopModesProps) {
  const [viewer, setViewer] = useState<"closed" | "opening" | { error: string }>("closed");
  const connectColor = onShare ? "var(--ui-primary-foreground)" : "var(--ui-primary)";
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
    <Text {...{ role: "status" }} style={muted}>{t.host.desktopViewing}</Text>
  ) : (
    <NativeAction secondary={!onShare} minHeight={44} onPress={() => void connect()}
      icon={<MonitorPlay size={18} color={connectColor} aria-hidden="true" />}
      label={t.host.desktopConnect} />
  );
  const failureNotice = failure && <Text {...{ role: "alert" }} style={body}>{t.host.desktopViewFailed} {failure}</Text>;

  if (!onShare) {
    // While a stream is running the other role is a shortcut beside the list,
    // not a second heading above it.
    return (
      <View style={row}>
        {connectAction}
        {failureNotice}
      </View>
    );
  }
  return (
    <View {...{ role: "region" }} aria-label={t.host.desktopModeTitle}
      style={{ margin: "auto", width: "100%", maxWidth: 512, alignItems: "center", gap: 12, paddingVertical: 24 }}>
      <Heading level={2} style={{ fontSize: 22, lineHeight: 28, textAlign: "center" }}>{t.host.desktopModeTitle}</Heading>
      <View style={[row, { justifyContent: "center" }]}>
        <NativeAction secondary minHeight={44} onPress={onShare} disabled={shareDisabled}
          icon={<MonitorUp size={18} color="var(--ui-primary)" aria-hidden="true" />}
          label={t.host.desktopShare} />
        {connectAction}
      </View>
      {failureNotice}
    </View>
  );
}
