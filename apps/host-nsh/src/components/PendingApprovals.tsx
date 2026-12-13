import { signal, Text, View } from "nsh";
import { t } from "../i18n";
import {
  approvePending,
  hostSources,
  pendingPairings,
  rejectPending,
} from "../store";
import { Badge, Button, Card, DisplayMiniature, Notice } from "../ui/primitives";

export function PendingApprovals() {
  const busyId = signal<string | null>(null);
  const errorMessage = signal<string | null>(null);
  const selectedSources = signal<Record<string, string[]>>({});

  const grantsFor = (pairingId: string): string[] => {
    const chosen = selectedSources()[pairingId];
    if (chosen) return chosen;
    return hostSources().map((s) => s.id);
  };

  const toggleSource = (pairingId: string, sourceId: string) => {
    const current = grantsFor(pairingId);
    const exists = current.includes(sourceId);
    const next = exists
      ? current.filter((id) => id !== sourceId)
      : [...current, sourceId];
    selectedSources.update((prev) => ({ ...prev, [pairingId]: next }));
  };

  const handleApprove = async (id: string) => {
    busyId.set(id);
    errorMessage.set(null);
    try {
      const grants = grantsFor(id);
      await approvePending(id, grants.length > 0 ? grants : undefined);
    } catch (cause) {
      errorMessage.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      busyId.set(null);
    }
  };

  const handleReject = async (id: string) => {
    busyId.set(id);
    errorMessage.set(null);
    try {
      await rejectPending(id);
    } catch (cause) {
      errorMessage.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      busyId.set(null);
    }
  };

  return (
    <If when={pendingPairings().length > 0}>
      <View testID="pending-approvals" class="gap-3">
        <If when={errorMessage()}>
          {(msg) => <Notice tone="error" title={t().host.approveScreensFailed} body={msg()} />}
        </If>
        <Each of={pendingPairings()} key={(item) => item.id}>
          {(item) => (
            <Card testID={`pending-${item().id}`} class="gap-3">
              <View class="flex-row items-start justify-between gap-3">
                <View class="min-w-0 flex-1 gap-1">
                  <View class="flex-row items-center gap-2">
                    <Badge label={t().host.pairApprovalCardTitle} tone="warning" dot />
                    <Text class="text-xs tabular-nums text-muted-foreground">
                      {`${item().expiresInSecs}s`}
                    </Text>
                  </View>
                  <Text class="text-base font-semibold text-foreground">
                    {item().deviceName}
                  </Text>
                  <Text class="text-xs tabular-nums text-muted-foreground">
                    {item().remoteAddr}
                  </Text>
                </View>
              </View>

              <If when={hostSources().length > 0}>
                <View class="gap-2 rounded-(--radius) bg-subtle p-3">
                  <Text class="text-xs font-medium text-muted-foreground">
                    {t().host.sourceAccess}
                  </Text>
                  <View class="flex-row flex-wrap gap-2">
                    <Each of={hostSources()} key={(src) => src.id}>
                      {(src) => {
                        const checked = () => grantsFor(item().id).includes(src().id);
                        return (
                          <Button
                            variant={checked() ? "primary" : "secondary"}
                            size="compact"
                            onPress={() => toggleSource(item().id, src().id)}
                          >
                            <View class="flex-row items-center gap-2">
                              <DisplayMiniature
                                width={src().width}
                                height={src().height}
                                active={checked()}
                              />
                              <Text
                                class={
                                  checked()
                                    ? "text-xs font-medium text-primary-foreground"
                                    : "text-xs font-medium text-foreground"
                                }
                              >
                                {src().name}
                              </Text>
                            </View>
                          </Button>
                        );
                      }}
                    </Each>
                  </View>
                </View>
              </If>

              <View class="flex-row justify-end gap-2">
                <Button
                  testID={`reject-${item().id}`}
                  variant="secondary"
                  label={t().host.pairApprovalDeny}
                  disabled={busyId() === item().id}
                  onPress={() => void handleReject(item().id)}
                />
                <Button
                  testID={`approve-${item().id}`}
                  variant="primary"
                  icon="check"
                  label={t().host.pairApprovalAllow}
                  busy={busyId() === item().id}
                  onPress={() => void handleApprove(item().id)}
                />
              </View>
            </Card>
          )}
        </Each>
      </View>
    </If>
  );
}
