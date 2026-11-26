import { connect } from "net";
import { connect as connectWebSocket } from "websocket";
import {
  base64UrlToBytes,
  bytesToBase64Url,
  clientFinish,
  createClientHello,
  encodeClientHello,
  parseSealedLine,
  parseServerHello,
  sealedLine,
  StreamSealer,
} from "./secure-channel";

export type ControlErrorKind = "transport" | "unauthorized" | "capacity";

export class ControlError extends Error {
  constructor(message: string, readonly kind: ControlErrorKind) {
    super(message);
  }
}

export interface ControlSession {
  readonly hostKey: string;
  request<T>(command: string, args: Record<string, unknown>, timeoutMs: number): Promise<T>;
  close(): void;
}

const DEFAULT_PORT = 7777;
const HANDSHAKE_LINE_LIMIT = 16 * 1024;
const CONTROL_LINE_LIMIT = 12 * 1024 * 1024;

export function isRelayAddress(address: string): boolean {
  return /^wss?:\/\//.test(address);
}

interface Transport {
  read(): Promise<Uint8Array | string | null>;
  write(line: string): Promise<void>;
  close(): void;
}

// WSS 전송은 릴레이 제어 프렌드(ready/error)를 여기서 소진하고, 이후 바이너리
// 프레임을 TCP 청크와 같은 모양으로 넘겨준다 — 봉인 라인의 줄 버퍼링은
// 전송 계층을 모르고 그대로 재사용된다.
async function openTransport(address: string, encoder: TextEncoder): Promise<Transport> {
  if (!isRelayAddress(address)) {
    const { host, port } = splitAddress(address);
    const socket = await connect({ host, port });
    return {
      read: () => socket.read(),
      write: (line) => socket.write(line),
      close: () => socket.close(),
    };
  }
  const socket = await connectWebSocket(address);
  const prelude = await socket.read();
  if (typeof prelude !== "string") {
    throw new ControlError("relay connection failed", "transport");
  }
  const message: { type?: unknown; code?: unknown } = (() => {
    try {
      return JSON.parse(prelude) as { type?: unknown; code?: unknown };
    } catch {
      return { type: "malformed" };
    }
  })();
  if (message.type !== "ready") {
    throw new ControlError(message.code === "host_offline" ? "host is not connected to the relay" : "relay connection failed", "transport");
  }
  return {
    read: async () => {
      const chunk = await socket.read();
      if (typeof chunk === "string") throw new ControlError("unexpected relay control frame", "transport");
      return chunk;
    },
    write: (line) => socket.write(encoder.encode(line)),
    close: () => socket.close(),
  };
}

function splitAddress(address: string): { host: string; port: number } {
  const separator = address.lastIndexOf(":");
  if (separator < 0) return { host: address, port: DEFAULT_PORT };
  const host = address.slice(0, separator);
  const port = Number(address.slice(separator + 1));
  if (host === "" || !Number.isInteger(port) || port <= 0 || port > 65535) {
    throw new ControlError(`invalid host address: ${address}`, "transport");
  }
  return { host, port };
}

export function requestEnvelope(command: string, args: Record<string, unknown>, token: string | null): string {
  return JSON.stringify(token === null ? { command, args } : { command, args, token });
}

export function parseResponseLine(plaintext: string): { ok: true; result: unknown } | { ok: false; error: string } {
  let parsed: unknown;
  try {
    parsed = JSON.parse(plaintext);
  } catch {
    throw new ControlError("malformed control response", "transport");
  }
  if (typeof parsed !== "object" || parsed === null || typeof (parsed as { ok?: unknown }).ok !== "boolean") {
    throw new ControlError("malformed control response", "transport");
  }
  const answer = parsed as { ok: boolean; result?: unknown; error?: unknown };
  if (answer.ok) return { ok: true, result: answer.result };
  const error = typeof answer.error === "string" ? answer.error : "request failed";
  return { ok: false, error };
}

export function errorKind(error: string): ControlErrorKind {
  return error === "unauthorized" ? "unauthorized" : "transport";
}

export async function openControlSession(
  address: string,
  token: string | null,
  pinnedHostKey: string | null,
): Promise<ControlSession> {
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  let socket: Transport;
  try {
    socket = await openTransport(address, encoder);
  } catch (cause) {
    throw new ControlError(cause instanceof Error ? cause.message : "cannot reach the host", "transport");
  }

  let closed = false;
  let buffer = "";
  const pending: { command: string; args: Record<string, unknown>; resolve: (value: unknown) => void; reject: (cause: unknown) => void; timer: ReturnType<typeof setTimeout> }[] = [];

  const failAll = (cause: unknown) => {
    if (closed) return;
    closed = true;
    for (const entry of pending) {
      clearTimeout(entry.timer);
      entry.reject(cause instanceof ControlError ? cause : new ControlError(cause instanceof Error ? cause.message : "control connection failed", "transport"));
    }
    pending.length = 0;
    try {
      socket.close();
    } catch {
      void 0;
    }
  };

  async function readLine(limit: number): Promise<string> {
    for (;;) {
      const newline = buffer.indexOf("\n");
      if (newline >= 0) {
        const line = buffer.slice(0, newline);
        buffer = buffer.slice(newline + 1);
        return line;
      }
      if (buffer.length > limit) throw new ControlError("control response exceeds line limit", "capacity");
      const chunk = await socket.read();
      if (!chunk) throw new ControlError("control connection closed", "transport");
      buffer += typeof chunk === "string" ? chunk : decoder.decode(chunk);
    }
  }

  let seal: (plaintext: string) => string;
  let open: (line: string) => string;
  try {
    const { hello, secret } = createClientHello();
    await socket.write(`${encodeClientHello(hello)}\n`);
    const serverHello = parseServerHello(await readLine(HANDSHAKE_LINE_LIMIT));
    const pinned = pinnedHostKey === null ? null : base64UrlToBytes(pinnedHostKey);
    const handshake = clientFinish(secret, hello, serverHello, pinned);
    secret.fill(0);
    const transmit = new StreamSealer(handshake.keys.c2s);
    const receive = new StreamSealer(handshake.keys.s2c);
    seal = (plaintext) => sealedLine(transmit.seal(encoder.encode(plaintext)));
    open = (line) => {
      const frame = parseSealedLine(line);
      if (frame === null) throw new ControlError("expected a sealed control frame", "transport");
      return decoder.decode(receive.open(frame));
    };
    const hostKey = bytesToBase64Url(handshake.spk);
    const confirm = seal(`${JSON.stringify({ hello: "ok", nc: bytesToBase64Url(hello.nc) })}\n`);
    await socket.write(`${confirm}\n`);
    return makeSession(hostKey);
  } catch (cause) {
    failAll(cause);
    throw cause instanceof ControlError ? cause : new ControlError(cause instanceof Error ? cause.message : "control handshake failed", "transport");
  }

  function makeSession(hostKey: string): ControlSession {
    let pumping = false;
    async function pump(): Promise<void> {
      if (pumping) return;
      pumping = true;
      try {
        while (!closed && pending.length > 0) {
          const head = pending[0];
          await socket.write(`${seal(`${requestEnvelope(head.command, head.args, token)}\n`)}\n`);
          const answer = parseResponseLine(open(await readLine(CONTROL_LINE_LIMIT)));
          pending.shift();
          clearTimeout(head.timer);
          if (answer.ok) head.resolve(answer.result);
          else head.reject(new ControlError(answer.error, errorKind(answer.error)));
        }
      } catch (cause) {
        failAll(cause);
      } finally {
        pumping = false;
      }
    }
    return {
      hostKey,
      request: <T>(command: string, args: Record<string, unknown>, timeoutMs: number) =>
        new Promise<T>((resolve, reject) => {
          if (closed) {
            reject(new ControlError("control connection closed", "transport"));
            return;
          }
          const entry = { command, args, resolve: resolve as (value: unknown) => void, reject, timer: null as unknown as ReturnType<typeof setTimeout> };
          entry.timer = setTimeout(() => {
            failAll(new ControlError(`control request timed out: ${command}`, "transport"));
          }, timeoutMs);
          pending.push(entry);
          void pump();
        }),
      close: () => failAll(new ControlError("control connection closed", "transport")),
    };
  }
}

export interface PairAnswer {
  token: string;
  hostKey: string;
}

export async function pairByCode(
  address: string,
  code: string,
  deviceId: string,
  deviceName: string,
  pinnedHostKey: string | null,
): Promise<{ status: "token"; answer: PairAnswer } | { status: "pending" }> {
  const session = await openControlSession(address, null, pinnedHostKey);
  try {
    const result = await session.request<{ token?: unknown; status?: unknown }>("pair", { code, deviceId, deviceName }, 20_000);
    if (typeof result.token === "string") return { status: "token", answer: { token: result.token, hostKey: session.hostKey } };
    if (result.status === "pending") return { status: "pending" };
    throw new ControlError("pairing failed", "transport");
  } finally {
    session.close();
  }
}

export async function fetchCatalogRaw(address: string, token: string, pinnedHostKey: string | null): Promise<unknown> {
  const session = await openControlSession(address, token, pinnedHostKey);
  try {
    return await session.request<unknown>("getCatalog", {}, 15_000);
  } finally {
    session.close();
  }
}
