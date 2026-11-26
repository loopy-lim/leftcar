import { effect, Scroll, View, signal, type Accessor } from "nsh";
import { OtpInput } from "nsh/base";
import { t } from "../i18n";
import { Action } from "../ui/Action";
import { Label } from "../ui/Label";
import { Notice } from "../ui/Notice";
import { Spinner } from "../ui/Spinner";
import { Surface } from "../ui/Surface";
import { createLiveConnector, guestStore } from "./guest-live";
import { createGuestModel, GuestHostKeyMismatch, GuestTransport, GuestUnauthorized, type GuestModel, type GuestPhase } from "./guest-model";
import type { DisplayInfo } from "./model";
import { SettingsSheet } from "./SettingsSheet";

export function GuestScreen(props: { host: string }) {
  const model = createGuestModel(
    () => t().viewer.deviceLabel,
    guestFailureText,
    () => t().guest.hostKeyResetNotice,
    { connector: createLiveConnector(props.host), store: guestStore },
  );
  const settingsOpen = signal(false);
  const failedPhase = () => {
    const phase = model.phase();
    return phase.kind === "failed" ? phase : null;
  };
  effect(() => {
    const phase = model.phase();
    const displays = model.displays();
    if (phase.kind !== "ready" || displays.length > 0) return;
    const timer = setInterval(() => model.refresh(), 2500);
    return () => clearInterval(timer);
  });
  return (
    <View class="flex-1 bg-canvas">
      <Scroll
        class="flex-1"
        contentClass="mx-auto w-full max-w-3xl gap-5 px-4 pb-8 pt-4"
      >
        <GuestAddress host={props.host} connected={model.phase().kind === "ready"} onOpenSettings={() => settingsOpen.set(true)} />
        <If when={model.phase().kind === "boot"}>
          <GuestWaiting text={t().viewer.connectingToHost} />
        </If>
        <If when={model.phase().kind === "code"}>
          <PairingCard model={model} />
        </If>
        <If when={model.phase().kind === "pairing"}>
          <GuestWaiting text={t().viewer.pairingBusy} />
        </If>
        <If when={model.phase().kind === "pending"}>
          <GuestWaiting text={t().viewer.qrApprovalWaitDesc} />
        </If>
        <If when={model.phase().kind === "connecting"}>
          <GuestWaiting text={t().viewer.connectingToHost} />
        </If>
        <If when={model.phase().kind === "ready"}>
          <GuestCatalog model={model} />
        </If>
        <If when={failedPhase()}>
          {(phase) => <GuestFailed message={phase().message} onRetry={model.retry} />}
        </If>
      </Scroll>
      <SettingsSheet open={settingsOpen()} onOpenChange={settingsOpen.set} />
    </View>
  );
}

export function guestFailureText(cause: unknown): string {
  if (cause instanceof GuestUnauthorized) return t().viewer.errUnauthorized;
  if (cause instanceof GuestHostKeyMismatch) return t().viewer.errGeneric;
  if (cause instanceof GuestTransport) return t().viewer.errConnectFailed;
  return t().viewer.errGeneric;
}

function GuestAddress(props: { host: string; connected: boolean; onOpenSettings: () => void }) {
  return (
    <View class="gap-3">
      <View class="min-w-0 gap-0.5">
        <View class="flex-row items-center gap-2">
          <View
            class={`h-2 w-2 rounded-full ${props.connected ? "bg-live" : "bg-strong"}`}
            accessibilityElementsHidden
            importantForAccessibility="no-hide-descendants"
          />
          <Label variant="caption" tone="muted">
            {props.connected ? t().viewer.connectedHostLabel.replace(/:\s*$/, "") : t().viewer.standbyBadge}
          </Label>
        </View>
        <Label variant="code" class="select-text">
          {props.host}
        </Label>
      </View>
      <View class="flex-row flex-wrap gap-2">
        <Action
          variant="secondary"
          class="grow"
          onPress={props.onOpenSettings}
          label={t().viewer.btnSettings}
          testID="settings"
        />
      </View>
    </View>
  );
}

function PairingCard(props: { model: GuestModel }) {
  const model = props.model;
  return (
    <Surface variant="card" testID="guest-pairing-card">
      <Label variant="title">{t().viewer.pairingRequiredTitle}</Label>
      <Label tone="muted">{t().viewer.pairingRequiredDesc}</Label>
      <OtpInput
        length={6}
        value={model.code()}
        onChange={({ value }) => model.setCode(value)}
        class="flex-row gap-2"
        cellClass="h-12 w-10 items-center justify-center rounded-(--radius-md) border border-outline bg-surface text-ink"
      />
      <If when={model.notice()}>
        {(message: Accessor<string | null>) => (
          <Notice tone="error" testID="guest-error">
            <Label>{message()}</Label>
          </Notice>
        )}
      </If>
      <Action
        variant="primary"
        disabled={model.code().replace(/\D/g, "").length !== 6}
        onPress={model.submit}
        label={t().viewer.btnConnectAction}
        testID="guest-submit"
      />
    </Surface>
  );
}

function GuestWaiting(props: { text: string }) {
  return (
    <View class="flex-row items-center gap-3 pt-8" testID="guest-status">
      <Spinner />
      <Label tone="muted">{props.text}</Label>
    </View>
  );
}

function GuestCatalog(props: { model: GuestModel }) {
  const model = props.model;
  return (
    <View class="gap-3" testID="guest-catalog">
      <View class="flex-row items-center justify-between gap-2">
        <Label variant="title" class="flex-1">
          {t().viewer.displaysSectionTitle}
        </Label>
        <Action
          variant="ghost"
          size="compact"
          busy={model.busy()}
          onPress={model.refresh}
          label={t().common.refresh}
          testID="refresh"
        />
      </View>
      <Notice tone="info" testID="guest-catalog-notice">
        <Label>{t().guest.catalogOnlyNotice}</Label>
      </Notice>
      <If when={model.displays().length === 0}>
        <Surface variant="card" testID="guest-grant-wait">
          <Label variant="title">{t().guest.grantPendingTitle}</Label>
          <Label tone="muted">{t().guest.grantPendingDesc}</Label>
        </Surface>
      </If>
      <Each of={model.displays()} key={(display: DisplayInfo) => display.index}>
        {(display: () => DisplayInfo) => <GuestDisplayRow display={display()} />}
      </Each>
    </View>
  );
}

function GuestDisplayRow(props: { display: DisplayInfo }) {
  const display = props.display;
  return (
    <Surface variant="card" testID={`guest-display-${display.index}`}>
      <Label variant="title">{display.name}</Label>
      <Label tone="muted">
        {display.width} × {display.height}
      </Label>
    </Surface>
  );
}

function GuestFailed(props: { message: string; onRetry: () => void }) {
  return (
    <Notice tone="error" testID="guest-failed">
      <Label>{props.message}</Label>
      <Action
        variant="secondary"
        onPress={props.onRetry}
        label={t().common.retry}
        testID="guest-retry"
      />
    </Notice>
  );
}
