import { View } from "react-native";
import type { ReactNode } from "react";
import { ArrowRight, Laptop, MonitorPlay, QrCode, Search } from "lucide-react-native";
import type { TranslationSchema } from "../i18n";
import { formatHostEndpoint, type HostEndpoint } from "../pairing";
import { findSavedComputer, type RecentHostItem } from "../recent-hosts";
import { Action, Label, Surface, VisualIcon } from "../ui/primitives";
import { RecentHostQuickConnect } from "./RecentHostQuickConnect";

function ComputerRow({ name, status, children }: { name: string; status?: string; children: ReactNode }) {
  return (
    <View className="min-h-16 flex-row flex-wrap items-center gap-x-3 gap-y-1 border-b border-outline py-2">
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

export function HomeComputers({ saved, selected, checking, autoConnecting, signal, t, onBeginSavedHostOpen, onFinishSavedHostOpen, onError, onAdd, onFind, onOpen, onDisconnect, onCancel }: {
  saved: RecentHostItem[] | undefined;
  selected: HostEndpoint | null;
  checking: boolean;
  autoConnecting: boolean;
  signal: AbortSignal | undefined;
  t: TranslationSchema;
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
    <View className="gap-3">
      <View className="flex-row flex-wrap items-center justify-between gap-2">
        <Label variant="heading" className="min-w-32 flex-1">{t.viewer.computersTitle}</Label>
        {(hasComputers || saved === undefined) && (
          <Action icon={QrCode} variant="secondary" size="compact" onPress={onAdd} label={t.viewer.addComputer} />
        )}
      </View>
      {hasComputers ? (
        <View className="border-t border-outline">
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
        <Surface variant="card" className="items-start gap-2.5">
          <View className="flex-row items-center gap-2">
            <View className="rounded-md border border-outline bg-subtle p-2"><VisualIcon icon={Laptop} size={20} /></View>
            <VisualIcon icon={ArrowRight} size={16} />
            <View className="rounded-md border border-outline bg-subtle p-2"><VisualIcon icon={QrCode} size={20} /></View>
          </View>
          <View className="max-w-md gap-1">
            <Label variant="title">{t.viewer.emptyComputersTitle}</Label>
            <Label tone="muted">{t.viewer.emptyComputersDescription}</Label>
          </View>
          <Action icon={QrCode} onPress={onAdd} label={t.viewer.addComputer} />
        </Surface>
      )}
      <View className="flex-row flex-wrap gap-1">
        <Action icon={Search} variant="ghost" size="compact" onPress={onFind} label={t.viewer.findComputers} />
        {selected && <Action variant="ghost" size="compact" disabled={checking} onPress={onDisconnect} label={t.common.disconnect} />}
        {autoConnecting && hasComputers && <Action variant="ghost" size="compact" onPress={onCancel} label={t.common.cancel} />}
      </View>
    </View>
  );
}
