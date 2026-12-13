import { batch, setColorScheme, signal, Storage } from "nsh";
import { createNavStack } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { androidHostBridge } from "./hostBridge";
import type {
  ActiveStream,
  CatalogView,
  DiscoveredHost,
  DisplayInfo,
  KmNativeStatus,
  KmOptions,
  RecentHost,
  ThemeMode,
  UsbAccessoryState,
  ViewerPreferences,
  ViewerRoute,
} from "./types";

const THEME_KEY = "leftcar.viewer.nsh.theme";
const PREFS_KEY = "leftcar.viewer.nsh.prefs";

export const nav = createNavStack<ViewerRoute>([{ name: "home" }]);

export const themeMode = signal<ThemeMode>("system");
export const recentHosts = signal<RecentHost[]>([]);
export const recentLoading = signal(true);
export const discoveredHosts = signal<DiscoveredHost[]>([]);
export const usbState = signal<UsbAccessoryState>({
  attached: false,
  permitted: false,
  hostAddress: null,
});

export const connectedHost = signal<{ host: string; port: number; name: string } | null>(null);
export const catalog = signal<CatalogView | null>(null);
export const catalogLoading = signal(false);
export const catalogError = signal<string | null>(null);
export const catalogUnauthorized = signal(false);
export const activeStreams = signal<ActiveStream[]>([]);

export const settingsSheetOpen = signal(false);

export const preferences = signal<ViewerPreferences>({
  quality: "auto",
  showFps: false,
  audioEnabled: true,
  cursorOverlay: true,
  clipboardSync: false,
  closeStreamOnBack: true,
});

export const kmStatus = signal<KmNativeStatus>({
  available: false,
  state: "off",
  shizukuRunning: false,
  shizukuGranted: false,
  accessibilityEnabled: false,
});
export const kmOptions = signal<KmOptions>({
  macToAndroid: true,
  androidToMac: true,
  arrangementSide: "right",
});

export async function initViewerState(): Promise<void> {
  try {
    const savedTheme = await Storage.getItem(THEME_KEY);
    if (savedTheme === "light" || savedTheme === "dark" || savedTheme === "system") {
      themeMode.set(savedTheme);
      setColorScheme(savedTheme);
    }
    const savedPrefs = await Storage.getItem(PREFS_KEY);
    if (savedPrefs) {
      const parsed = JSON.parse(savedPrefs) as Partial<ViewerPreferences>;
      preferences.update((prev) => ({ ...prev, ...parsed }));
    }
  } catch {
    // Ignore storage issues in headless mode.
  }
  await refreshRecentHosts();
  try {
    const usb = await androidHostBridge.getUsbState();
    usbState.set(usb);
  } catch {
    // Ignore when not embedded in Android.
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

export function updatePreferences(patch: Partial<ViewerPreferences>): void {
  preferences.update((prev) => {
    const next = { ...prev, ...patch };
    void Storage.setItem(PREFS_KEY, JSON.stringify(next)).catch(() => undefined);
    return next;
  });
}

export async function refreshRecentHosts(): Promise<void> {
  recentLoading.set(true);
  try {
    const list = await ViewerCore.listRecentHosts();
    recentHosts.set(list);
  } catch {
    recentHosts.set([]);
  } finally {
    recentLoading.set(false);
  }
}

export async function connectAndOpenCatalog(target: {
  host: string;
  port: number;
  name: string;
}): Promise<void> {
  connectedHost.set(target);
  nav.push({
    name: "catalog",
    host: target.host,
    port: target.port,
    hostName: target.name,
  });
  await refreshCatalog(target.host, target.port, target.name);
}

export async function refreshCatalog(
  hostAddr: string,
  port: number,
  fallbackName: string,
): Promise<void> {
  catalogLoading.set(true);
  catalogError.set(null);
  catalogUnauthorized.set(false);
  try {
    const raw = await ViewerCore.requestControl(hostAddr, port, "getCatalog", null);
    const parsed = JSON.parse(raw) as CatalogView;
    const displayName = parsed.hostName || fallbackName || hostAddr;
    const updated = await ViewerCore.saveRecentHost(displayName, hostAddr, port, null);
    batch(() => {
      catalog.set({ ...parsed, displays: parsed.displays ?? [] });
      recentHosts.set(updated);
      connectedHost.set({ host: hostAddr, port, name: displayName });
    });
  } catch (cause) {
    const msg = cause instanceof Error ? cause.message : String(cause);
    batch(() => {
      catalogError.set(msg);
      catalogUnauthorized.set(
        msg.toLowerCase().includes("unauthorized") || msg.includes("401"),
      );
    });
  } finally {
    catalogLoading.set(false);
  }
}

export async function launchDisplayStream(
  hostAddr: string,
  port: number,
  display: DisplayInfo,
): Promise<void> {
  if (androidHostBridge.isEmbedded()) {
    const launched = await androidHostBridge.launchStreamWindow({
      host: hostAddr,
      port,
      display,
      preferences: preferences(),
    });
    activeStreams.update((prev) => [
      ...prev.filter((s) => s.sourceKey !== launched.sourceKey),
      {
        sessionId: launched.sessionId,
        sourceKey: launched.sourceKey,
        displayName: display.name,
        width: display.width,
        height: display.height,
        inputEnabled: false,
      },
    ]);
    return;
  }

  const captureBackend = catalog()?.captureBackends?.[0]?.id ?? null;
  const launched = await ViewerCore.startStream(
    hostAddr,
    port,
    display.sourceId ?? null,
    display.index,
    display.width,
    display.height,
    60,
    captureBackend,
  );

  activeStreams.update((prev) => [
    ...prev.filter((s) => s.sourceKey !== launched.instanceId),
    {
      sessionId: launched.sessionId,
      sourceKey: launched.instanceId,
      displayName: display.name,
      width: launched.width,
      height: launched.height,
      inputEnabled: true,
    },
  ]);

  nav.push({
    name: "stream",
    host: launched.host,
    controlPort: port,
    sessionId: launched.sessionId,
    instanceId: launched.instanceId,
    mediaPort: launched.port,
    sourceId: display.sourceId ?? null,
    sourceIndex: display.index,
    captureBackend,
    displayName: display.name,
    width: launched.width,
    height: launched.height,
    fps: launched.fps,
  });
}

export async function reconnectDisplayStream(params: {
  host: string;
  controlPort: number;
  previousSessionId: number;
  previousInstanceId: string;
  sourceId: string | null;
  sourceIndex: number;
  width: number;
  height: number;
  fps: number;
  captureBackend: string | null;
  displayName: string;
}) {
  try {
    await ViewerCore.stopStream(
      params.host,
      params.controlPort,
      params.previousSessionId,
      params.previousInstanceId,
    );
  } catch {
    // Best-effort cleanup of stale host session before reconnecting.
  }

  const launched = await ViewerCore.startStream(
    params.host,
    params.controlPort,
    params.sourceId,
    params.sourceIndex,
    params.width,
    params.height,
    params.fps,
    params.captureBackend,
  );

  activeStreams.update((prev) => [
    ...prev.filter(
      (s) => s.sourceKey !== params.previousInstanceId && s.sourceKey !== launched.instanceId,
    ),
    {
      sessionId: launched.sessionId,
      sourceKey: launched.instanceId,
      displayName: params.displayName,
      width: launched.width,
      height: launched.height,
      inputEnabled: true,
    },
  ]);

  return launched;
}

export async function stopDisplayStream(
  sourceKey: string,
  hostAddr?: string,
  controlPort?: number,
  sessionId?: number,
): Promise<void> {
  if (androidHostBridge.isEmbedded()) {
    await androidHostBridge.closeStreamWindow(sourceKey);
  } else if (hostAddr && controlPort && sessionId != null) {
    await ViewerCore.stopStream(hostAddr, controlPort, sessionId, sourceKey);
  }
  activeStreams.update((prev) => prev.filter((s) => s.sourceKey !== sourceKey));
}

export async function removeSavedHost(hostAddr: string, port: number): Promise<void> {
  const updated = await ViewerCore.removeRecentHost(hostAddr, port);
  recentHosts.set(updated);
  if (connectedHost()?.host === hostAddr && connectedHost()?.port === port) {
    connectedHost.set(null);
    catalog.set(null);
  }
}

export async function clearAllSavedHosts(): Promise<void> {
  await ViewerCore.clearRecentHosts();
  recentHosts.set([]);
}

export async function requestRemoteInput(
  hostAddr: string,
  port: number,
  sessionId: number,
): Promise<void> {
  await ViewerCore.requestControl(
    hostAddr,
    port,
    "requestInput",
    JSON.stringify({ session: sessionId }),
  );
}
