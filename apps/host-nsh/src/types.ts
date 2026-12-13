export type HostPlatform = "macos" | "windows" | "linux";
export type ThemeMode = "system" | "light" | "dark";

export interface SessionRow {
  deviceName?: string;
  session: number;
  sourceIndex: number;
  sourceName: string;
  viewerAddr: string;
  state: string;
  fps: number;
  kbps: number;
  fpsTarget?: number;
  inputEnabled: boolean;
  inputRateHz: number;
  dropped?: number;
  networkDropped?: number;
  receiverRttMs?: number | null;
  encoderMode?: string;
  encoderHardwareAccelerated?: boolean | null;
  mediaTransport?: string;
  qualityOverride?: number | null;
  error?: string | null;
}

export interface InputRequestRow {
  session: number;
  device: string | null;
  ageMs: number;
}

export interface HostSourceView {
  id: string;
  index: number;
  name: string;
  width: number;
  height: number;
  isVirtual?: boolean;
}

export interface PendingPairingView {
  id: string;
  deviceName: string;
  remoteAddr: string;
  expiresInSecs: number;
}

export interface PairedDeviceView {
  deviceId: string;
  deviceName: string;
  pairedAtMs: number;
  lastSeenMs?: number | null;
  grantedSources?: string[];
  inputDenied?: boolean;
}

export interface PairingOfferView {
  id: string;
  code: string;
  qrPayload: string;
  expiresInSecs: number;
}

export interface VirtualDisplayStatus {
  supported: boolean;
  active: boolean;
  width?: number;
  height?: number;
  position?: string;
  reason?: string | null;
}

export interface ShareQueueEntry {
  id: string;
  name: string;
  sizeBytes: number;
}

export interface KmConsentState {
  macToAndroid: boolean;
  androidToMac: boolean;
}

export interface DesktopComputer {
  name: string;
  host: string;
  port: number;
  aliases?: string[];
}

export interface RemoteDisplay {
  sourceId?: string | null;
  index: number;
  name: string;
  width: number;
  height: number;
}

export interface QrMatrixData {
  size: number;
  modules: boolean[];
}
