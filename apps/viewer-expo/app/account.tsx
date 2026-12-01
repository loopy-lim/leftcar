import { ScrollView, View } from "react-native";
import { router } from "expo-router";
import { Globe, QrCode } from "lucide-react-native";
import { useAppLanguage } from "../src/i18n";
import { Action, Label, SafeArea, VisualIcon } from "../src/ui/primitives";

export default function RemoteConnectionHelp() {
  const { t } = useAppLanguage();
  return (
    <SafeArea className="flex-1 bg-canvas" edges={["left", "right", "bottom"]}>
      <ScrollView className="flex-1" contentContainerClassName="mx-auto w-full max-w-xl gap-3 px-4 pb-5 pt-3">
        <View className="items-start gap-3">
          <VisualIcon icon={Globe} size={20} />
          <Label variant="heading">{t.viewer.remoteHelpTitle}</Label>
          <Label tone="muted">{t.viewer.remoteHelpBody}</Label>
          <Action icon={QrCode} onPress={() => router.replace("/pairing")} label={t.viewer.btnQrConnect} />
        </View>
        <View className="gap-3 border-t border-outline pt-4">
          <Label variant="caption" tone="muted">{t.viewer.remoteHelpPairing}</Label>
          <Label variant="caption" tone="muted">{t.viewer.remoteHelpNetwork}</Label>
        </View>
      </ScrollView>
    </SafeArea>
  );
}
