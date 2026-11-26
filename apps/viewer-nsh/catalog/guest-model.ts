import { signal, type Accessor } from "nsh";
import type { DisplayInfo } from "./model";

export type GuestPhase =
  | { kind: "boot" }
  | { kind: "code" }
  | { kind: "pairing" }
  | { kind: "pending" }
  | { kind: "connecting" }
  | { kind: "ready" }
  | { kind: "failed"; message: string };

export type GuestPairOutcome =
  | { status: "token"; token: string; hostKey: string | null }
  | { status: "pending" };

export class GuestPairRejected extends Error {
  constructor() {
    super("pairing rejected");
  }
}

export class GuestUnauthorized extends Error {
  constructor() {
    super("unauthorized");
  }
}

export class GuestHostKeyMismatch extends Error {
  constructor() {
    super("host key mismatch");
  }
}

export class GuestTransport extends Error {
  constructor(message: string) {
    super(message);
  }
}

export function mapGuestFailure(cause: unknown): Error {
  if (cause instanceof Error && cause.message.includes("pinned key")) return new GuestHostKeyMismatch();
  if (cause instanceof Error && cause.message === "unauthorized") return new GuestUnauthorized();
  if (cause instanceof Error && /pairing (rejected|failed)/.test(cause.message)) return new GuestPairRejected();
  return new GuestTransport(cause instanceof Error ? cause.message : "connection failed");
}

export interface GuestConnector {
  pair(code: string, deviceId: string, deviceName: string, pinnedHostKey: string | null): Promise<GuestPairOutcome>;
  catalog(token: string, pinnedHostKey: string | null): Promise<DisplayInfo[]>;
}

export interface GuestStore {
  read(key: string): Promise<string | null>;
  write(key: string, value: string): Promise<void>;
}

const TOKEN_KEY = "leftcar.token";
const HOST_KEY_KEY = "leftcar.hostKey";
const DEVICE_ID_KEY = "leftcar.deviceId";
const DEFAULT_POLL_MS = 1500;

export interface GuestModel {
  phase: Accessor<GuestPhase>;
  displays: Accessor<DisplayInfo[]>;
  code: Accessor<string>;
  notice: Accessor<string | null>;
  busy: Accessor<boolean>;
  setCode(code: string): void;
  submit(): void;
  retry(): void;
  refresh(): void;
}

export function createGuestModel(
  deviceLabel: () => string,
  failureText: (cause: unknown) => string,
  hostKeyResetText: () => string,
  deps: { connector: GuestConnector; store: GuestStore; pollMs?: number },
): GuestModel {
  const pollMs = deps.pollMs ?? DEFAULT_POLL_MS;
  const phase = signal<GuestPhase>({ kind: "boot" });
  const displays = signal<DisplayInfo[]>([]);
  const code = signal("");
  const notice = signal<string | null>(null);
  const busy = signal(false);
  let generation = 0;
  let pinnedKey: string | null = null;
  let activeToken: string | null = null;

  const safeRead = (key: string) => deps.store.read(key).catch(() => null);
  const safeWrite = (key: string, value: string) => deps.store.write(key, value).catch(() => undefined);

  async function deviceId(): Promise<string> {
    const existing = await safeRead(DEVICE_ID_KEY);
    if (existing !== null && existing !== "") return existing;
    const made = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
    await safeWrite(DEVICE_ID_KEY, made);
    return made;
  }

  async function boot(run: number): Promise<void> {
    const [token, hostKey] = await Promise.all([safeRead(TOKEN_KEY), safeRead(HOST_KEY_KEY)]);
    if (run !== generation) return;
    pinnedKey = hostKey !== "" ? hostKey : null;
    if (token !== null && token !== "") return connect(run, token);
    phase.set({ kind: "code" });
  }

  async function resetAfterHostKeyChange(run: number): Promise<void> {
    activeToken = null;
    pinnedKey = null;
    await Promise.all([safeWrite(TOKEN_KEY, ""), safeWrite(HOST_KEY_KEY, "")]);
    if (run !== generation) return;
    notice.set(hostKeyResetText());
    phase.set({ kind: "code" });
  }

  async function connect(run: number, token: string): Promise<void> {
    phase.set({ kind: "connecting" });
    try {
      const list = await deps.connector.catalog(token, pinnedKey);
      if (run !== generation) return;
      activeToken = token;
      displays.set(list);
      phase.set({ kind: "ready" });
    } catch (cause) {
      if (run !== generation) return;
      activeToken = null;
      if (cause instanceof GuestUnauthorized) {
        await safeWrite(TOKEN_KEY, "");
        if (run === generation) phase.set({ kind: "code" });
        return;
      }
      if (cause instanceof GuestHostKeyMismatch) {
        await resetAfterHostKeyChange(run);
        return;
      }
      phase.set({ kind: "failed", message: failureText(cause) });
    }
  }

  async function refresh(run: number, token: string): Promise<void> {
    try {
      const list = await deps.connector.catalog(token, pinnedKey);
      if (run !== generation) return;
      displays.set(list);
    } catch (cause) {
      if (run !== generation) return;
      activeToken = null;
      if (cause instanceof GuestUnauthorized) {
        await safeWrite(TOKEN_KEY, "");
        if (run === generation) phase.set({ kind: "code" });
        return;
      }
      if (cause instanceof GuestHostKeyMismatch) {
        await resetAfterHostKeyChange(run);
        return;
      }
      phase.set({ kind: "failed", message: failureText(cause) });
    }
  }

  async function pair(run: number, attempt: string): Promise<void> {
    phase.set({ kind: "pairing" });
    try {
      const outcome = await deps.connector.pair(attempt, await deviceId(), deviceLabel(), pinnedKey);
      if (run !== generation) return;
      if (outcome.status === "pending") {
        phase.set({ kind: "pending" });
        setTimeout(() => {
          if (run === generation) void pair(run, attempt);
        }, pollMs);
        return;
      }
      await safeWrite(TOKEN_KEY, outcome.token);
      if (outcome.hostKey !== null) {
        pinnedKey = outcome.hostKey;
        await safeWrite(HOST_KEY_KEY, outcome.hostKey);
      }
      return connect(run, outcome.token);
    } catch (cause) {
      if (run !== generation) return;
      if (cause instanceof GuestPairRejected) {
        notice.set(failureText(cause));
        phase.set({ kind: "code" });
        return;
      }
      if (cause instanceof GuestHostKeyMismatch) {
        await resetAfterHostKeyChange(run);
        return;
      }
      phase.set({ kind: "failed", message: failureText(cause) });
    }
  }

  void boot(++generation);

  return {
    phase,
    displays,
    code,
    notice,
    busy,
    setCode: (next) => code.set(next),
    submit: () => {
      const attempt = code().replace(/\D/g, "");
      if (attempt.length !== 6) return;
      notice.set(null);
      void pair(++generation, attempt);
    },
    retry: () => {
      notice.set(null);
      void boot(++generation);
    },
    refresh: () => {
      const token = activeToken;
      if (phase().kind !== "ready" || token === null || busy()) return;
      const run = ++generation;
      busy.set(true);
      refresh(run, token).finally(() => {
        if (run === generation) busy.set(false);
      });
    },
  };
}
