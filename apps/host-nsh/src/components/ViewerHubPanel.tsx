import { effect, signal, Text, View } from "nsh";
import { AlertDialog, OtpInput } from "nsh/base";
import { desktopViewerApi } from "../bridge";
import { t } from "../i18n";
import type { DesktopComputer, RemoteDisplay } from "../types";
import { openRemoteScreen } from "./RemoteScreen";
import { AppDialog, Button, Card, DisplayMiniature, Field, Notice } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function ViewerHubPanel() {
  const computers = signal<DesktopComputer[]>([]);
  const loading = signal(true);
  const scanning = signal(false);
  const nearby = signal<DesktopComputer[] | null>(null);
  const scanFailed = signal(false);

  async function search() {
    scanning.set(true);
    scanFailed.set(false);
    nearby.set(null);
    try {
      nearby.set(await desktopViewerApi.nearby());
    } catch {
      scanFailed.set(true);
    } finally {
      scanning.set(false);
    }
  }
  const selected = signal<DesktopComputer | null>(null);
  const displays = signal<RemoteDisplay[]>([]);
  const catalogLoading = signal(false);
  const catalogError = signal<string | null>(null);
  const needsPairing = signal(false);

  const addOpen = signal(false);
  const addName = signal("");
  const addAddress = signal("");
  const addError = signal<string | null>(null);

  const pairOpen = signal(false);
  const pairCode = signal("");
  const pairBusy = signal(false);
  const pairError = signal<string | null>(null);

  const loadComputers = async () => {
    loading.set(true);
    try {
      const list = await desktopViewerApi.listComputers();
      computers.set(list);
    } catch {
      computers.set([]);
    } finally {
      loading.set(false);
    }
  };

  effect(() => {
    void loadComputers();
  });

  const openComputer = async (computer: DesktopComputer) => {
    selected.set(computer);
    displays.set([]);
    catalogLoading.set(true);
    catalogError.set(null);
    needsPairing.set(false);
    try {
      const raw = await desktopViewerApi.fetchCatalog(computer.host, computer.port);
      if (selected() !== computer) return;
      const parsed = JSON.parse(raw) as { displays?: RemoteDisplay[] };
      displays.set(parsed.displays ?? []);
    } catch (cause) {
      if (selected() !== computer) return;
      const message = cause instanceof Error ? cause.message : String(cause);
      displays.set([]);
      catalogError.set(message);
      if (/unauthorized|pairing required|401/i.test(message)) {
        needsPairing.set(true);
      }
    } finally {
      if (selected() === computer) catalogLoading.set(false);
    }
  };

  const submitAddComputer = async () => {
    addError.set(null);
    try {
      const parsed = desktopViewerApi.parseEndpoint(addAddress());
      if (!desktopViewerApi.isTrustedHost(parsed.host)) {
        addError.set(t().viewer.trustedHostError);
        return;
      }
      const next = await desktopViewerApi.saveComputer(
        addName().trim() || parsed.host,
        parsed.host,
        parsed.port,
      );
      computers.set(next);
      addName.set("");
      addAddress.set("");
      addOpen.set(false);
    } catch (cause) {
      addError.set(cause instanceof Error ? cause.message : String(cause));
    }
  };

  const confirmRemoveComputer = async (computer: DesktopComputer) => {
    const res = await AlertDialog.show({
      title: t().viewer.deleteHost,
      description: `${computer.name} (${computer.host}:${computer.port})`,
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "remove", label: t().viewer.deleteHost, role: "destructive" },
      ],
    });
    if (res.action === "remove") {
      const next = await desktopViewerApi.removeComputer(computer.host, computer.port);
      computers.set(next);
      if (selected()?.host === computer.host && selected()?.port === computer.port) {
        selected.set(null);
        displays.set([]);
      }
    }
  };

  const submitPairingCode = async (codeOverride?: string) => {
    const target = selected();
    if (!target) return;
    const code = (codeOverride ?? pairCode()).replace(/\D/g, "");
    if (code.length !== 6) {
      pairError.set(t().desktopViewer.code);
      return;
    }
    pairBusy.set(true);
    pairError.set(null);
    try {
      await desktopViewerApi.pairByCode(target.host, target.port, code);
      computers.set(await desktopViewerApi.saveComputer(target.name, target.host, target.port));
      pairOpen.set(false);
      pairCode.set("");
      await openComputer(target);
    } catch (cause) {
      pairError.set(cause instanceof Error ? cause.message : String(cause));
    } finally {
      pairBusy.set(false);
    }
  };

  return (
    <View testID="viewer-hub-panel" class="gap-4">
      <View class="flex-row items-center justify-between gap-2">
        <View class="flex-row items-center gap-2">
          <If when={selected()}>
            <Button
              testID="viewer-back"
              variant="ghost"
              size="compact"
              icon="chevron-left"
              label={t().viewer.computersTitle}
              onPress={() => {
                selected.set(null);
                displays.set([]);
                catalogError.set(null);
              }}
            />
          </If>
          <Text role="header" class="text-base font-semibold text-foreground">
            {selected() ? selected()!.name : t().viewer.computersTitle}
          </Text>
        </View>
        <If when={!selected()}>
          <Button
            testID="viewer-add-computer"
            variant="secondary"
            size="compact"
            icon="plus"
            label={t().viewer.addComputer}
            onPress={() => {
              addError.set(null);
              addOpen.set(true);
            }}
          />
        </If>
      </View>

      <If when={!selected()}>
        <View class="gap-2">
          <Button testID="viewer-search" icon="wifi" disabled={scanning()}
            variant={computers().length || nearby()?.length ? "secondary" : "primary"}
            label={scanning() ? t().viewer.searching : t().viewer.findComputers}
            onPress={() => void search()} />
          <If when={scanFailed() || nearby()?.length === 0}>
            <Text class="text-sm text-muted-foreground">{scanFailed() ? t().desktopViewer.byAddress : t().desktopViewer.noneNearby}</Text>
          </If>
          <Each of={nearby() ?? []} key={(c) => `${c.host}:${c.port}`}>
            {(c) => <Button icon="monitor" label={`${c().name} · ${c().host}`} onPress={() => void openComputer(c())} />}
          </Each>
        </View>
      </If>
      <If
        when={selected()}
        else={
          <If
            when={!loading()}
            else={
              <Card class="items-center py-8">
                <Text class="text-sm text-muted-foreground">
                  {t().viewer.computersLoading}
                </Text>
              </Card>
            }
          >
            <If
              when={computers().length > 0}
              else={
                <Card testID="viewer-empty" class="items-center gap-3 py-8">
                  <View class="h-12 w-12 items-center justify-center rounded-full bg-subtle">
                    <Icon name="monitor" size={24} />
                  </View>
                  <Text class="text-base font-semibold text-foreground">
                    {t().viewer.emptyComputersTitle}
                  </Text>
                  <Text class="text-center text-xs text-muted-foreground">
                    {t().viewer.emptyComputersDescription}
                  </Text>
                  <Button
                    testID="viewer-empty-add"
                    variant="secondary"
                    icon="plus"
                    label={t().viewer.addComputer}
                    onPress={() => addOpen.set(true)}
                  />
                </Card>
              }
            >
              <Card class="py-1">
                <Each of={computers()} key={(c) => `${c.host}:${c.port}`}>
                  {(c) => (
                    <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                      <View class="flex-row items-center gap-3">
                        <Icon name="monitor" size={18} tone="muted" />
                        <View class="gap-0.5">
                          <Text class="text-sm font-medium text-foreground">
                            {c().name}
                          </Text>
                          <Text class="text-xs tabular-nums text-muted-foreground">
                            {`${c().host}:${c().port}`}
                          </Text>
                        </View>
                      </View>
                      <View class="flex-row items-center gap-1.5">
                        <Button
                          testID={`connect-${c().host}`}
                          variant="secondary"
                          size="compact"
                          icon="monitor-play"
                          label={t().common.connect}
                          onPress={() => void openComputer(c())}
                        />
                        <Button
                          variant="ghost"
                          size="icon"
                          icon="trash"
                          accessibilityLabel={t().viewer.deleteHost}
                          onPress={() => void confirmRemoveComputer(c())}
                        />
                      </View>
                    </View>
                  )}
                </Each>
              </Card>
            </If>
          </If>
        }
      >
        {(computer) => (
          <View class="gap-3">
            <If when={catalogError()}>
              {(msg) => (
                <Notice
                  tone="error"
                  title={t().desktopViewer.failed}
                  body={msg()}
                  action={
                    <>
                      <If when={needsPairing()}>
                        <Button
                          testID="viewer-open-pair"
                          variant="primary"
                          size="compact"
                          icon="qr-code"
                          label={t().viewer.btnNewPair}
                          onPress={() => {
                            pairError.set(null);
                            pairOpen.set(true);
                          }}
                        />
                      </If>
                      <Button
                        variant="secondary"
                        size="compact"
                        icon="refresh"
                        label={t().common.retry}
                        onPress={() => void openComputer(computer())}
                      />
                    </>
                  }
                />
              )}
            </If>

            <If when={catalogLoading()}>
              <Card class="items-center py-6">
                <Text class="text-sm text-muted-foreground">
                  {t().desktopViewer.loading}
                </Text>
              </Card>
            </If>

            <If when={!catalogLoading() && !catalogError() && displays().length === 0}>
              <Notice title={t().desktopViewer.noDisplays} body={t().guest.grantPendingDesc}
                action={<Button icon="refresh" label={t().common.refresh} onPress={() => void openComputer(computer())} />} />
            </If>
            <If when={!catalogLoading() && displays().length > 0}>
              <Card class="py-1">
                <Each of={displays()} key={(d) => d.sourceId ?? String(d.index)}>
                  {(d) => (
                    <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                      <View class="flex-row items-center gap-3">
                        <DisplayMiniature width={d().width} height={d().height} />
                        <View class="gap-0.5">
                          <Text class="text-sm font-medium text-foreground">
                            {d().name}
                          </Text>
                          <Text class="text-xs tabular-nums text-muted-foreground">
                            {`${d().width} × ${d().height}`}
                          </Text>
                        </View>
                      </View>
                      <Button
                        testID={`viewer-open-${d().index}`}
                        variant={displays().length === 1 ? "primary" : "secondary"}
                        icon="monitor-play"
                        label={t().common.open}
                        accessibilityLabel={`${t().common.open}: ${d().name}`}
                        onPress={() => openRemoteScreen(computer(), d())}
                      />
                    </View>
                  )}
                </Each>
              </Card>
            </If>
          </View>
        )}
      </If>

      <AppDialog
        testID="add-computer-dialog"
        open={addOpen()}
        onOpenChange={addOpen.set}
        title={t().viewer.addComputer}
        closeLabel={t().common.close}
        widthClass="w-[420px]"
        footer={
          <>
            <Button
              variant="secondary"
              label={t().common.cancel}
              onPress={() => addOpen.set(false)}
            />
            <Button
              testID="save-computer-btn"
              variant="primary"
              label={t().common.connect}
              onPress={() => void submitAddComputer()}
            />
          </>
        }
      >
        <Field
          testID="computer-name-input"
          label={t().common.myComputer}
          value={addName()}
          placeholder="Studio Mac"
          onChange={addName.set}
        />
        <Field
          testID="computer-address-input"
          label={t().desktopViewer.host}
          value={addAddress()}
          placeholder="192.168.1.10:7777"
          error={addError()}
          returnKeyType="done"
          onChange={addAddress.set}
          onSubmit={() => void submitAddComputer()}
        />
      </AppDialog>

      <AppDialog
        testID="viewer-pair-dialog"
        open={pairOpen()}
        onOpenChange={pairOpen.set}
        title={t().viewer.btnNewPair}
        description={t().desktopViewer.code}
        closeLabel={t().common.close}
        widthClass="w-[400px]"
        footer={
          <>
            <Button
              variant="secondary"
              label={t().common.cancel}
              onPress={() => pairOpen.set(false)}
            />
            <Button
              testID="submit-pair-code"
              variant="primary"
              label={t().viewer.btnSubmitPin}
              busy={pairBusy()}
              onPress={() => void submitPairingCode()}
            />
          </>
        }
      >
        <View class="items-center gap-3">
          <OtpInput
            testID="viewer-otp-input"
            length={6}
            value={pairCode()}
            disabled={pairBusy()}
            accessibilityLabel={t().desktopViewer.code}
            cellClass="h-11 w-10 rounded-(--radius) border border-input bg-card text-center text-lg font-semibold tabular-nums text-foreground focus-visible:border-ring"
            groupClass="flex-row gap-2"
            onChange={({ value }) => pairCode.set(value)}
            onComplete={({ value }) => void submitPairingCode(value)}
          />
          <If when={pairError()}>
            {(msg) => <Notice tone="error" body={msg()} />}
          </If>
        </View>
      </AppDialog>
    </View>
  );
}
