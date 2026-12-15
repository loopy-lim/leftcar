import { batch, Clipboard, computed, setColorScheme, signal, Storage } from "nsh";
import { hostApi } from "./bridge";
import { language } from "./i18n";
import type {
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
  ThemeMode,
  VirtualDisplayStatus,
} from "./types";

const THEME_KEY = "leftcar.nsh.theme";

export type WorkspaceMode = "host" | "viewer";

export const workspaceMode = signal<WorkspaceMode>("host");
export const themeMode = signal<ThemeMode>("system");

export const hostReady = signal(false);
export const hostConnecting = signal(false);
export const hostError = signal<string | null>(null);
export const hostPlatform = signal<HostPlatform>("linux");
export const controlPort = signal(7777);
export const lanIp = signal<string | null>(null);
export const screenPermission = signal(true);
export const inputPermission = signal(true);

export const sessions = signal<SessionRow[]>([]);
export const inputRequests = signal<InputRequestRow[]>([]);
export const pendingPairings = signal<PendingPairingView[]>([]);
export const pairedDevices = signal<PairedDeviceView[]>([]);
export const hostSources = signal<HostSourceView[]>([]);

export const showInspector = signal(false);
export const busySessionId = signal<number | null>(null);
export const sessionErrors = signal<Record<number, string>>({});

export const pairingOpen = signal(false);
export const pairingLoading = signal(false);
export const pairingOffer = signal<PairingOfferView | null>(null);
export const pairingQr = signal<QrMatrixData | null>(null);
export const pairingError = signal<string | null>(null);

export const settingsOpen = signal(false);
export const devicesOpen = signal(false);
type CopyTarget = "address" | "code" | "link";
export const copiedFeedback = signal<CopyTarget | null>(null);

export const clipboardShare = signal(false);
export const fileShare = signal(false);
export const privacyCurtain = signal(false);
export const streamingBadge = signal(true);
export const wanAccess = signal(false);
export const kmConsent = signal<KmConsentState>({
  macToAndroid: false,
  androidToMac: false,
});
export const virtualDisplay = signal<VirtualDisplayStatus | null>(null);
export const shareQueue = signal<ShareQueueEntry[]>([]);
export const settingsError = signal<string | null>(null);
export const settingsBusy = signal(false);

export const activeSessions = computed(() =>
  sessions().filter(
    (s) => s.state !== "stopped" && s.state !== "ended" && s.state !== "failed",
  ),
);

export const isStreaming = computed(() => activeSessions().length > 0);

export const hostAddressLabel = computed(() => {
  const ip = lanIp();
  return ip ? `${ip}:${controlPort()}` : `127.0.0.1:${controlPort()}`;
});

export async function initTheme(): Promise<void> {
  try {
    const saved = await Storage.getItem(THEME_KEY);
    if (saved === "light" || saved === "dark" || saved === "system") {
      themeMode.set(saved);
      setColorScheme(saved);
    }
  } catch {
    // Ignore storage errors in restricted/headless contexts.
  }
}

export function cycleThemeMode(): void {
  const current = themeMode();
  const next: ThemeMode =
    current === "system" ? "light" : current === "light" ? "dark" : "system";
  themeMode.set(next);
  setColorScheme(next);
  void Storage.setItem(THEME_KEY, next).catch(() => undefined);
}

let copiedTimer: ReturnType<typeof setTimeout> | undefined;
export async function copyToClipboard(target: CopyTarget, text: string): Promise<boolean> {
  try {
    await Clipboard.writeText(text);
    copiedFeedback.set(target);
    if (copiedTimer) clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => copiedFeedback.set(null), 1800);
    return true;
  } catch {
    return false;
  }
}

export async function refreshHostStatus(): Promise<void> {
  try {
    const [
      status,
      screenOk,
      inputOk,
      platformName,
      port,
      ip,
      requests,
      pending,
      devices,
      sources,
    ] = await Promise.all([
      hostApi.getStatus(),
      hostApi.getScreenPermission().catch(() => true),
      hostApi.getInputPermission().catch(() => true),
      hostApi.getHostPlatform().catch(() => hostPlatform()),
      hostApi.getControlPort().catch(() => 7777),
      hostApi.getLanIp().catch(() => null),
      hostApi.listInputRequests().catch(() => [] as InputRequestRow[]),
      hostApi.listPendingPairings().catch(() => [] as PendingPairingView[]),
      hostApi.listPairedDevices().catch(() => [] as PairedDeviceView[]),
      hostApi.listHostSources().catch(() => [] as HostSourceView[]),
    ]);

    batch(() => {
      sessions.set(status?.sessions ?? []);
      screenPermission.set(Boolean(screenOk));
      inputPermission.set(Boolean(inputOk));
      hostPlatform.set(platformName);
      controlPort.set(port);
      lanIp.set(ip);
      inputRequests.set(requests ?? []);
      pendingPairings.set(pending ?? []);
      pairedDevices.set(devices ?? []);
      hostSources.set(sources ?? []);
      hostReady.set(true);
      hostError.set(null);
    });
  } catch (cause) {
    batch(() => {
      hostReady.set(false);
      hostError.set(cause instanceof Error ? cause.message : String(cause));
    });
  }
}

export async function ensureHostConnected(allowSpawn = false): Promise<void> {
  if (hostConnecting()) return;
  hostConnecting.set(true);
  try {
    if (allowSpawn) {
      await hostApi.startSidecar();
    }
    await refreshHostStatus();
    void hostApi.setLanguage(language()).catch(() => undefined);
  } catch (cause) {
    hostError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    hostConnecting.set(false);
  }
}

export async function toggleSessionInput(row: SessionRow): Promise<void> {
  busySessionId.set(row.session);
  try {
    await hostApi.setSessionInput(row.session, !row.inputEnabled);
    sessionErrors.update((prev) => {
      const next = { ...prev };
      delete next[row.session];
      return next;
    });
    await refreshHostStatus();
  } catch (cause) {
    sessionErrors.update((prev) => ({
      ...prev,
      [row.session]: cause instanceof Error ? cause.message : String(cause),
    }));
  } finally {
    busySessionId.set(null);
  }
}

export async function setSessionQuality(
  row: SessionRow,
  quality: number | null,
): Promise<void> {
  busySessionId.set(row.session);
  try {
    await hostApi.setSessionQuality(row.session, quality);
    await refreshHostStatus();
  } catch (cause) {
    sessionErrors.update((prev) => ({
      ...prev,
      [row.session]: cause instanceof Error ? cause.message : String(cause),
    }));
  } finally {
    busySessionId.set(null);
  }
}

export async function stopSession(sessionId: number): Promise<void> {
  busySessionId.set(sessionId);
  try {
    await hostApi.forceStopSession(sessionId);
    await refreshHostStatus();
  } catch (cause) {
    sessionErrors.update((prev) => ({
      ...prev,
      [sessionId]: cause instanceof Error ? cause.message : String(cause),
    }));
  } finally {
    busySessionId.set(null);
  }
}

export async function openPairingDialog(): Promise<void> {
  pairingOpen.set(true);
  await refreshPairingOffer();
}

export async function refreshPairingOffer(): Promise<void> {
  pairingLoading.set(true);
  pairingError.set(null);
  try {
    const offer = await hostApi.beginPairing();
    const matrix = hostApi.qrMatrix(offer.qrPayload);
    batch(() => {
      pairingOffer.set(offer);
      pairingQr.set(matrix);
    });
  } catch (cause) {
    pairingError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    pairingLoading.set(false);
  }
}

export async function closePairingDialog(): Promise<void> {
  const current = pairingOffer();
  pairingOpen.set(false);
  pairingOffer.set(null);
  pairingQr.set(null);
  if (current) {
    void hostApi.cancelPairing(current.id).catch(() => undefined);
  }
}

export async function approvePending(
  id: string,
  grantedSources?: string[],
): Promise<void> {
  await hostApi.approvePendingPairing(id, grantedSources);
  await refreshHostStatus();
}

export async function rejectPending(id: string): Promise<void> {
  await hostApi.rejectPendingPairing(id);
  await refreshHostStatus();
}

export async function revokeDevice(deviceId: string): Promise<void> {
  await hostApi.revokePairedDevice(deviceId);
  await refreshHostStatus();
}

export async function revokeAllDevices(): Promise<void> {
  await hostApi.revokeAllDevices();
  await refreshHostStatus();
}

export async function loadSettings(): Promise<void> {
  settingsBusy.set(true);
  settingsError.set(null);
  try {
    const [clip, file, curtain, badge, wan, km, vd, queue] = await Promise.all([
      hostApi.getClipboardShare().catch(() => false),
      hostApi.getFileShare().catch(() => false),
      hostApi.getPrivacySettings().catch(() => false),
      hostApi.getStreamingBadge().catch(() => true),
      hostApi.getWanAccess().catch(() => false),
      hostApi.getKmConsent().catch(() => ({ macToAndroid: false, androidToMac: false })),
      hostApi.virtualDisplayStatus().catch(() => null),
      hostApi.listShareQueue().catch(() => [] as ShareQueueEntry[]),
    ]);
    batch(() => {
      clipboardShare.set(Boolean(clip));
      fileShare.set(Boolean(file));
      privacyCurtain.set(Boolean(curtain));
      streamingBadge.set(Boolean(badge));
      wanAccess.set(Boolean(wan));
      kmConsent.set(km);
      virtualDisplay.set(vd);
      shareQueue.set(queue ?? []);
    });
  } catch (cause) {
    settingsError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    settingsBusy.set(false);
  }
}

export async function updateSetting(
  key: "clipboard" | "file" | "curtain" | "badge" | "wan",
  enabled: boolean,
): Promise<void> {
  settingsBusy.set(true);
  settingsError.set(null);
  try {
    switch (key) {
      case "clipboard":
        await hostApi.setClipboardShare(enabled);
        clipboardShare.set(enabled);
        break;
      case "file":
        await hostApi.setFileShare(enabled);
        fileShare.set(enabled);
        break;
      case "curtain":
        await hostApi.setPrivacyCurtain(enabled);
        privacyCurtain.set(enabled);
        break;
      case "badge":
        await hostApi.setStreamingBadge(enabled);
        streamingBadge.set(enabled);
        break;
      case "wan":
        await hostApi.setWanAccess(enabled);
        wanAccess.set(enabled);
        break;
    }
  } catch (cause) {
    settingsError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    settingsBusy.set(false);
  }
}

export async function updateKmDirection(
  direction: "macToAndroid" | "androidToMac",
  enabled: boolean,
): Promise<void> {
  const next = { ...kmConsent(), [direction]: enabled };
  settingsBusy.set(true);
  try {
    await hostApi.setKmConsent(next);
    kmConsent.set(next);
  } catch (cause) {
    settingsError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    settingsBusy.set(false);
  }
}

export async function toggleVirtualDisplay(): Promise<void> {
  const current = virtualDisplay();
  settingsBusy.set(true);
  settingsError.set(null);
  try {
    const next = current?.active
      ? await hostApi.virtualDisplayRemove()
      : await hostApi.virtualDisplayCreate(1920, 1080);
    virtualDisplay.set(next);
  } catch (cause) {
    settingsError.set(cause instanceof Error ? cause.message : String(cause));
  } finally {
    settingsBusy.set(false);
  }
}

export async function removeQueuedFile(id: string): Promise<void> {
  await hostApi.removeShareFile(id);
  const queue = await hostApi.listShareQueue().catch(() => [] as ShareQueueEntry[]);
  shareQueue.set(queue);
}
