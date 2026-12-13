export type ThemeMode = "system" | "light" | "dark";
export type QualityPreset = "auto" | "latency" | "smooth" | "balanced" | "clarity";

export interface RecentHost {
  name: string;
  host: string;
  port: number;
  lastConnectedMs: number;
  aliases: string[];
}

export interface DiscoveredHost {
  name: string;
  host: string;
  port: number;
}

export interface DisplayInfo {
  sourceId?: string | null;
  index: number;
  name: string;
  width: number;
  height: number;
  isVirtual?: boolean;
}

export interface CatalogView {
  hostName?: string;
  displays: DisplayInfo[];
  captureBackends?: Array<{ id: string; label?: string; hint?: string }>;
  clipboardShare?: boolean;
  fileShare?: boolean;
}

export interface ActiveStream {
  sessionId: number;
  sourceKey: string;
  displayName: string;
  width: number;
  height: number;
  inputEnabled: boolean;
}

export interface UsbAccessoryState {
  attached: boolean;
  permitted: boolean;
  hostAddress?: string | null;
}

export interface KmNativeStatus {
  available: boolean;
  state: "off" | "preparing" | "armed" | "macToAndroid" | "androidToMac" | "cleanupFailed";
  shizukuRunning: boolean;
  shizukuGranted: boolean;
  accessibilityEnabled: boolean;
  reason?: string | null;
}

export interface KmOptions {
  macToAndroid: boolean;
  androidToMac: boolean;
  arrangementSide: "left" | "right";
}

export interface ViewerPreferences {
  quality: QualityPreset;
  showFps: boolean;
  audioEnabled: boolean;
  cursorOverlay: boolean;
  clipboardSync: boolean;
  closeStreamOnBack: boolean;
}

export type ViewerRoute =
  | { name: "home" }
  | { name: "host" }
  | { name: "pairing"; endpoint?: string }
  | { name: "catalog"; host: string; port: number; hostName: string }
  | {
      name: "stream";
      host: string;
      controlPort: number;
      sessionId: number;
      instanceId: string;
      mediaPort: number;
      sourceId: string | null;
      sourceIndex: number;
      captureBackend: string | null;
      displayName: string;
      width: number;
      height: number;
      fps: number;
    }
  | { name: "input-sharing" }
  | { name: "help" };
