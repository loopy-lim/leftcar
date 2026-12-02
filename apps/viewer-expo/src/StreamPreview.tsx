import { useState } from "react";
import { Image, NativeModules, Platform, View } from "react-native";
import { Image as ImageIcon, X } from "lucide-react-native";
import type { ActiveStream } from "./catalog-model-types";
import { useAppLanguage } from "./i18n";
import { Action, Label } from "./ui/primitives";

type Preview = { status: "idle" | "pending" | "unavailable" } | { status: "ready"; uri: string };

function PreviewAction({ stream, generation }: { stream: ActiveStream; generation?: string }) {
  const { t } = useAppLanguage();
  const [preview, setPreview] = useState<Preview>({ status: "idle" });
  const { reservation, port } = stream;
  const ownsStream = () => Boolean(generation && reservation?.port === port && reservation.isOpen && reservation.generation === generation);

  async function capture() {
    setPreview({ status: "pending" });
    try {
      const uri: string | null = ownsStream()
        ? await NativeModules.StreamLauncher?.captureStreamPreview?.(`src-${port}`, generation)
        : null;
      setPreview(uri && ownsStream() ? { status: "ready", uri } : { status: "unavailable" });
    } catch {
      setPreview({ status: "unavailable" });
    }
  }

  if (preview.status === "ready" && ownsStream()) {
    return (
      <View className="gap-2">
        <Image accessible accessibilityLabel={`${stream.sourceName} · ${t.viewer.previewScreen}`} source={{ uri: preview.uri }} resizeMode="contain" className="h-40 w-full" onError={() => setPreview({ status: "unavailable" })} />
        <Action label={t.common.close} accessibilityLabel={`${t.viewer.previewScreen}: ${stream.sourceName} · ${t.common.close}`} icon={X} size="compact" variant="ghost" onPress={() => setPreview({ status: "idle" })} />
      </View>
    );
  }
  return (
    <View className="gap-1">
      <Action label={t.viewer.previewScreen} accessibilityLabel={`${t.viewer.previewScreen}: ${stream.sourceName}`} icon={ImageIcon} size="compact" variant="ghost" className="self-start" busy={preview.status === "pending"} onPress={capture} />
      {preview.status === "unavailable" && <Label accessibilityLiveRegion="polite">{t.viewer.previewUnavailable}</Label>}
    </View>
  );
}

export default function StreamPreview({ stream }: { stream: ActiveStream }) {
  if (Platform.OS !== "android") return null;
  const generation = stream.reservation?.generation;
  const key = JSON.stringify([stream.session, stream.port, generation, stream.sourceIndex, stream.sourceId]);
  return <PreviewAction key={key} stream={stream} generation={generation} />;
}
