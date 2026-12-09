import { View } from "react-native";
import type { ReactNode } from "react";
import { Laptop, MonitorPlay, QrCode, Search, Unplug, X } from "lucide-react-native";
import { cn } from "@leftcar/ui-tokens";
import type { TranslationSchema } from "../i18n";
import { formatHostEndpoint, type HostEndpoint } from "../pairing";
import { findSavedComputer, type RecentHostItem } from "../recent-hosts";
import { Action, Label, Surface, VisualIcon } from "../ui/primitives";
import { RecentHostQuickConnect } from "./RecentHostQuickConnect";

function ComputerRow({ name, status, children }: { name: string; status?: string; children: ReactNode }) {
  return (
    <View className="min-h-16 flex-row flex-wrap items-center gap-3 px-3 py-3">
      <View className="min-w-32 flex-1 flex-row items-center gap-3">
        <VisualIcon icon={Laptop} size={24} />
        <View className="min-w-0 flex-1 gap-1">
          <Label variant="title" numberOfLines={2}>{name}</Label>
          {status && <Label variant="caption" tone="muted" accessibilityLiveRegion="polite">{status}</Label>}
        </View>
      </View>
      {children}
    </View>
  );
}

function FirstComputer({ t, wide, onAdd }: { t: TranslationSchema; wide: boolean; onAdd: () => void }) {
  return (
    <Surface variant="plain" className={cn("items-start gap-4 rounded-lg bg-subtle p-5", wide && "flex-row items-center gap-5")}>
      <View className="items-center justify-center rounded-lg bg-surface p-3">
        <VisualIcon icon={Laptop} size={32} />
      </View>
      <View className={cn("gap-1", wide && "min-w-0 flex-1")}>
        <Label variant="title" accessibilityRole="header">{t.viewer.emptyComputersTitle}</Label>
        <Label tone="muted">{t.viewer.emptyComputersDescription}</Label>
      </View>
      <Action icon={QrCode} className={!wide ? "self-stretch" : undefined} onPress={onAdd} label={t.viewer.addComputer} />
    </Surface>
  );
}

export function HomeComputers({ saved, selected, checking, autoConnecting, signal, t, wide, recovery, onBeginSavedHostOpen, onFinishSavedHostOpen, onError, onAdd, onFind, onOpen, onDisconnect, onCancel }: {
  saved: RecentHostItem[] | undefined;
  selected: HostEndpoint | null;
  checking: boolean;
  autoConnecting: boolean;
  signal: AbortSignal | undefined;
  t: TranslationSchema;
  wide: boolean;
  recovery?: ReactNode;
  onBeginSavedHostOpen: (signal: AbortSignal) => boolean;
  onFinishSavedHostOpen: (signal: AbortSignal) => void;
  onError: (message: string | null) => void;
  onAdd: () => void;
  onFind: () => void;
  onOpen: () => void;
  onDisconnect: () => void;
  onCancel: () => void;
}) {
  const selectedItem = selected ? findSavedComputer(saved ?? [], selected) ?? { ...selected, lastConnected: 0 } : undefined;
  const items = selectedItem && !saved?.includes(selectedItem)
    ? [selectedItem, ...(saved ?? [])]
    : saved ?? [];
  const hasComputers = items.length > 0;
  return (
    <View className="gap-4">
      <View className="flex-row flex-wrap items-center justify-between gap-2">
        <Label variant="heading" accessibilityRole="header" className="min-w-32 flex-1">{t.viewer.computersTitle}</Label>
        {(hasComputers || saved === undefined) && (
          <Action icon={QrCode} variant="secondary" size="compact" onPress={onAdd} label={t.viewer.addComputer} />
        )}
      </View>
      {recovery}
      {hasComputers ? (
        <View className="gap-1 overflow-hidden rounded-lg bg-surface py-1">
          {items.map((item, index) => {
            const connected = item === selectedItem;
            const primary = connected || (!selected && index === 0);
            const name = typeof item.name === "string" ? item.name.trim() : "";
            const endpoint = formatHostEndpoint(item.host, item.port);
            const duplicate = !!name && items.some((other) => other !== item && other.name === name);
            const status = connected || (index === 0 && autoConnecting)
              ? checking ? t.viewer.connectingToHost : t.viewer.connectedBadge
              : t.viewer.computerSaved;
            return (
              <ComputerRow key={endpoint} name={name || endpoint} status={duplicate ? `${endpoint} · ${status}` : status}>
                {connected ? (
                  <Action icon={MonitorPlay} size="compact" disabled={checking} onPress={onOpen} label={t.viewer.btnViewDisplays} />
                ) : (
                  <RecentHostQuickConnect
                    signal={signal}
                    item={item}
                    addressLabel={duplicate ? endpoint : undefined}
                    primary={primary}
                    disabled={checking}
                    onBegin={onBeginSavedHostOpen}
                    onFinished={onFinishSavedHostOpen}
                    onError={onError}
                  />
                )}
              </ComputerRow>
            );
          })}
        </View>
      ) : saved === undefined ? (
        <Label tone="muted" accessibilityLiveRegion="polite">{t.viewer.computersLoading}</Label>
      ) : (
        <FirstComputer t={t} wide={wide} onAdd={onAdd} />
      )}
      <View className="flex-row flex-wrap gap-1">
        <Action icon={Search} variant="ghost" size="compact" onPress={onFind} label={t.viewer.findComputers} />
        {selected && <Action icon={Unplug} variant="ghost" size="compact" disabled={checking} onPress={onDisconnect} label={t.common.disconnect} />}
        {autoConnecting && hasComputers && <Action icon={X} variant="ghost" size="compact" onPress={onCancel} label={t.common.cancel} />}
      </View>
    </View>
  );
}
