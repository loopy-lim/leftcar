import { NativeModules } from "react-native";
import type { SupportedLanguage } from "@leftcar/ui-tokens";
import type { PairedDeviceState, RevokeOutcome, SourceGrantView } from "../paired-device-state";
import type { PendingPairingView } from "../pairing/PendingApprovalSection";
import type { SessionRow } from "../sessionTypes";

export interface HostSourceView {
  sourceId?: string | null;
  index: number;
  name: string;
  width: number;
  height: number;
}

export interface PairingOfferView {
  offer_id: string;
  qr_payload: string;
  code: string;
  expires_in_secs: number;
}

export interface QrMatrixView {
  size: number;
  modules: string;
}

export interface ShareQueueEntryView {
  queueId: string;
  name: string;
  size: number;
}

export interface ShareSelectionOutcome {
  entries: ShareQueueEntryView[];
  rejected: { name: string; reason: string }[];
}

export interface ExperimentSettingsView {
  maxEncodeInFlight: number | null;
  frameTrace: boolean;
}

export interface SavedComputerView {
  name: string;
  host: string;
  port: number;
}

export interface ProbeResultView {
  reachable: boolean;
  latency: number;
  error: string;
}

export interface InputRequestView {
  session: number;
  device: string | null;
  ageMs: number;
}

export interface ViewerPairOutcome {
  status: "idle" | "pending" | "paired" | "rejected" | "timeout" | "cancelled" | "error";
  host?: string;
  port?: number;
  detail: string;
}

export interface ViewerCatalogResult {
  status: "ok" | "unauthorized" | "error";
  unauthorized: boolean;
  error: string;
  displays: HostSourceView[];
}

export interface ViewerStreamState {
  active: boolean;
  host: string;
  port: number;
  surfaceName: string;
  width: number;
  height: number;
  fps: number;
  framesRendered: number;
  inputEnabled: boolean;
  rttMs: number | null;
  error: string | null;
  commandError: string | null;
  terminatedReason: string | null;
}

export type TrayAction = "activate" | "show" | "pairing" | "stop_sharing" | "quit";

export interface TraySnapshot {
  title: string;
  detail: string;
  sharing: boolean;
  showLabel: string;
  pairingLabel: string;
  stopLabel: string;
  quitLabel: string;
}

export interface TrayUpdateResult {
  ok: boolean;
  detail: string;
}

export interface ViewerOpenStreamOptions {
  host: string;
  port: number;
  sourceId?: string | null;
  sourceIndex: number;
  width: number;
  height: number;
  fps?: number;
  surfaceName?: string;
}

export interface ViewerInputPayload {
  kind: "move" | "button" | "scroll" | "key" | "text" | "release_all";
  x?: number;
  y?: number;
  button?: number;
  down?: boolean;
  scrollH?: number;
  scrollV?: number;
  keyCode?: number;
  metaState?: number;
  text?: string;
}

export interface HostRuntimeStatus {
  connected: boolean;
  port: number;
  detail: string;
  managed?: boolean;
}

export interface HostSettingsSnapshot {
  clipboardShare: boolean;
  privacyCurtain: boolean;
  streamingBadge: boolean;
  wanAccess: boolean;
}

export interface HostDashboardSnapshot {
  runtime: HostRuntimeStatus;
  sessions: SessionRow[];
  inputRequests: InputRequestView[];
  pendingPairings: PendingPairingView[];
  pairedState: PairedDeviceState;
  sources: HostSourceView[];
  controlPort: number | null;
  lanIp: string | null;
  screenPermission: boolean | null;
  inputPermission: boolean | null;
  fileShareEnabled: boolean | null;
  shareQueue: ShareQueueEntryView[];
  partialErrors: string[];
}

export interface NativeHostBridgeModule {
  panelRequest(command: string, payload?: string): Promise<string>;
  hostSnapshot(): Promise<string>;
  renderQrMatrix(payload: string): Promise<QrMatrixView>;
  listViewerComputers(): Promise<string>;
  saveViewerComputer(name: string, host: string, port: number): Promise<string>;
  forgetViewerComputer(host: string, port: number): Promise<string>;
  probeComputer(host: string, port: number): Promise<ProbeResultView>;
  discoverViewerComputers(): Promise<string>;
  pairViewerComputer(host: string, port: number, code: string, deviceName: string): Promise<string>;
  viewerPairState(): Promise<string>;
  cancelViewerPair(): Promise<boolean>;
  loadViewerCatalog(host: string, port: number): Promise<string>;
  openViewerStream(
    host: string,
    port: number,
    sourceId: string,
    sourceIndex: number,
    width: number,
    height: number,
    fps: number,
    surfaceName: string,
  ): Promise<string>;
  closeViewerStream(): Promise<boolean>;
  viewerStreamState(): Promise<string>;
  setViewerControl(enabled: boolean): Promise<boolean>;
  sendViewerInput(input: ViewerInputPayload): Promise<boolean>;
  trayUpdate(snapshot: TraySnapshot): Promise<TrayUpdateResult>;
  trayTakeActions(): { actions: TrayAction[] };
  quit(): Promise<boolean>;
}

interface UnikitWindowModule {
  setTitle?(title: string): void;
  setFullscreen?(enabled: boolean): void;
  setAlwaysOnTop?(enabled: boolean): void;
  setVisible?(visible: boolean): void;
  focus?(): void;
}

interface ClipboardModule {
  setString?(text: string): void;
}

export interface HostDesktopBridge {
  panelCall<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  loadHostSnapshot(): Promise<HostDashboardSnapshot>;
  loadSettings(): Promise<HostSettingsSnapshot>;
  loadExperiments(): Promise<ExperimentSettingsView>;
  setExperiments(experiment: ExperimentSettingsView): Promise<ExperimentSettingsView>;
  requestInputPermission(): Promise<boolean>;
  beginPairing(): Promise<PairingOfferView>;
  cancelPairing(offerId: string): Promise<void>;
  renderQrMatrix(payload: string): Promise<QrMatrixView>;
  approvePendingPairing(offerId: string): Promise<void>;
  rejectPendingPairing(offerId: string): Promise<void>;
  setSourceGrants(deviceId: string, sourceIds: string[], credentialId: string): Promise<SourceGrantView>;
  revokePairedDevice(deviceId: string): Promise<RevokeOutcome>;
  revokeAllDevices(): Promise<RevokeOutcome>;
  setSessionInput(session: number, enabled: boolean): Promise<void>;
  setSessionQuality(session: number, quality: number | null): Promise<void>;
  forceStopSession(session: number): Promise<void>;
  setFileShare(enabled: boolean): Promise<void>;
  addShareFiles(): Promise<ShareSelectionOutcome>;
  removeShareFile(queueId: string): Promise<void>;
  setSetting(
    command: "set_clipboard_share" | "set_privacy_curtain" | "set_streaming_badge" | "set_wan_access",
    enabled: boolean,
  ): Promise<void>;
  setLanguage(language: SupportedLanguage): Promise<void>;
  copyText(text: string): boolean;
  setWindowTitle(title: string): void;
  setWindowFullscreen(enabled: boolean): void;
  setWindowAlwaysOnTop(enabled: boolean): void;
  listViewerComputers(): Promise<SavedComputerView[]>;
  saveViewerComputer(computer: SavedComputerView): Promise<SavedComputerView[]>;
  forgetViewerComputer(host: string, port: number): Promise<SavedComputerView[]>;
  probeComputer(host: string, port: number): Promise<ProbeResultView>;
  discoverViewerComputers(): Promise<SavedComputerView[]>;
  pairViewerComputer(
    host: string,
    port: number,
    code: string,
    deviceName: string,
  ): Promise<ViewerPairOutcome>;
  viewerPairState(): Promise<ViewerPairOutcome>;
  cancelViewerPair(): Promise<boolean>;
  loadViewerCatalog(host: string, port: number): Promise<ViewerCatalogResult>;
  openViewerStream(options: ViewerOpenStreamOptions): Promise<ViewerStreamState>;
  closeViewerStream(): Promise<boolean>;
  viewerStreamState(): Promise<ViewerStreamState>;
  setViewerControl(enabled: boolean): Promise<boolean>;
  sendViewerInput(input: ViewerInputPayload): Promise<boolean>;
  updateTray(snapshot: TraySnapshot): Promise<TrayUpdateResult>;
  takeTrayActions(): TrayAction[];
  showWindow(): void;
  quit(): void;
}

export function extractGrantableSourceIds(sources: HostSourceView[]): string[] {
  return sources
    .map((source) => source.sourceId)
    .filter((sourceId): sourceId is string => typeof sourceId === "string" && sourceId.length > 0);
}

export function mapStagePointToRemote(
  locationX: number,
  locationY: number,
  stageWidth: number,
  stageHeight: number,
  streamWidth: number,
  streamHeight: number,
): { x: number; y: number } | null {
  if (!(stageWidth > 0 && stageHeight > 0 && streamWidth > 0 && streamHeight > 0)) {
    return null;
  }
  const scale = Math.min(stageWidth / streamWidth, stageHeight / streamHeight);
  const drawWidth = streamWidth * scale;
  const drawHeight = streamHeight * scale;
  const offsetX = (stageWidth - drawWidth) * 0.5;
  const offsetY = (stageHeight - drawHeight) * 0.5;
  if (
    locationX < offsetX ||
    locationX > offsetX + drawWidth ||
    locationY < offsetY ||
    locationY > offsetY + drawHeight
  ) {
    return null;
  }
  const nx = Math.max(0, Math.min(1, (locationX - offsetX) / drawWidth));
  const ny = Math.max(0, Math.min(1, (locationY - offsetY) / drawHeight));
  return { x: Math.round(nx * 65535), y: Math.round(ny * 65535) };
}

function normalizeStreamState(state: ViewerStreamState): ViewerStreamState {
  return { ...state, commandError: state.commandError ?? null };
}

function getNativeModule(): NativeHostBridgeModule {
  const mod = (NativeModules as Record<string, unknown>).LeftcarHostBridge as NativeHostBridgeModule | undefined;
  if (!mod) {
    throw new Error("LeftcarHostBridge Rustra plugin is not loaded. Launch with --rustra-plugin leftcar-host-unikit.");
  }
  return mod;
}

function getWindowModule(): UnikitWindowModule | undefined {
  return (NativeModules as Record<string, unknown>).UnikitWindow as UnikitWindowModule | undefined;
}

function getClipboardModule(): ClipboardModule | undefined {
  return (NativeModules as Record<string, unknown>).Clipboard as ClipboardModule | undefined;
}

function parseJson<T>(raw: string, label: string): T {
  try {
    return JSON.parse(raw) as T;
  } catch (error) {
    throw new Error(`Invalid ${label} JSON: ${String(error)}`);
  }
}

export function createHostDesktopBridge(resolveModule: () => NativeHostBridgeModule = getNativeModule): HostDesktopBridge {
  const panelCall = async <T,>(command: string, args?: Record<string, unknown>): Promise<T> => {
    const payload = args === undefined ? "" : JSON.stringify(args);
    const raw = await resolveModule().panelRequest(command, payload);
    return parseJson<T>(raw, command);
  };

  return {
    panelCall,
    async loadHostSnapshot() {
      const raw = await resolveModule().hostSnapshot();
      const parsed = parseJson<HostDashboardSnapshot>(raw, "host_snapshot");
      return {
        ...parsed,
        sessions: Array.isArray(parsed.sessions) ? parsed.sessions : [],
        inputRequests: Array.isArray(parsed.inputRequests) ? parsed.inputRequests : [],
        pendingPairings: Array.isArray(parsed.pendingPairings) ? parsed.pendingPairings : [],
        pairedState: parsed.pairedState ?? { revision: -1, devices: [] },
        sources: Array.isArray(parsed.sources) ? parsed.sources : [],
        fileShareEnabled: typeof parsed.fileShareEnabled === "boolean" ? parsed.fileShareEnabled : null,
        shareQueue: Array.isArray(parsed.shareQueue) ? parsed.shareQueue : [],
        partialErrors: Array.isArray(parsed.partialErrors) ? parsed.partialErrors : [],
      };
    },
    async loadSettings() {
      const [clipboardShare, privacyCurtain, streamingBadge, wanAccess] = await Promise.all([
        panelCall<boolean>("get_clipboard_share"),
        panelCall<boolean>("get_privacy_settings"),
        panelCall<boolean>("get_streaming_badge"),
        panelCall<boolean>("get_wan_access"),
      ]);
      return { clipboardShare, privacyCurtain, streamingBadge, wanAccess };
    },
    async loadExperiments() {
      const raw = await panelCall<Partial<ExperimentSettingsView>>("get_experiments");
      return {
        maxEncodeInFlight: typeof raw?.maxEncodeInFlight === "number" ? raw.maxEncodeInFlight : null,
        frameTrace: Boolean(raw?.frameTrace),
      };
    },
    setExperiments: (experiment) =>
      panelCall<ExperimentSettingsView>("set_experiments", { experiment }),
    requestInputPermission: () => panelCall<boolean>("request_input_permission"),
    beginPairing: () => panelCall<PairingOfferView>("begin_pairing"),
    cancelPairing: async (offerId) => {
      await panelCall("cancel_pairing", { offerId });
    },
    renderQrMatrix: (payload) => resolveModule().renderQrMatrix(payload),
    approvePendingPairing: async (offerId) => {
      await panelCall("approve_pending_pairing", { offerId });
    },
    rejectPendingPairing: async (offerId) => {
      await panelCall("reject_pending_pairing", { offerId });
    },
    setSourceGrants: (deviceId, sourceIds, credentialId) =>
      panelCall<SourceGrantView>("set_source_grants", { deviceId, sourceIds, credentialId }),
    revokePairedDevice: (deviceId) => panelCall<RevokeOutcome>("revoke_paired_device", { deviceId }),
    revokeAllDevices: () => panelCall<RevokeOutcome>("revoke_all_devices"),
    setSessionInput: async (session, enabled) => {
      await panelCall("set_session_input", { session, enabled });
    },
    setSessionQuality: async (session, quality) => {
      await panelCall("set_session_quality", { session, quality });
    },
    forceStopSession: async (session) => {
      await panelCall("force_stop_session", { session });
    },
    setFileShare: async (enabled) => {
      await panelCall("set_file_share", { enabled });
    },
    addShareFiles: () => panelCall<ShareSelectionOutcome>("add_share_files"),
    removeShareFile: async (queueId) => {
      await panelCall("remove_share_file", { queueId });
    },
    setSetting: async (command, enabled) => {
      await panelCall(command, { enabled });
    },
    setLanguage: async (language) => {
      await panelCall("set_language", { language });
    },
    copyText(text) {
      const clipboard = getClipboardModule();
      if (!clipboard?.setString) return false;
      try {
        clipboard.setString(text);
        return true;
      } catch {
        return false;
      }
    },
    setWindowTitle(title) {
      getWindowModule()?.setTitle?.(title);
    },
    setWindowFullscreen(enabled) {
      getWindowModule()?.setFullscreen?.(enabled);
    },
    setWindowAlwaysOnTop(enabled) {
      getWindowModule()?.setAlwaysOnTop?.(enabled);
    },
    async listViewerComputers() {
      const raw = await resolveModule().listViewerComputers();
      return parseJson<SavedComputerView[]>(raw, "viewer_computers");
    },
    async saveViewerComputer(computer) {
      const raw = await resolveModule().saveViewerComputer(computer.name, computer.host, computer.port);
      return parseJson<SavedComputerView[]>(raw, "viewer_computers");
    },
    async forgetViewerComputer(host, port) {
      const raw = await resolveModule().forgetViewerComputer(host, port);
      return parseJson<SavedComputerView[]>(raw, "viewer_computers");
    },
    probeComputer: (host, port) => resolveModule().probeComputer(host, port),
    async discoverViewerComputers() {
      const raw = await resolveModule().discoverViewerComputers();
      return parseJson<SavedComputerView[]>(raw, "viewer_discover");
    },
    async pairViewerComputer(host, port, code, deviceName) {
      const raw = await resolveModule().pairViewerComputer(host, port, code, deviceName);
      return parseJson<ViewerPairOutcome>(raw, "viewer_pair");
    },
    async viewerPairState() {
      const raw = await resolveModule().viewerPairState();
      return parseJson<ViewerPairOutcome>(raw, "viewer_pair_state");
    },
    cancelViewerPair: () => resolveModule().cancelViewerPair(),
    async loadViewerCatalog(host, port) {
      const raw = await resolveModule().loadViewerCatalog(host, port);
      return parseJson<ViewerCatalogResult>(raw, "viewer_catalog");
    },
    async openViewerStream(options) {
      const raw = await resolveModule().openViewerStream(
        options.host,
        options.port,
        options.sourceId ?? "",
        options.sourceIndex,
        options.width,
        options.height,
        options.fps ?? 60,
        options.surfaceName ?? "leftcar-viewer",
      );
      return normalizeStreamState(parseJson<ViewerStreamState>(raw, "viewer_open_stream"));
    },
    closeViewerStream: () => resolveModule().closeViewerStream(),
    async viewerStreamState() {
      const raw = await resolveModule().viewerStreamState();
      return normalizeStreamState(parseJson<ViewerStreamState>(raw, "viewer_stream_state"));
    },
    setViewerControl: (enabled) => resolveModule().setViewerControl(enabled),
    sendViewerInput: (input) => resolveModule().sendViewerInput(input),
    async updateTray(snapshot) {
      const result = await resolveModule().trayUpdate(snapshot);
      return { ok: Boolean(result?.ok), detail: typeof result?.detail === "string" ? result.detail : "" };
    },
    takeTrayActions() {
      const parsed = resolveModule().trayTakeActions();
      return Array.isArray(parsed?.actions) ? parsed.actions : [];
    },
    showWindow() {
      const window = getWindowModule();
      window?.setVisible?.(true);
      window?.focus?.();
    },
    quit() {
      void resolveModule().quit();
    },
  };
}
