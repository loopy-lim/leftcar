import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  ActivityIndicator,
  KeyboardAvoidingView,
  Modal,
  NativeModules,
  Platform,
  Pressable,
  RefreshControl,
  ScrollView,
  View,
} from "react-native";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { router } from "expo-router";
import { ArrowLeftRight, ChevronDown, ChevronUp, Network, FolderOpen, Globe, Keyboard, Laptop, Monitor, MonitorPlay, PanelsTopLeft, RefreshCw, Scaling, Send, Settings, Square, Usb, UsersRound, Wifi, X } from "lucide-react-native";
import { cn, interpolate } from "@leftcar/ui-tokens";
import type { DisplayInfo } from "../src/control";
import { captureRequestContext, isRequestContextCurrent } from "../src/session";
import { requestForCurrentSelection } from "../src/catalog-helpers";
import { formatHostEndpoint, type HostEndpoint } from "../src/pairing";
import { findSavedComputer, getRecentHosts } from "../src/recent-hosts";
import {
  getUsbState,
  subscribeUsbState,
  type UsbAccessoryState,
} from "../src/usb";
import { STREAM_PROFILES } from "../src/stream-profile";
import { UdpStabilityControls } from "../src/UdpStabilityControls";
import { CatalogDisplays } from "../src/CatalogDisplays";
import StreamPreview from "../src/StreamPreview";
import type { ViewerProfileSelection } from "../src/viewer-preferences";
import type { ActiveStream } from "../src/catalog-model-types";
import type { NativeSettingsKey } from "../src/native-settings";
import { useCatalogModel } from "../src/use-catalog-model";
import type { PreferencePersistenceIssue } from "../src/use-catalog-preferences";
import { transportBadgeLabel } from "../src/transport-label";
import { DisplaySizeCard } from "../src/DisplaySizeCard";
import { ExtensionDisplayCard } from "../src/ExtensionDisplayCard";
import { FileTransferCard } from "../src/FileTransferCard";
import { formatErrorMessage } from "../src/control";
import { summarizeCounts } from "../src/diagnostics";
import { diagnosticsRecorder } from "../src/diagnostics-recorder";
import { thermalState } from "../src/thermal-state";
import { useAppTheme } from "../src/theme";
import { useAppLanguage } from "../src/i18n";
import { useIsWideLayout } from "../src/use-wide-layout";
import { SafeArea, Action, Label, Notice, Surface, VisualIcon } from "../src/ui/primitives";

type CatalogModel = ReturnType<typeof useCatalogModel>;
const QUALITY_COPY = {
  auto: ["qualityAutoLabel", "qualityAutoDetail"],
  latency: ["qualityLatencyLabel", "qualityLatencyDetail"],
  video: ["qualityVideoLabel", "qualityVideoDetail"],
  smooth: ["qualitySmoothLabel", "qualitySmoothDetail"],
  balanced: ["qualityBalancedLabel", "qualityBalancedDetail"],
  clarity: ["qualityClarityLabel", "qualityClarityDetail"],
} as const;

function Sheet({
  visible,
  title,
  onClose,
  children,
}: {
  visible: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const insets = useSafeAreaInsets();
  const { t } = useAppLanguage();
  const wide = useIsWideLayout();
  return (
    <Modal
      visible={visible}
      animationType="fade"
      transparent
      onRequestClose={onClose}
    >
      <KeyboardAvoidingView
        behavior={Platform.OS === "ios" ? "padding" : "height"}
        className={cn("relative min-h-0 flex-1 bg-scrim", wide ? "justify-center px-4" : "justify-end")}
      >
        <Pressable
          className="absolute inset-0"
          accessible={false}
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
          onPress={onClose}
        />
        <Surface
          // A sheet is separated from the page by the scrim; an outline adds nothing.
          variant="plain"
          className={cn(
            "relative z-10 mx-auto min-h-0 max-h-[88%] w-full max-w-2xl gap-2 overflow-hidden bg-canvas",
            wide ? "rounded-xl" : "rounded-t-xl rounded-b-none",
          )}
          accessibilityViewIsModal
          style={!wide ? { paddingBottom: Math.max(16, insets.bottom) } : undefined}
        >
          <View className="flex-row items-center justify-between gap-3">
            <Label variant="title" className="flex-1">
              {title}
            </Label>
            <Action
              variant="ghost"
              size="icon"
              icon={X}
              label={t.common.close}
              accessibilityLabel={`${title}: ${t.common.close}`}
              onPress={onClose}
            />
          </View>
          <ScrollView
            className="min-h-0 shrink"
            contentContainerClassName="gap-3"
            keyboardShouldPersistTaps="handled"
          >
            {children}
          </ScrollView>
        </Surface>
      </KeyboardAvoidingView>
    </Modal>
  );
}

function Option({
  title,
  hint,
  value,
  disabled,
  onChange,
}: {
  title: string;
  hint?: string;
  value: boolean;
  disabled: boolean;
  onChange: (value: boolean) => void;
}) {
  const hintId = useId();
  return (
    <View className="gap-1">
      <Action
        variant="ghost"
        className="justify-between"
        label={title}
        accessibilityRole="switch"
        accessibilityState={{ checked: value }}
        accessibilityHint={hint}
        descriptionId={hint ? hintId : undefined}
        disabled={disabled}
        onPress={() => onChange(!value)}
      >
        <View
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
          pointerEvents="none"
          className={cn(
            "h-6 w-11 shrink-0 flex-row items-center rounded-full border px-0.5",
            value ? "justify-end border-action bg-action" : "border-muted-foreground bg-subtle",
          )}
        >
          <View className={cn("size-4 rounded-full", value ? "bg-action-ink" : "bg-muted-foreground")} />
        </View>
      </Action>
      {hint ? (
        <Label nativeID={hintId} variant="caption" tone="muted" className="px-4">
          {hint}
        </Label>
      ) : null}
    </View>
  );
}

function QualityChoices({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const hintId = useId();
  const [open, setOpen] = useState(false);
  const [currentLabel] = QUALITY_COPY[model.profileId];
  return (
    <Surface className="gap-3">
      <Action
        icon={open ? ChevronUp : ChevronDown}
        variant="secondary"
        className="justify-start"
        label={`${t.viewer.qualitySettings}: ${t.viewer[currentLabel]}`}
        accessibilityState={{ expanded: open }}
        onPress={() => setOpen(!open)}
      />
      {open && (
        [
          "auto",
          ...STREAM_PROFILES.map((p) => p.id),
        ] as ViewerProfileSelection[]
      ).map((id) => {
        const [label, detail] = QUALITY_COPY[id];
        return (
          <View key={id} className="gap-1">
            <Action
              variant={model.profileId === id ? "secondary" : "ghost"}
              size="compact"
              className={cn(
                "justify-start",
                model.profileId === id && "border-strong bg-active",
              )}
              label={t.viewer[label]}
              disabled={model.viewerPreferenceControlsDisabled}
              accessibilityState={{ selected: model.profileId === id }}
              accessibilityHint={t.viewer[detail]}
              descriptionId={`${hintId}-${id}`}
              onPress={() => model.handleSelectProfile(id)}
            />
            <Label nativeID={`${hintId}-${id}`} variant="caption" tone="muted">
              {t.viewer[detail]}
            </Label>
          </View>
        );
      })}
    </Surface>
  );
}

function PersistenceNotice({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const messages: Record<PreferencePersistenceIssue, string> = {
    "viewer-load": t.viewer.preferenceLoadError,
    "viewer-save": t.viewer.preferenceSaveError,
    "clipboard-load": t.viewer.clipboardPreferenceLoadError,
    "clipboard-save": t.viewer.clipboardPreferenceSaveError,
    "udp-load": t.viewer.preferenceLoadError,
    "udp-save": t.viewer.preferenceSaveError,
  };
  if (model.preferencePersistenceIssue)
    return (
      <Notice tone="error">
        <Label>{messages[model.preferencePersistenceIssue]}</Label>
        <Action
          variant="secondary"
          onPress={model.retryPersistence}
          label={t.common.retry}
        />
      </Notice>
    );
  if (!model.preferenceLoading && !model.preferenceSaving) return null;
  return (
    <Notice>
      <Label accessibilityLiveRegion="polite">
        {model.preferenceLoading
          ? t.viewer.preferencesLoading
          : t.viewer.preferencesSaving}
      </Label>
    </Notice>
  );
}
function NativeSettingsNotice({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const settingNames: Record<NativeSettingsKey, string> = {
    cursor: t.viewer.cursorOverlayLabel,
    audio: t.viewer.audioToggleLabel,
    opus: t.viewer.opusToggleLabel,
    balanced: t.viewer.balancedPresentationLabel,
    smooth: t.viewer.presentationSmoothLabel,
    udp: t.viewer.udpStabilityTitle,
  };
  return (
    <>
      {model.nativeSettingsApplying ? (
        <Notice>
          <View className="flex-row items-center gap-3">
            <ActivityIndicator accessibilityElementsHidden />
            <Label accessibilityLiveRegion="polite" className="flex-1">
              {t.viewer.settingsApplying}
            </Label>
          </View>
        </Notice>
      ) : null}
      {model.nativeSettingsFailures.map(failure => (
        <Notice key={failure.key} tone="error">
          <Label>{settingNames[failure.key]}: {failure.error}</Label>
          <Label variant="caption" tone="muted">{t.viewer.settingsApplyFailed}</Label>
          <Action
            variant="secondary"
            label={t.common.retry}
            disabled={model.nativeSettingsApplying}
            onPress={() => model.handleRetryNativeSettings(failure.key)}
          />
        </Notice>
      ))}
    </>
  );
}
function RemoteInputPolicy({ allowed }: { allowed?: boolean | null }) {
  const { t } = useAppLanguage();
  if (typeof allowed !== "boolean") return null;
  return (
    <Surface variant="inset">
      <Label>
        {t.viewer.remoteInputLabel}:{" "}
        {allowed
          ? t.viewer.remoteInputAllowedLabel
          : t.viewer.remoteInputBlockedLabel}
      </Label>
      {!allowed ? (
        <Label variant="caption" tone="muted">
          {t.viewer.remoteInputHostHint}
        </Label>
      ) : null}
    </Surface>
  );
}
function EncoderChoices({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const hintId = useId();
  if (model.selectedEncoderExperiments.length <= 1) return null;
  return (
    <Surface className="gap-3">
      <Label variant="title">{t.viewer.encoderExperiments}</Label>
      <Label tone="muted">{t.viewer.encoderReconnectNotice}</Label>
      {model.selectedEncoderExperiments.map((experiment) => (
        <View key={experiment.id} className="gap-1">
          <Action
            variant="secondary"
            label={experiment.label}
            className={cn(
              model.effectiveNextEncoderExperiment === experiment.id &&
                "border-strong bg-active",
            )}
            accessibilityHint={experiment.hint}
            descriptionId={`${hintId}-${experiment.id}`}
            accessibilityState={{
              selected: model.effectiveNextEncoderExperiment === experiment.id,
            }}
            onPress={() => model.handleSelectEncoderExperiment(experiment.id)}
          />
          <Label nativeID={`${hintId}-${experiment.id}`} variant="caption" tone="muted">
            {experiment.hint}
          </Label>
        </View>
      ))}
    </Surface>
  );
}
function AdvancedOptions({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const reconnectRequired = model.udpSettingsDirty && model.streams.length > 0;
  const [manualOpen, setManualOpen] = useState<boolean | null>(null);
  const open = manualOpen ?? reconnectRequired;
  return (
    <Surface className="gap-3">
      <Action
        variant="secondary"
        label={t.viewer.expertSettingsToggle}
        accessibilityState={{ expanded: open }}
        onPress={() => setManualOpen(!open)}
      >
        <Label
          tone="muted"
          accessibilityElementsHidden
          importantForAccessibility="no-hide-descendants"
        >
          {open ? "▴" : "▾"}
        </Label>
      </Action>
      {open ? (
        <View className="gap-4">
          <Option
            title={t.viewer.fpsToggleLabel}
            value={model.showFps}
            disabled={model.viewerPreferenceControlsDisabled}
            onChange={model.handleToggleFps}
          />
          <Option
            title={t.viewer.opusToggleLabel}
            value={model.opusAudio}
            disabled={model.viewerPreferenceControlsDisabled || model.nativeSettingsApplying}
            onChange={model.handleToggleOpusAudio}
          />
          <Option
            title={t.viewer.balancedPresentationLabel}
            hint={t.viewer.balancedPresentationHint}
            value={model.balancedPresentation}
            disabled={model.viewerPreferenceControlsDisabled || model.nativeSettingsApplying}
            onChange={model.handleToggleBalancedPresentation}
          />
          <Option
            title={t.viewer.presentationSmoothLabel}
            hint={t.viewer.presentationSmoothHint}
            value={model.presentationSmooth}
            disabled={model.viewerPreferenceControlsDisabled || model.nativeSettingsApplying}
            onChange={model.handleTogglePresentationSmooth}
          />
          <EncoderChoices model={model} />
          <UdpStabilityControls
            options={
              model.udpPreferenceControlsDisabled
                ? null
                : model.udpStabilityOptions
            }
            selection={model.effectiveUdpStability}
            reconnectRequired={reconnectRequired}
            reconnecting={model.udpReconnecting}
            disabled={model.nativeSettingsApplying && !model.udpReconnecting}
            onChange={model.handleSelectUdpStability}
            onApplyReconnect={model.handleApplyUdpStability}
          />
        </View>
      ) : null}
    </Surface>
  );
}
const backPreferenceKey = ["stream-close-on-back"] as const;
const backPreference = NativeModules.StreamLauncher as {
  getCloseStreamOnBack?: () => Promise<boolean>;
  setCloseStreamOnBack?: (value: boolean) => Promise<boolean>;
} | undefined;

function BackKeyOption() {
  const { t } = useAppLanguage();
  const client = useQueryClient();
  const query = useQuery({ queryKey: backPreferenceKey, queryFn: () => backPreference!.getCloseStreamOnBack!() });
  const save = useMutation({
    mutationFn: (value: boolean) => backPreference!.setCloseStreamOnBack!(value),
    onSuccess: (value) => client.setQueryData(backPreferenceKey, value),
  });
  return <>
    <Option title={t.viewer.closeStreamOnBack} hint={t.viewer.closeStreamOnBackHint}
      value={query.data === true} disabled={query.data === undefined || query.isFetching || save.isPending}
      onChange={value => save.mutate(value)} />
    {query.isError || save.isError ? <Notice tone="error">
      <Label>{t.viewer.backPreferenceError}</Label>
      <Action variant="secondary" label={t.common.retry} onPress={() => {
        if (query.isError) void query.refetch();
        else if (save.variables !== undefined) save.mutate(save.variables);
      }} />
    </Notice> : null}
  </>;
}

function SettingsContent({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  return (
    <>
      <NativeSettingsNotice model={model} />
      <PersistenceNotice model={model} />
      <QualityChoices model={model} />
      <Surface className="gap-2">
        <Label variant="title">{t.viewer.sectionViewerOptions}</Label>
        <Option
          title={t.viewer.cursorOverlayLabel}
          hint={t.viewer.cursorOverlayHint}
          value={model.localCursor}
          disabled={model.viewerPreferenceControlsDisabled || model.nativeSettingsApplying}
          onChange={model.handleToggleCursor}
        />
        <Option
          title={t.viewer.audioToggleLabel}
          hint={t.viewer.audioToggleHint}
          value={model.localAudio}
          disabled={model.viewerPreferenceControlsDisabled || model.nativeSettingsApplying}
          onChange={model.handleToggleAudio}
        />
        <Option
          title={t.viewer.clipboardShareLabel}
          hint={t.viewer.clipboardShareHint}
          value={model.clipboardShare}
          disabled={model.clipboardPreferenceControlDisabled}
          onChange={model.handleToggleClipboardShare}
        />
        {backPreference?.getCloseStreamOnBack && backPreference.setCloseStreamOnBack ? <BackKeyOption /> : null}
        <RemoteInputPolicy allowed={model.inputAllowed} />
      </Surface>
      <AdvancedOptions model={model} />
      <LanguageSection />
      <DiagnosticsControls />
    </>
  );
}

/** 설정 Sheet의 언어 전환 — 허브 우상단 토글과 같은 상태를 바꾼다. XR에서는
 * 설정에 들어와야 언어를 찾는 경우가 많아 진입점을 여기도 둔다. */
function LanguageSection() {
  const { t, language, setLanguage } = useAppLanguage();
  return (
    <Surface className="gap-2">
      <Label variant="title">{t.common.languageTitle}</Label>
      <View className="flex-row gap-2">
        <Action
          variant={language === "ko" ? "primary" : "secondary"}
          label="한국어"
          onPress={() => setLanguage("ko")}
          accessibilityState={{ selected: language === "ko" }}
        />
        <Action
          variant={language === "en" ? "primary" : "secondary"}
          label="English"
          onPress={() => setLanguage("en")}
          accessibilityState={{ selected: language === "en" }}
        />
      </View>
    </Surface>
  );
}

/**
 * 진단 기록 안내와 내보내기(§16 "공유 전 사용자 확인") — 기기 꺼짐 원인
 * 규명용 기록은 항상 켜져 있고 이 섹션에서만 내보낸다.
 * 수명/대기 참조 규약은 UsbTransportStatus와 같은 패턴이다.
 */
function DiagnosticsControls() {
  const { t } = useAppLanguage();
  const [exporting, setExporting] = useState(false);
  const [savedName, setSavedName] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  const [summary, setSummary] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    void diagnosticsRecorder
      .summary()
      .then((counts) => {
        if (active && counts) setSummary(summarizeCounts(counts));
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);
  const handleExport = useCallback(async () => {
    setExporting(true);
    setFailed(false);
    try {
      const name = await diagnosticsRecorder.exportToDownloads();
      if (name) {
        setSavedName(name);
      } else {
        setFailed(true);
      }
    } catch {
      setFailed(true);
    } finally {
      setExporting(false);
    }
  }, []);
  return (
    <Surface className="gap-2">
      <Label variant="title">{t.viewer.diagnosticsTitle}</Label>
      <Notice>
        <Label variant="caption" tone="muted">
          {t.viewer.diagnosticsNote}
        </Label>
      </Notice>
      {summary ? (
        <Label variant="caption" tone="muted">
          {t.viewer.diagnosticsSummaryLabel}: {summary}
        </Label>
      ) : null}
      {diagnosticsRecorder.available ? (
        <>
          <Action
            label={
              exporting ? t.viewer.diagnosticsExporting : t.viewer.diagnosticsExport
            }
            busy={exporting}
            disabled={exporting}
            onPress={() => void handleExport()}
          />
          {savedName ? (
            <Label variant="caption" tone="muted">
              {interpolate(t.viewer.diagnosticsExportDone, { name: savedName })}
            </Label>
          ) : null}
          {failed ? (
            <Notice tone="error">
              <Label>{t.viewer.diagnosticsExportFailed}</Label>
            </Notice>
          ) : null}
        </>
      ) : (
        <Label variant="caption" tone="muted">
          {t.viewer.diagnosticsUnavailable}
        </Label>
      )}
    </Surface>
  );
}

function UsbTransportStatus() {
  const { t } = useAppLanguage();
  const [state, setState] = useState<UsbAccessoryState>({
    attached: false,
    controlPort: 0,
  });
  const [requesting, setRequesting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const lifetime = useRef({ active: true });
  const pending = useRef(false);
  useEffect(() => {
    const currentLifetime = { active: true };
    lifetime.current = currentLifetime;
    void getUsbState()
      .then((next) => {
        if (currentLifetime.active) setState(next);
      })
      .catch((cause) => {
        if (currentLifetime.active) setError(formatErrorMessage(cause));
      });
    const subscription = subscribeUsbState((next) => {
      if (currentLifetime.active) setState(next);
    });
    return () => {
      currentLifetime.active = false;
      subscription.remove();
    };
  }, []);
  const grant = async () => {
    if (pending.current) return;
    const origin = captureRequestContext();
    const currentLifetime = lifetime.current;
    if (!origin || !isRequestContextCurrent(origin)) {
      setError(t.viewer.notConnectedError);
      return;
    }
    const request = requestForCurrentSelection(
      `${origin.target.host}:${origin.target.port}`,
    );
    const current = () =>
      currentLifetime.active &&
      lifetime.current === currentLifetime &&
      isRequestContextCurrent(origin);
    pending.current = true;
    setRequesting(true);
    setError(null);
    try {
      await request("requestUsb");
    } catch (cause) {
      if (current()) setError(formatErrorMessage(cause));
    } finally {
      pending.current = false;
      if (currentLifetime.active && lifetime.current === currentLifetime)
        setRequesting(false);
    }
  };
  if (
    !state.attached &&
    !state.permissionPending &&
    !state.accessoryPresent &&
    !error
  )
    return null;
  if (state.attached && !error) return null;
  return (
    <Notice>
      <Label>
        {state.attached
          ? t.viewer.usbAttached
          : state.permissionPending
            ? t.viewer.usbPending
            : t.viewer.usbDetected}
      </Label>
      {!state.attached && !state.permissionPending && state.accessoryPresent ? (
        <Action
          variant="secondary"
          busy={requesting}
          onPress={() => void grant()}
          label={t.viewer.usbGrantAction}
        />
      ) : null}
      {error ? <Label accessibilityRole="alert">{error}</Label> : null}
    </Notice>
  );
}

function ActiveStreamCard({
  stream,
  model,
  onResolution,
}: {
  stream: ActiveStream;
  model: CatalogModel;
  onResolution: () => void;
}) {
  const { t } = useAppLanguage();
  const [stopping, setStopping] = useState(false);
  const [stopError, setStopError] = useState(false);
  const [focusError, setFocusError] = useState(false);
  const [sourcesOpen, setSourcesOpen] = useState(false);
  const focus = async () => {
    setFocusError(false);
    if (!(await model.focusStream(stream))) setFocusError(true);
  };
  const stop = async () => {
    if (stopping) return;
    setStopping(true);
    setStopError(false);
    try {
      if (!(await model.stopStream(stream))) setStopError(true);
    } finally {
      setStopping(false);
    }
  };
  return (
    <Surface className="gap-3 rounded-lg bg-surface p-3">
      <View className="flex-row items-center gap-3">
        <View className="rounded-lg bg-subtle p-2.5"><VisualIcon icon={MonitorPlay} size={21} /></View>
        <View className="min-w-0 flex-1 gap-1">
          <Label variant="title" numberOfLines={2}>{stream.sourceName}</Label>
          <Label variant="code" tone="muted">
            {stream.activeTarget.width} × {stream.activeTarget.height} · {stream.activeTarget.fps} FPS · {transportBadgeLabel(stream.mediaTransport, t.viewer.networkRoute)}
          </Label>
        </View>
      </View>
      <View className="flex-row flex-wrap gap-2">
        <Action
          icon={MonitorPlay}
          variant={model.streams.length === 1 ? "primary" : "secondary"}
          size="compact"
          disabled={stopping}
          onPress={() => void focus()}
          label={t.viewer.focusScreen}
          accessibilityLabel={`${t.viewer.focusScreen}: ${stream.sourceName}`}
        />
        <Action
          icon={Square}
          variant="danger"
          size="compact"
          busy={stopping}
          onPress={() => void stop()}
          label={t.viewer.closeScreen}
          accessibilityLabel={`${t.viewer.closeScreen}: ${stream.sourceName}`}
        />
        <Action
          icon={Scaling}
          variant="ghost"
          size="compact"
          onPress={onResolution}
          label={t.viewer.changeResolution}
        />
      </View>
      <StreamPreview stream={stream} />
      {focusError && <Notice tone="error"><Label>{t.viewer.focusScreenFailed}</Label></Notice>}
      {stopError ? (
        <Notice tone="error">
          <Label>{t.viewer.streamStopFailed}</Label>
          <Action
            variant="secondary"
            onPress={() => void stop()}
            label={t.common.retry}
          />
        </Notice>
      ) : null}
      {model.displays.length > 1 ? (
        <View className="gap-2">
          <Action
            icon={sourcesOpen ? ChevronUp : ChevronDown}
            variant="ghost"
            size="compact"
            className="self-start"
            accessibilityState={{ expanded: sourcesOpen }}
            onPress={() => setSourcesOpen(!sourcesOpen)}
            label={t.viewer.switchSourceLabel}
          />
          {model.switchingSession === stream.session ? (
            <Notice>
              <View className="flex-row items-center gap-3">
                <ActivityIndicator />
                <Label className="flex-1" accessibilityLiveRegion="polite">
                  {t.viewer.switchingScreen}
                </Label>
              </View>
            </Notice>
          ) : null}
          {sourcesOpen && <View className="flex-row flex-wrap gap-2">
            {model.displays.map((display) => {
              const current =
                display.sourceId && stream.sourceId
                  ? display.sourceId === stream.sourceId
                  : display.index === stream.sourceIndex;
              return (
                <Action
                  key={display.sourceId || display.index}
                  variant="secondary"
                  size="compact"
                  label={display.name}
                  accessibilityState={{ selected: current }}
                  className={cn(current && "border-strong bg-active")}
                  disabled={current || model.switchingSession !== null}
                  onPress={() =>
                    void model.handleSwitchSessionSource(stream, display)
                  }
                />
              );
            })}
          </View>}
        </View>
      ) : null}
    </Surface>
  );
}

function CatalogSettingsNotice({
  model,
  openSettings,
}: {
  model: CatalogModel;
  openSettings: () => void;
}) {
  const { t } = useAppLanguage();
  const settingsAttention =
    Boolean(model.preferencePersistenceIssue) ||
    model.nativeSettingsFailures.length > 0;
  const udpReconnectNotice = model.udpSettingsDirty && model.streams.length > 0;
  if (!settingsAttention && !udpReconnectNotice) return null;
  return (
    <Notice>
      <Label>
        {settingsAttention
          ? t.viewer.settingsNeedAttention
          : t.viewer.encoderReconnectNotice}
      </Label>
      {settingsAttention ? (
        <Action
          variant="secondary"
          size="compact"
          onPress={openSettings}
          label={t.viewer.settingsTitle}
        />
      ) : (
        <Action
          variant="secondary"
          size="compact"
          busy={model.udpReconnecting}
          onPress={model.handleApplyUdpStability}
          label={
            model.udpReconnecting
              ? t.viewer.udpReconnecting
              : t.viewer.udpApplyReconnect
          }
        />
      )}
    </Notice>
  );
}

function CatalogErrorNotice({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const reconnecting = !!model.host && !model.connected && (model.loading || model.refreshing);
  const message = model.connected ? model.visibleError : t.viewer.connectionLostError;
  if (!message || reconnecting) return null;
  return (
    <Notice tone="error">
      <View className="gap-2">
        <Label>{message}</Label>
        <View className="flex-row flex-wrap items-center gap-1">
          <Action
            variant="secondary" size="compact" busy={model.refreshing}
            onPress={model.host ? model.handleRefresh : () => router.replace("/host")}
            label={model.host ? t.common.retry : t.viewer.btnFindHost}
          />
          {!model.connected && Boolean(model.host) && <Action icon={ArrowLeftRight} variant="ghost" size="compact" onPress={() => router.push("/host")} label={t.viewer.btnChangeHost} />}
        </View>
      </View>
    </Notice>
  );
}

function CatalogHostIdentity({ host, port }: HostEndpoint) {
  const [name, setName] = useState<string>();
  useEffect(() => {
    let current = true;
    void getRecentHosts().then((items) => {
      if (!current) return;
      const item = findSavedComputer(items, { host, port });
      if (typeof item?.name === "string" && !items.some((other) => other !== item && other.name === item.name)) {
        setName(item.name.trim() || undefined);
      }
    });
    return () => { current = false; };
  }, [host, port]);
  return <Label variant={name ? "title" : "code"} numberOfLines={1} selectable>{name ?? formatHostEndpoint(host, port)}</Label>;
}

function useCatalogRoute(model: CatalogModel) {
  const { t } = useAppLanguage();
  const route = model.connectionRoute;
  const local = model.localAddress;
  const wifi = useQuery({
    queryKey: ["catalog-wifi-address", local, model.endpoint?.host],
    enabled: route === "network" && Boolean(local),
    queryFn: async () => Boolean(local && await NativeModules.StreamLauncher?.isWifiLocalAddress?.(local)),
    retry: false,
  });
  if (route === "usb") return { icon: Usb, name: "USB" };
  if (route === "relay") return { icon: Globe, name: t.viewer.relayRoute };
  if (route === "network" && wifi.data) return { icon: Wifi, name: "Wi-Fi" };
  return { icon: Network, name: route ? t.viewer.networkRoute : null };
}

function CatalogRoute({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  const [info, setInfo] = useState(false);
  const { icon, name } = useCatalogRoute(model);
  return <>
    <Action icon={icon} variant="ghost" size="icon" onPress={() => setInfo(true)} label={name ? `${t.viewer.connectionInfo}: ${name}` : t.viewer.connectionInfo} />
    <Sheet visible={info} title={t.viewer.connectionInfo} onClose={() => setInfo(false)}>
      {name && <Label>{name}</Label>}
      {model.endpoint && <Label variant="code" selectable>{formatHostEndpoint(model.endpoint.host, model.endpoint.port)}</Label>}
      <Action icon={ArrowLeftRight} variant="secondary" onPress={() => { setInfo(false); router.push("/host"); }} label={t.viewer.btnChangeHost} />
    </Sheet>
  </>;
}

function CatalogHeader({ model, openSettings }: { model: CatalogModel; openSettings: () => void }) {
  const { t } = useAppLanguage();
  return (
    <>
      <View className="flex-row flex-wrap items-center gap-x-2">
        <VisualIcon icon={Laptop} size={18} />
        <View className="min-w-24 flex-1">
          {model.endpoint && <CatalogHostIdentity key={model.host} {...model.endpoint} />}
          <View className="flex-row items-center gap-1.5">
            <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants" className={cn("size-2 rounded-full", model.connected ? "bg-live" : "bg-strong")} />
            <Label variant={model.host ? "caption" : "title"} tone={model.host ? "muted" : "ink"} accessibilityLiveRegion="polite">
            {model.connected
              ? t.viewer.connectedBadge
              : model.host && (model.loading || model.refreshing)
                ? t.viewer.connectingToHost
                : t.viewer.standbyBadge}
            </Label>
          </View>
        </View>
        <View className="flex-row flex-wrap items-center gap-1">
          <CatalogRoute model={model} />
          <Action
            icon={Settings}
            variant="ghost"
            size="icon"
            onPress={openSettings}
            label={t.viewer.btnSettings}
          />
        </View>
      </View>
      <CatalogErrorNotice model={model} />
      <UsbTransportStatus />
      <CatalogSettingsNotice model={model} openSettings={openSettings} />
    </>
  );
}
function DisplayListHeader({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  return (
    <View className="flex-row items-center justify-between gap-2">
      <Label variant="title" accessibilityRole="header" className="flex-1">
        {t.viewer.availableWindowsTitle}
      </Label>
      <Action
        icon={RefreshCw}
        variant="ghost"
        size="icon"
        accessibilityState={{ busy: model.loading || model.refreshing }}
        disabled={!model.host || model.loading || model.refreshing}
        onPress={model.handleRefresh}
        label={t.common.refresh}
      />
    </View>
  );
}
function DisplayListEmpty({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  if (model.displays.length || !model.connected || (!model.loading && model.visibleError)) return null;
  return (
    <Surface variant="card" className="gap-2 py-4">
      {model.loading ? (
        <>
          <ActivityIndicator />
          <Label accessibilityLiveRegion="polite">
            {t.viewer.searchingDisplays}
          </Label>
        </>
      ) : (
        <>
          <Label tone="muted">{t.viewer.emptyDisplays}</Label>
          <Action
            variant="secondary"
            onPress={model.handleRefresh}
            label={t.common.retry}
          />
        </>
      )}
    </Surface>
  );
}
function ActiveStreams({ model, onResolution }: { model: CatalogModel; onResolution: (session: number) => void }) {
  const { t } = useAppLanguage();
  return (
    <View className="gap-1">
      <View className="min-h-12 justify-center">
        <Label variant="title" accessibilityRole="header">{t.viewer.activeStreamsSection}</Label>
      </View>
      {model.streams.map((active) => (
        <ActiveStreamCard
          key={active.session}
          stream={active}
          model={model}
          onResolution={() => onResolution(active.session)}
        />
      ))}
    </View>
  );
}

function AvailableDisplays({ displays, model, split }: { displays: DisplayInfo[]; model: CatalogModel; split: boolean }) {
  if (!model.host || (!displays.length && model.displays.length)) return null;
  return (
    <View className={cn("gap-1", split && "min-w-0 flex-1")}>
      {model.streams.length > 0 && <DisplayListHeader model={model} />}
      {displays.length ? <CatalogDisplays displays={displays} model={model} split={split} /> : <DisplayListEmpty model={model} />}
    </View>
  );
}

function CatalogScreens({ model, wide, onResolution }: {
  model: CatalogModel;
  wide: boolean;
  onResolution: (session: number) => void;
}) {
  const available = model.displays.filter((display) => !model.streams.some((active) =>
    display.sourceId && active.sourceId ? display.sourceId === active.sourceId : display.index === active.sourceIndex,
  ));
  const hasStreams = model.streams.length > 0;
  const split = wide && hasStreams && available.length > 0;
  return (
    <View className={cn("gap-4", split && "flex-row items-start")}>
      {hasStreams && (
        <View className={cn(split && "min-w-0 flex-1")}>
          <ActiveStreams model={model} onResolution={onResolution} />
        </View>
      )}
      <AvailableDisplays displays={available} model={model} split={split} />
    </View>
  );
}

function CatalogTools({
  model,
  openFiles,
}: {
  model: CatalogModel;
  openFiles: () => void;
}) {
  const { t } = useAppLanguage();
  const [extension, setExtension] = useState(false);
  return (
    <View className="shrink-0 items-start pt-3">
      <View accessibilityRole="toolbar" accessibilityLabel={t.viewer.catalogTools} className="max-w-full flex-row flex-wrap items-center gap-x-0.5 rounded-lg bg-subtle p-1">
        <Action icon={FolderOpen} variant="ghost" size="compact" className="max-w-full px-1.5" onPress={openFiles} label={t.viewer.sectionFileTransfer} />
        <Action icon={Keyboard} variant="ghost" size="compact" className="max-w-full px-1.5" onPress={() => router.push("/input-sharing")} label={t.viewer.inputSharingTool} />
        {model.xrDevice && <Action icon={Send} variant="ghost" size="compact" className="max-w-full px-1.5" onPress={() => void model.openShortcutPicker()} label={t.viewer.sendShortcutTool} />}
        {model.extensionSupported && <Action icon={PanelsTopLeft} variant="ghost" size="compact" className="max-w-full px-1.5" label={t.viewer.extendDisplayTool} onPress={() => setExtension(true)} />}
      </View>
      <Sheet visible={extension} title={t.host.extDisplaySection} onClose={() => setExtension(false)}>
        {extension && <ExtensionSection model={model} />}
      </Sheet>
    </View>
  );
}
function ExtensionSection({ model }: { model: CatalogModel }) {
  const { t } = useAppLanguage();
  if (!model.extensionSupported) return null;
  return (
    <ExtensionDisplayCard
      t={t}
      exists={Boolean(model.extensionDisplay)}
      pending={model.extensionRemovalPending}
      busy={model.extensionOperation !== null}
      operation={model.extensionOperation}
      configurable={model.extensionConfigurable}
      status={model.extensionStatus}
      onOpen={(mode) => void model.handleCreateExtensionDisplay(mode)}
      onRemove={() => void model.handleRemoveExtensionDisplay()}
      onResize={(mode) => void model.handleResizeExtensionDisplay(mode)}
      onArrange={(position) =>
        void model.handleArrangeExtensionDisplay(position)
      }
    />
  );
}

export default function Catalog() {
  const { t } = useAppLanguage();
  const { colors } = useAppTheme();
  const model = useCatalogModel();
  const [tab, setTab] = useState<"screens" | "workspaces">("screens");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [pullRefreshing, setPullRefreshing] = useState(false);
  const pullRefresh = async () => {
    if (pullRefreshing || !model.host) return;
    setPullRefreshing(true);
    try {
      await model.handleRefresh();
    } finally {
      setPullRefreshing(false);
    }
  };
  const [filesOpen, setFilesOpen] = useState(false);
  const [resolutionSession, setResolutionSession] = useState<number | null>(
    null,
  );
  // Thermal 최신 스냅숏 예열(ADR-0006) — openDisplay 판정의 첫 값 확보.
  useEffect(() => {
    void thermalState.refresh();
  }, []);
  const stream =
    model.streams.find((item) => item.session === resolutionSession) ?? null;
  const openSettings = useCallback(() => setSettingsOpen(true), []);
  const closeSettings = useCallback(() => setSettingsOpen(false), []);
  const hasStreams = model.streams.length > 0;
  const wide = useIsWideLayout();
  return (
    <SafeArea className={cn("flex-1 bg-canvas", wide ? "p-6" : "p-4")} edges={["left", "right", "bottom"]}>
      <ScrollView
        className="min-h-0 flex-1"
        contentContainerClassName="gap-3"
        keyboardShouldPersistTaps="handled"
        refreshControl={
          <RefreshControl
            refreshing={pullRefreshing}
            onRefresh={pullRefresh}
            tintColor={colors.textPrimary}
          />
        }
      >
        <CatalogHeader model={model} openSettings={openSettings} />
        <View className="flex-row items-center justify-between gap-2">
          <View accessibilityRole="tablist" className={cn("flex-row items-center rounded-lg bg-subtle p-1", !wide && "min-w-0 flex-1")}>
            {([['screens', Monitor, t.viewer.screensTab], ['workspaces', UsersRound, t.viewer.workspacesTab]] as const).map(([key, icon, label]) => (
              <Action key={key} icon={wide ? icon : undefined} label={label} size="compact" variant={tab === key ? "secondary" : "ghost"} className={cn(!wide && "min-w-0 flex-1 px-1", tab === key && "border-transparent bg-surface")} accessibilityRole="tab" accessibilityState={{ selected: tab === key }} onPress={() => setTab(key)} />
            ))}
          </View>
          {tab === "screens" && !hasStreams && model.connected && <Action icon={RefreshCw} variant="ghost" size="icon" label={t.common.refresh} disabled={model.refreshing || model.loading} onPress={model.handleRefresh} />}
        </View>
        {tab === "screens" ? (
          <CatalogScreens model={model} wide={wide} onResolution={setResolutionSession} />
        ) : <Surface variant="inset"><Label tone="muted">{model.connected ? t.viewer.workspacesUnavailable : t.viewer.notConnectedError}</Label></Surface>}
      </ScrollView>
      {model.connected && <CatalogTools model={model} openFiles={() => setFilesOpen(true)} />}
      <Sheet
        visible={settingsOpen}
        title={t.viewer.settingsTitle}
        onClose={closeSettings}
      >
        <SettingsContent model={model} />
      </Sheet>
      <Sheet
        visible={filesOpen}
        title={t.viewer.sectionFileTransfer}
        onClose={() => setFilesOpen(false)}
      >
        {filesOpen ? <FileTransferCard colors={colors} /> : null}
      </Sheet>
      <Sheet
        visible={Boolean(stream)}
        title={t.viewer.resolutionSettingsTitle}
        onClose={() => setResolutionSession(null)}
      >
        {stream ? (
          <DisplaySizeCard
            key={stream.session}
            stream={stream}
            resizing={model.resizingSession === stream.session}
            onResizeSession={model.handleResizeSession}
            colors={colors}
          />
        ) : null}
      </Sheet>
    </SafeArea>
  );
}
