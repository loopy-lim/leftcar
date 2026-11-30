import { View } from "react-native";
import type { ReactNode } from "react";
import type { TranslationSchema } from "../i18n";
import type { HostEndpoint } from "../pairing";
import type { RecentHostItem } from "../recent-hosts";
import { Action, Label } from "../ui/primitives";
import { RecentHostQuickConnect } from "./RecentHostQuickConnect";

function matchesEndpoint(item: RecentHostItem, endpoint: HostEndpoint) {
  return item.port === endpoint.port && (item.host === endpoint.host || item.aliases?.includes(endpoint.host));
}

function ComputerRow({ name, status, children }: { name: string; status?: string; children: ReactNode }) {
  return (
    <View className="min-h-20 flex-row flex-wrap items-center gap-x-4 gap-y-2 border-b border-outline py-3">
      <View className="min-w-32 flex-1 gap-1">
        <Label variant="title" numberOfLines={2}>{name}</Label>
        {status && <Label variant="caption" tone="muted" accessibilityLiveRegion="polite">{status}</Label>}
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
  const selectedItem = selected && saved?.find(item => matchesEndpoint(item, selected));
  const items = selected && !selectedItem
    ? [{ ...selected, lastConnected: 0 }, ...(saved ?? [])]
    : saved ?? [];
  const hasComputers = items.length > 0;
  return (
    <View className="gap-3">
      <View className="flex-row flex-wrap items-center justify-between gap-2">
        <Label variant="heading" className="min-w-32 flex-1">{t.viewer.computersTitle}</Label>
        {(hasComputers || saved === undefined) && (
          <Action variant="secondary" size="compact" onPress={onAdd} label={t.viewer.addComputer} />
        )}
      </View>
      {hasComputers ? (
        <View className="border-t border-outline">
          {items.map((item, index) => {
            const connected = !!selected && matchesEndpoint(item, selected);
            const primary = connected || (!selected && index === 0);
            const name = "name" in item && item.name ? item.name : item.host;
            const status = connected || (index === 0 && autoConnecting)
              ? checking ? t.viewer.connectingToHost : t.viewer.connectedBadge
              : t.viewer.computerSaved;
            return (
              <ComputerRow key={`${item.host}:${item.port}`} name={name} status={status}>
                {connected ? (
                  <Action size="compact" disabled={checking} onPress={onOpen} label={t.viewer.btnViewDisplays} />
                ) : (
                  <RecentHostQuickConnect
                    signal={signal}
                    item={item}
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
        <View className="max-w-md items-start gap-3 border-t border-outline pt-4">
          <Label variant="title">{t.viewer.emptyComputersTitle}</Label>
          <Label tone="muted">{t.viewer.emptyComputersDescription}</Label>
          <Action onPress={onAdd} label={t.viewer.addComputer} />
        </View>
      )}
      <View className="flex-row flex-wrap gap-1">
        <Action variant="ghost" size="compact" onPress={onFind} label={t.viewer.findComputers} />
        {selected && <Action variant="ghost" size="compact" disabled={checking} onPress={onDisconnect} label={t.common.disconnect} />}
        {autoConnecting && hasComputers && <Action variant="ghost" size="compact" onPress={onCancel} label={t.common.cancel} />}
      </View>
    </View>
  );
}
