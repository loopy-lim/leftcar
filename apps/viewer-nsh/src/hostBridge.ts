import { host } from "nsh";
import type {
  DiscoveredHost,
  DisplayInfo,
  KmNativeStatus,
  KmOptions,
  UsbAccessoryState,
  ViewerPreferences,
} from "./types";

export const androidHostBridge = {
  isEmbedded(): boolean {
    return host.available();
  },

  async startDiscovery(): Promise<void> {
    if (!host.available()) return;
    await host.call("nsd.start");
  },

  async stopDiscovery(): Promise<void> {
    if (!host.available()) return;
    await host.call("nsd.stop");
  },

  onHostFound(listener: (found: DiscoveredHost) => void): () => void {
    if (!host.available()) return () => undefined;
    return host.on<DiscoveredHost>("nsd.found", listener);
  },

  async getUsbState(): Promise<UsbAccessoryState> {
    if (!host.available()) {
      return { attached: false, permitted: false, hostAddress: null };
    }
    return host.call<UsbAccessoryState>("usb.getState");
  },

  onUsbStateChange(listener: (state: UsbAccessoryState) => void): () => void {
    if (!host.available()) return () => undefined;
    return host.on<UsbAccessoryState>("usb.state", listener);
  },

  async scanQrCode(): Promise<string | null> {
    if (!host.available()) return null;
    const res = await host.call<{ payload?: string | null }>("camera.scanQr");
    return res?.payload ?? null;
  },

  async launchStreamWindow(params: {
    host: string;
    port: number;
    display: DisplayInfo;
    preferences: ViewerPreferences;
  }): Promise<{ sessionId: number; sourceKey: string }> {
    if (!host.available()) {
      return {
        sessionId: Date.now() % 10000,
        sourceKey: params.display.sourceId ?? `display-${params.display.index}`,
      };
    }
    return host.call<{ sessionId: number; sourceKey: string }>("stream.open", params);
  },

  async closeStreamWindow(sourceKey: string): Promise<void> {
    if (!host.available()) return;
    await host.call("stream.close", { sourceKey });
  },

  onStreamEnded(listener: (event: { sourceKey: string; reason: string }) => void): () => void {
    if (!host.available()) return () => undefined;
    return host.on<{ sourceKey: string; reason: string }>("stream.ended", listener);
  },

  async getKmStatus(): Promise<KmNativeStatus> {
    if (!host.available()) {
      return {
        available: false,
        state: "off",
        shizukuRunning: false,
        shizukuGranted: false,
        accessibilityEnabled: false,
      };
    }
    return host.call<KmNativeStatus>("km.getStatus");
  },

  async startKmSharing(hostAddr: string, options: KmOptions): Promise<KmNativeStatus> {
    return host.call<KmNativeStatus>("km.start", { host: hostAddr, ...options });
  },

  async stopKmSharing(): Promise<KmNativeStatus> {
    return host.call<KmNativeStatus>("km.stop");
  },

  async requestShizukuPermission(): Promise<void> {
    if (!host.available()) return;
    await host.call("km.requestShizuku");
  },

  async openAccessibilitySettings(): Promise<void> {
    if (!host.available()) return;
    await host.call("km.openAccessibility");
  },

  async exportDiagnostics(): Promise<{ path: string }> {
    if (!host.available()) {
      return { path: "diagnostics-unavailable" };
    }
    return host.call<{ path: string }>("diagnostics.export");
  },
};
