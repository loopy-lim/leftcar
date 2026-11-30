import { ScrollView, View } from "react-native";
import { router } from "expo-router";
import { useAppLanguage } from "../src/i18n";
import { Action, Label, SafeArea } from "../src/ui/primitives";

export default function RemoteConnectionHelp() {
  const { t } = useAppLanguage();
  return (
    <SafeArea className="flex-1 bg-canvas" edges={["left", "right", "bottom"]}>
      <ScrollView className="flex-1" contentContainerClassName="mx-auto w-full max-w-xl gap-5 px-4 pb-8 pt-5">
        <View className="gap-2">
          <Label variant="heading">{t.viewer.remoteHelpTitle}</Label>
          <Label tone="muted">{t.viewer.remoteHelpBody}</Label>
        </View>
        <View className="gap-3 border-t border-outline pt-4">
          <Label>{t.viewer.remoteHelpPairing}</Label>
          <Label>{t.viewer.remoteHelpNetwork}</Label>
          <Action className="self-start" onPress={() => router.replace("/pairing")} label={t.viewer.btnQrConnect} />
        </View>
      </ScrollView>
    </SafeArea>
  );
}
