import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";

export type Computer = { name: string; host: string; port: number; aliases?: string[] };
export type Display = { sourceId: string | null; index: number; name: string; width: number; height: number };
export type Dock = "top" | "bottom";
export type Scale = "fit" | "native";
export type State = "connecting" | "viewOnly" | "pendingControl" | "controlling" | "ended" | "failed";
export type Format = { width: number; height: number; fps: number };
export type Stream = {
  state: State;
  reason?: string;
  recovery?: string;
  diagnostic?: string;
  decoder?: string;
} & Partial<Format>;
export type Stats = {
  fps: number;
  rttMs: number | null;
  aus: number;
  gaps: number;
  decodeMs: number;
  uploadMs: number;
  inputDrops: number;
  decoder: string;
  width: number;
  height: number;
  streamFps: number;
};
export type Preferences = {
  dock: Dock;
  collapsed: boolean;
  scaleMode: Scale;
  maxFps: number;
  diagnostics: boolean;
  fullscreen: boolean;
  alwaysOnTop: boolean;
};
export type WindowState = Preferences & {
  computer: Computer | null;
  display: Display | null;
  stream: Stream | null;
  stats?: Stats;
  overrides?: { diagnostics: boolean; scale: boolean };
};
export type Pair = {
  state: "pending" | "paired" | "rejected" | "failed";
  computer?: Computer;
  message?: string;
};
export type ViewerEvent =
  | ({ kind: "stream" } & Stream)
  | ({ kind: "stats" } & Stats)
  | ({ kind: "reconfigured" } & Format)
  | { kind: "settings"; lang: SupportedLanguage; view?: { diagnostics: boolean; scale: Scale } }
  | { kind: "capture"; active: boolean; click?: boolean }
  | { kind: "control"; state: "failed"; action: "release"; message: string }
  | { kind: "diagnostic"; message: string }
  | ({ kind: "pair" } & Pair);
export type Api = <T = null>(command: string, args?: Record<string, unknown>) => Promise<T>;
export type Copy = TranslationSchema["desktopViewer"];
export const defaults: WindowState = {
  dock: "bottom",
  collapsed: false,
  scaleMode: "fit",
  maxFps: 60,
  diagnostics: false,
  fullscreen: false,
  alwaysOnTop: false,
  computer: null,
  display: null,
  stream: null,
};

export function hasPicture(state: State) {
  return state === "viewOnly" || state === "pendingControl" || state === "controlling";
}

export function problem(reason: string | undefined, t: Copy, decoder?: string) {
  if (!reason) return "";
  if (reason === "HostForced" || reason === "HostStopped") return t.forced;
  if (reason === "HealthCheck") return t.health;
  if (reason === "stopped") return t.stopped;
  if (/unauthorized/i.test(reason)) return t.unauthorized;
  if (/invalid pairing QR payload/i.test(reason)) return t.invalidLink;
  if (/pairing failed|errPairingCodeInvalid|wrong code|incorrect code/i.test(reason)) return t.wrongCode;
  if (/hevc/i.test(reason)) return decoder?.includes("OpenH264") ? t.h264 : t.hevc;
  return reason;
}

export class Observable<T> {
  private readonly listeners = new Set<() => void>();
  constructor(protected value: T) {}
  readonly snapshot = () => this.value;
  readonly subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };
  protected update(patch: Partial<T>) {
    this.value = { ...this.value, ...patch };
    for (const listener of this.listeners) listener();
  }
}
