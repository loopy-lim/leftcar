import { View, useWindowDimensions } from "react-native";
import { Monitor, MonitorPlay } from "lucide-react-native";
import { cn } from "@leftcar/ui-tokens";
import type { DisplayInfo } from "./control";
import type { useCatalogModel } from "./use-catalog-model";
import { useAppLanguage } from "./i18n";
import { Action, Label, VisualIcon } from "./ui/primitives";

type Model = ReturnType<typeof useCatalogModel>;

export function CatalogDisplays({ displays, model, split }: { displays: DisplayInfo[]; model: Model; split: boolean }) {
  const { width } = useWindowDimensions();
  const wide = width >= 600 && !split;
  const { t } = useAppLanguage();
  return (
    <View className={cn("gap-y-2", wide && "flex-row flex-wrap")}>
      {displays.map((display, i) => (
        <View key={display.sourceId || display.index} className={cn(wide && "w-1/2", wide && (i % 2 ? "pl-1" : "pr-1"))}>
          <View className={cn("min-w-0 rounded-lg bg-subtle", wide ? "grow items-start gap-2 p-3" : "flex-row items-center gap-2 px-3 py-1.5")}>
            <View className={cn("min-w-0 flex-row items-center gap-2", wide ? "w-full" : "flex-1")}>
              <VisualIcon icon={Monitor} size={16} />
              <View className="min-w-0 flex-1">
                <Label className="font-semibold" numberOfLines={2}>{display.name}</Label>
                {display.index === 0 && <Label variant="caption" tone="muted">{t.viewer.primaryDisplay}</Label>}
              </View>
            </View>
            <Action
              icon={MonitorPlay} size="compact" className={wide ? "ml-6 mt-auto self-start" : "shrink-0"}
              variant={display === model.displays[0] && !model.streams.length ? "primary" : "secondary"}
              busy={model.launchingIndex === display.index}
              disabled={!model.connected || model.launchingIndex !== null || model.switchingSession !== null}
              accessibilityLabel={`${model.streams.length ? t.viewer.openNewWindow : t.common.open}: ${display.name}`}
              label={t.common.open} onPress={() => void model.openDisplay(display)}
            />
          </View>
        </View>
      ))}
    </View>
  );
}
