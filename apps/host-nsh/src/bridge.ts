import { HostBridge, ViewerBridge } from "leftcar-host-native";
import type {
  DesktopComputer,
  HostPlatform,
  HostSourceView,
  InputRequestRow,
  KmConsentState,
  PairedDeviceView,
  PairingOfferView,
  PendingPairingView,
  QrMatrixData,
  SessionRow,
  ShareQueueEntry,
  VirtualDisplayStatus,
} from "./types";

async function invokePanel<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const argsJson = args ? JSON.stringify(args) : null;
  const raw = await HostBridge.call(command, argsJson);
  return (raw ? JSON.parse(raw) : undefined) as T;
}

export const hostApi = {
  runtimeInfo: () => HostBridge.runtimeInfo(),
  discover: () => HostBridge.discover(),
  startSidecar: (binaryPath?: string) => HostBridge.startSidecar(binaryPath ?? null),
  qrMatrix: (payload: string): QrMatrixData => HostBridge.qrMatrix(payload),

  getStatus: () => invokePanel<{ sessions: SessionRow[] }>("get_status"),
  listInputRequests: () => invokePanel<InputRequestRow[]>("list_input_requests"),
  getHostPlatform: () => invokePanel<HostPlatform>("get_host_platform"),
  getControlPort: () => invokePanel<number>("get_control_port"),
  getLanIp: () => invokePanel<string | null>("get_lan_ip"),
  getInputPermission: () => invokePanel<boolean>("get_input_permission"),
  requestInputPermission: () => invokePanel<boolean>("request_input_permission"),
  getScreenPermission: () => invokePanel<boolean>("get_screen_permission"),
  openSystemSettings: (pane: "screen" | "accessibility") =>
    invokePanel<void>("open_system_settings", { pane: pane === "screen" ? "screen_capture" : pane }),

  setSessionInput: (session: number, enabled: boolean) =>
    invokePanel<void>("set_session_input", { session, enabled }),
  setSessionQuality: (session: number, quality: number | null) =>
    invokePanel<void>("set_session_quality", { session, quality }),
  forceStopSession: (session: number) =>
    invokePanel<void>("force_stop_session", { session }),

  beginPairing: async (): Promise<PairingOfferView> => {
    const raw = await invokePanel<Record<string, unknown>>("begin_pairing");
    return {
      id: String(raw.offer_id ?? raw.id ?? ""),
      code: String(raw.code ?? ""),
      qrPayload: String(raw.qr_payload ?? raw.qrPayload ?? ""),
      expiresInSecs: Number(raw.expires_in_secs ?? raw.expiresInSecs ?? 120),
    };
  },
  cancelPairing: (offerId?: string) =>
    invokePanel<void>("cancel_pairing", offerId ? { offerId } : undefined),
  listPendingPairings: () => invokePanel<PendingPairingView[]>("list_pending_pairings"),
  approvePendingPairing: (id: string, grantedSources?: string[]) =>
    invokePanel<void>("approve_pending_pairing", {
      id,
      ...(grantedSources ? { grantedSources } : {}),
    }),
  rejectPendingPairing: (id: string) =>
    invokePanel<void>("reject_pending_pairing", { id }),

  listPairedDevices: async (): Promise<PairedDeviceView[]> => {
    const list = await invokePanel<Array<Record<string, unknown>>>("list_paired_devices");
    return (list ?? []).map((item) => {
      const grants = item.source_grants as { sourceIds?: string[]; input?: boolean } | undefined;
      return {
        deviceId: String(item.device_id ?? item.deviceId ?? ""),
        deviceName: String(item.name ?? item.deviceName ?? ""),
        pairedAtMs: Number(item.pairedAtMs ?? 0),
        grantedSources: grants?.sourceIds ?? (item.grantedSources as string[] | undefined),
        inputDenied: grants?.input === false || Boolean(item.inputDenied),
      };
    });
  },
  listHostSources: () => invokePanel<HostSourceView[]>("list_host_sources"),
  setSourceGrants: (deviceId: string, sourceIds: string[]) =>
    invokePanel<void>("set_source_grants", { deviceId, sourceIds }),
  revokePairedDevice: (deviceId: string) =>
    invokePanel<void>("revoke_paired_device", { deviceId }),
  revokeAllDevices: () => invokePanel<void>("revoke_all_devices"),

  getClipboardShare: () => invokePanel<boolean>("get_clipboard_share"),
  setClipboardShare: (enabled: boolean) =>
    invokePanel<void>("set_clipboard_share", { enabled }),
  getFileShare: () => invokePanel<boolean>("get_file_share"),
  setFileShare: (enabled: boolean) =>
    invokePanel<void>("set_file_share", { enabled }),
  getPrivacySettings: () => invokePanel<boolean>("get_privacy_settings"),
  setPrivacyCurtain: (enabled: boolean) =>
    invokePanel<void>("set_privacy_curtain", { enabled }),
  getStreamingBadge: () => invokePanel<boolean>("get_streaming_badge"),
  setStreamingBadge: (enabled: boolean) =>
    invokePanel<void>("set_streaming_badge", { enabled }),
  getWanAccess: () => invokePanel<boolean>("get_wan_access"),
  setWanAccess: (enabled: boolean) =>
    invokePanel<void>("set_wan_access", { enabled }),
  getKmConsent: () => invokePanel<KmConsentState>("get_km_consent"),
  setKmConsent: (consent: KmConsentState) =>
    invokePanel<void>("set_km_consent", { ...consent }),
  virtualDisplayStatus: () => invokePanel<VirtualDisplayStatus>("virtual_display_status"),
  virtualDisplayCreate: (width: number, height: number) =>
    invokePanel<VirtualDisplayStatus>("virtual_display_create", { width, height }),
  virtualDisplayRemove: () => invokePanel<VirtualDisplayStatus>("virtual_display_remove"),
  listShareQueue: () => invokePanel<ShareQueueEntry[]>("list_share_queue"),
  removeShareFile: (id: string) => invokePanel<void>("remove_share_file", { id }),
  setLanguage: (language: "ko" | "en") => invokePanel<void>("set_language", { language }),
};

export const desktopViewerApi = {
  parseEndpoint: (input: string) => ViewerBridge.parseEndpoint(input),
  parseQr: (raw: string) => ViewerBridge.parseQr(raw),
  isTrustedHost: (host: string) => ViewerBridge.isTrustedHost(host),
  nearby: (): Promise<DesktopComputer[]> => ViewerBridge.nearby(),
  listComputers: (): Promise<DesktopComputer[]> => ViewerBridge.listComputers(),
  saveComputer: (name: string, host: string, port: number): Promise<DesktopComputer[]> =>
    ViewerBridge.saveComputer(name, host, port),
  removeComputer: (host: string, port: number): Promise<DesktopComputer[]> =>
    ViewerBridge.removeComputer(host, port),
  fetchCatalog: (host: string, port: number) => ViewerBridge.fetchCatalog(host, port),
  pairByCode: (host: string, port: number, code: string) =>
    ViewerBridge.pairByCode(host, port, code),
  pairByQr: (rawQr: string, code: string) => ViewerBridge.pairByQr(rawQr, code),
};
