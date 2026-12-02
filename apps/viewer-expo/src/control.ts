import TcpSocket from "react-native-tcp-socket";
import { ControlRequestError } from "./control-error";
import type { AdaptiveQualityState } from "./adaptive-resolution";
import {
  StreamSealer,
  COUNTER_LEN,
  TAG_LEN,
  base64UrlToBytes,
  bytesToBase64Url,
  clientFinish,
  createClientHello,
  encodeClientHello,
  parseSealedLine,
  parseServerHello,
  sealedLine,
  type ClientHello,
} from "./secure-channel";
import type { EncoderExperimentId } from "./encoder-experiment";
import { currentTranslation } from "./language-store";
import { LocalizedError } from "./localized-error";
import { DEFAULT_CONTROL_PORT } from "./defaults";
import { isRelayAddress } from "./relay-address";

// Bound retained response text even when a peer never sends a newline. The
// command budget accommodates the Host's sealed 8 MiB clipboard envelope.
export const HANDSHAKE_LINE_LIMIT = 16 * 1024;
export const CONTROL_LINE_LIMIT = 12 * 1024 * 1024;
export const MAX_PENDING_REQUESTS = 32;
export const MAX_PENDING_REQUEST_BYTES = 16 * 1024 * 1024;

/** 명령별 요청 타임아웃: 스트림 시작은 첫 프레임 대기까지, 카탈로그는
 * 나열 조회까지의 실측 여유를 담는다. 나머지는 짧은 기본값을 쓴다.
 * 파일 청크 1개는 최대 1 MiB(base64 ≈ 1.4 MB)라 느린 링크 대비 여유를 둔다.
 * 클립보드는 256 KiB 텍스트 왕복이 있어 기본 5초보다 여유를 둔다 — 실패 시
 * 공용 제어 소켓이 파괴되므로 타임아웃이 오탐이면 안 된다. */
const REQUEST_TIMEOUT_MS: Record<string, number> = {
  startStream: 25_000,
  createVirtualDisplay: 30_000,
  removeVirtualDisplay: 20_000,
  resizeVirtualDisplay: 60_000,
  arrangeVirtualDisplay: 10_000,
  getCatalog: 15_000,
  setClipboard: 15_000,
  getClipboard: 15_000,
  sendFileBegin: 15_000,
  sendFileChunk: 30_000,
  sendFileEnd: 15_000,
  sendFileCancel: 10_000,
  listShareQueue: 15_000,
  fetchFileBegin: 15_000,
  fetchFileChunk: 30_000,
  fetchFileEnd: 15_000,
  fetchFileCancel: 10_000,
};
const DEFAULT_REQUEST_TIMEOUT_MS = 5_000;

/**
 * Control-plane client (design §제어평면): viewer pulls from the host's
 * TCP JSON server. Newline-delimited {"command","args"} / {"ok",...}.
 */

export interface DisplayInfo {
  sourceId?: string;
  index: number;
  name: string;
  width: number;
  height: number;
}

export interface CatalogView {
  platform: "macos" | "windows" | "linux" | string;
  captureBackends: CaptureBackendInfo[];
  mediaHost?: string | null;
  publicMediaEndpoint?: string | null;
  /**
   * 호스트의 테일넷 자기 주소(100.64/10). 테일넷 인터페이스가 살아 있을 때만
   * 온다 — 뷰어는 이를 같은 호스트 엔트리의 별칭으로 저장해 LAN 밖에서도
   * 접속할 수 있게 한다. 구버전 호스트는 필드를 생략한다.
   */
  tailscaleHost?: string | null;
  displays: DisplayInfo[];
  encoderExperiments?: unknown;
  udpStabilityCapabilities?: unknown;
  /**
   * Host accepts an optional `encoderExperiment` on reconfigureStream and
   * reports the actually accepted mode in the response. Older hosts omit this
   * flag; viewers must never send a mode transition without it.
   */
  reconfigureEncoderExperiment?: boolean;
  /**
   * Host accepts an optional `sourceIndex` on reconfigureStream to move the
   * live session to another display (cheap display switch). Older hosts omit
   * this flag; viewers must keep using stop+start to change sources.
   */
  reconfigureSource?: boolean;
  /**
   * 이 기기가 마지막으로 보고한 스트림 창 크기(px). 다음 창을 같은 크기로
   * 여는 데 쓰인다(XR 창 크기 유지). 구버전 호스트는 필드를 생략한다.
   */
  windowSize?: { widthPx: number; heightPx: number } | null;
  /**
   * 이 기기의 상시 원격 입력 허용 여부(기본 허용 — 호스트가 명시적으로 차단한
   * 경우에만 false). 설정의 권한 상태 표시에 쓰인다. 구버전 호스트·미인증
   * 호출에서는 필드가 없다.
   */
  inputAllowed?: boolean | null;
  /**
   * 방금 제거 요청된 확장 화면의 sourceId(시스템 반영 최대 ~30s). 카탈로그에
   * 디스플레이가 여전히 남아 있으면 "제거 중" 상태로 표시한다.
   */
  virtualDisplayPendingRemoval?: string | null;
  virtualDisplayControl?: boolean;
  virtualDisplaySourceId?: string | null;
};

export type ExtendedDisplayMode = { width: number; height: number; scale: number };
export type ExtendedDisplayPosition = "left" | "right" | "above" | "below";
export interface ExtendedDisplayStatus {
  supported: boolean;
  removalPending: boolean;
  suggested?: (ExtendedDisplayMode & { source?: "viewerMetrics" | "fallback" | "pendingResize" }) | null;
  live?: {
    sourceId?: string | null;
    logicalWidth: number; logicalHeight: number; scale: number;
    backingWidth: number; backingHeight: number;
  } | null;
}

export interface CaptureBackendInfo {
  id: string;
  label: string;
  hint: string;
}

export function preferredCaptureBackend(
  catalog: Pick<CatalogView, "captureBackends"> | null | undefined,
  current?: string,
): string {
  const available = catalog?.captureBackends ?? [];
  if (current && available.some((backend) => backend.id === current)) return current;
  return available[0]?.id ?? "screenCaptureKit";
}

export interface SessionView {
  deviceName?: string;
  session: number;
  sourceIndex: number;
  sourceName: string;
  viewerAddr: string;
  width?: number;
  height?: number;
  state: string;
  fps: number;
  kbps: number;
  fpsTarget: number;
  qualityState?: AdaptiveQualityState;
  udpStability?: unknown;
  captureFps?: number;
  encodeSubmitFps?: number;
  encodeOutputFps?: number;
  renderedFps?: number | null;
  /** Non-null only while the accepted encoder experiment is splitVertical. */
  splitDirection?: string | null;
  /** Raw split-decoder receiver output fps (0 while frozen; Host maps the aggregate 0 to null). */
  leftRenderedFps?: number;
  rightRenderedFps?: number;
  joinedRenderedFps?: number;
  captureCallbacks?: number;
  encodeOutputCallbacks?: number;
  encodeSubmitFailures?: number;
  encodeInFlight?: number;
  dropped: number;
  networkDropped?: number;
  networkQueueDropped?: number;
  udpSendFailures?: number;
  udpSendRetries?: number;
  recoveryKeyframes?: number;
  recoveryRequestsSuppressed?: number;
  captureQueueDropped?: number;
  captureToEncodeUs: number;
  maxCaptureToEncodeUs: number;
  captureQueueWaitUs?: number;
  maxCaptureQueueWaitUs?: number;
  encodeOutputUs?: number;
  maxEncodeOutputUs?: number;
  sendBlockUs: number;
  maxSendBlockUs: number;
  sendPaceUs?: number;
  maxSendPaceUs?: number;
  pendingFrame: number;
  pendingFrameBytes?: number;
  pendingFrameOldestAgeUs?: number;
  /** Oldest age in the split encoded queue (macOS split pipeline). */
  splitEncodedQueueOldestUs?: number;
  /** Oldest age in the split capture queue (pending capture age). */
  splitCaptureQueueOldestUs?: number;
  frames: number;
  bytes: number;
  captureBackend: "screenCaptureKit" | "cgDisplayStream" | "windowsGraphicsCapture" | string;
  mediaTransport: "udp" | string;
  firstCaptureMs: number;
  firstEncodeMs: number;
  firstSendMs: number;
  currentBitrate: number;
  captureIntervalP95Us: number;
  captureToEncodeP95Us: number;
  captureQueueWaitP95Us: number;
  encodeOutputP95Us: number;
  encodeOutputIntervalP95Us?: number;
  sendBlockP95Us: number;
  sendPaceP95Us?: number;
  error?: string | null;
  receiverFrameGaps?: number;
  receiverInputDrops?: number;
  receiverIncompleteAus?: number;
  receiverStaleFrames?: number;
  receiverStaleInputDrops?: number | null;
  receiverOutputBurstDiscards?: number;
  receiverRttMs?: number | null;
  receiverWireMs?: number | null;
  receiverFeedbackAgeMs?: number | null;
  bitrateFloorCollapseCount?: number;
  bitrateFloorCollapseLastReason?: string;
  udpStabilityProfile?: string;
  udpBurstDatagrams?: number;
  udpPacingRateMultiplier?: number;
  udpFecParityShards?: number;
  udpAdaptivePacing?: boolean;
  udpBurstReason?: string;
  receiverMediaDatagrams?: number;
  receiverDataDatagrams?: number;
  receiverParityDatagrams?: number;
  receiverFecRestoredFragments?: number;
  receiverUnrecoverableFecGroups?: number;
  receiverMaxMissingDataFragments?: number;
  receiverOneFrameGapEvents?: number;
  receiverMultiFrameGapEvents?: number;
  receiverPairedIdrEpisodes?: number;
  receiverSuppressedRecoveryRequests?: number;
  receiverFecDecodeFailures?: number;
  /** Split recovery episodes where both tiles resumed from the same IDR generation. */
  receiverPairedIdrResumes?: number;
  /** Split clock-corrected send->decoder age in ms; null until clock sync converges. */
  receiverSplitWireMs?: number | null;
  /** Split clock-corrected capture->decoder age in ms; null until clock sync converges. */
  receiverSplitCaptureAgeMs?: number | null;
  /** Viewer-measured reliable-input send->ack RTT (EWMA, ms); null until the first ack. */
  receiverInputRttMs?: number | null;
}

export interface StatusView {
  sessions: SessionView[];
}

export interface ReconfigureStreamOutput {
  session: number;
  width: number;
  height: number;
  fps: number;
  qualityState: AdaptiveQualityState;
  /** The mode actually accepted by the Host (capability-backed hosts). */
  encoderExperiment?: EncoderExperimentId;
  /**
   * Echo of the capture source the replacement stream runs on. Present only
   * when the request carried a `sourceIndex` (capability-backed hosts).
   */
  sourceIndex?: number;
  /** Host-side display name of the switched source; only present with a source echo. */
  sourceName?: string;
}

export interface ControlClient {
  /** Numeric peer from the connected socket, including MagicDNS resolution. */
  readonly remoteAddress?: string;
  readonly localAddress?: string;
  request<T>(command: string, args?: unknown, onWritten?: () => void): Promise<T>;
  close(): void;
  /** 서버가 서명으로 증명한 호스트 공개키(b64url). 평문(루프백) 모드면 없다. */
  readonly hostKey?: string | null;
  /** 소켓이 닫히면(오류·상대 종료·close() 모두) 발화한다. 연결 상태를
   * 진실로 유지하기 위한 통지 — 호출 후 이 클라이언트의 요청은 전부 실패다. */
  whenClosed(listener: () => void): void;
}

export { ControlRequestError, type ControlErrorKind } from "./control-error";

export function formatErrorMessage(err: unknown): string {
  const t = currentTranslation().viewer;
  if (err instanceof LocalizedError) return err.format();
  if (!err) return t.errGeneric;
  let message = "";
  if (err instanceof Error && err.message) message = err.message;
  if (!message && typeof err === "string") message = err;
  if (typeof err === "object") {
    const o = err as Record<string, unknown>;
    if (!message && typeof o.message === "string" && o.message) message = o.message;
    if (!message && typeof o.error === "string" && o.error) message = o.error;
    if (!message && typeof o.err === "string" && o.err) message = o.err;
    if (!message && typeof o.code === "string" && o.code) message = o.code;
  }
  if (!message) message = String(err);

  const normalized = message.toLowerCase();
  if (normalized.includes("unauthorized")) {
    return t.errUnauthorized;
  }
  if (normalized.includes("pinned key")) {
    return t.errHostKeyMismatch;
  }
  if (normalized.includes("pairing failed")) {
    return t.errPairingRejected;
  }
  if (normalized.includes("pairing rejected")) {
    return t.errPairingDeclined;
  }
  if (normalized.includes("offer not found")) {
    return t.errCodeExpired;
  }
  if (
    normalized.includes("screen-recording permission") ||
    normalized.includes("screen recording permission") ||
    message.includes("화면 공유 권한")
  ) {
    return t.errHostScreenPermission;
  }
  if (normalized.includes("timeout")) {
    return t.errHostTimeout;
  }
  if (
    normalized.includes("connection closed") ||
    normalized.includes("connection error") ||
    normalized.includes("econn")
  ) {
    return t.errConnectFailed;
  }
  // 이 코드베이스의 안내 문구는 한국어로 작성되므로 한글이 섞인 메시지는
  // 이미 큐레이된 것이다. 매핑되지 않은 영어 원문은 개발자 진단용 콘솔로만
  // 남기고, UI는 친절한 안내문 하나만 보여 준다.
  if (/[가-힣]/.test(message)) {
    return message;
  }
  console.warn("[leftcar] unmapped control error:", message);
  return t.errGeneric;
}

export function isControlTransportError(error: unknown): boolean {
  return error instanceof ControlRequestError && error.kind === "transport";
}

/** The host rejected our token (or we never paired) — pairing is required. */
export function isUnauthorizedError(error: unknown): boolean {
  return error instanceof ControlRequestError && error.kind === "unauthorized";
}

/** 루프백 제어 경로(USB 네이티브 프록시, 진단 도구)는 평문 JSON을 유지한다. */
export function isLoopbackHost(host: string): boolean {
  const normalized = host.trim().toLowerCase();
  return normalized === "127.0.0.1" || normalized === "::1" || normalized === "localhost";
}

/**
 * Supplies the pairing token injected into every request envelope. Polled
 * per-request so a freshly completed pairing is picked up without a reconnect.
 */
export type TokenProvider = () => Promise<string | null>;

export interface ConnectOptions {
  /**
   * QR(v2)에서 핀한 호스트 Ed25519 공개키(b64url 32B). ServerHello의 서명
   * 키가 이것과 다르면 중간자로 간주하고 연결을 끊는다. 없으면 TOFU —
   * 검증된 키를 onHostKey로 되돌려 호출자가 핀하게 한다.
   */
  pinnedHostKey?: string | null;
  /** 핸드셰이크로 증명된 호스트 공개키(b64url). TOFU 핀 저장용. */
  onHostKey?: (hostKey: string) => void;
}

export function connect(
  host: string,
  port = DEFAULT_CONTROL_PORT,
  timeoutMs = 5000,
  tokenProvider?: TokenProvider,
  options?: ConnectOptions,
): Promise<ControlClient> {
  return connectVia(
    (handlers) => {
      const socket = TcpSocket.createConnection({ host, port }, handlers.onConnect);
      return {
        write: (data, _encoding, cb) => socket.write(data, "utf8", cb),
        destroy: () => socket.destroy(),
        on: (event, listener) => {
          socket.on(event, listener as never);
        },
        get localAddress() {
          return socket.localAddress;
        },
        get remoteAddress() {
          return socket.remoteAddress;
        },
      };
    },
    {
      label: `${host}:${port}`,
      secure: !isLoopbackHost(host),
      timeoutMs,
      tokenProvider,
      options,
    },
  );
}

/**
 * 릴레이 제어 전송: 뷰어는 워커의 /v1/relay/<hostId> 웹소켓을 열고, 첫 텍스트
 * 프레임(ready/error)을 소진한 뒤 도착하는 바이너리 프레임을 TCP 청크처럼
 * 올려준다. 봉인 라인의 줄 버퍼링은 전송 계층을 모르고 그대로 재사용된다.
 */
function openRelaySocket(address: string): SocketOpener {
  return (handlers) => {
    const textEncoder = new TextEncoder();
    let preludePending = true;
    const dataListeners: Array<(chunk: string | Uint8Array) => void> = [];
    const errorListeners: Array<(error: unknown) => void> = [];
    const closeListeners: Array<() => void> = [];
    const emitError = (error: unknown) => {
      for (const listener of [...errorListeners]) listener(error);
    };
    const ws = new WebSocket(address.trim());
    ws.binaryType = "arraybuffer";
    ws.onmessage = (event: WebSocketMessageEvent) => {
      const payload = event.data;
      if (typeof payload === "string") {
        if (!preludePending) {
          emitError(new ControlRequestError("unexpected relay control frame", "transport"));
          return;
        }
        preludePending = false;
        let type = "malformed";
        let code: unknown = undefined;
        try {
          const parsed = JSON.parse(payload) as { type?: unknown; code?: unknown };
          if (typeof parsed.type === "string") type = parsed.type;
          code = parsed.code;
        } catch {
          // 형식이 아니면 malformed 그대로
        }
        if (type !== "ready") {
          emitError(
            new ControlRequestError(
              code === "host_offline" ? "relay host is offline" : "relay connection failed",
              "transport",
            ),
          );
          try {
            ws.close();
          } catch {
            // 이미 닫힌 소켓
          }
          return;
        }
        handlers.onConnect();
        return;
      }
      if (preludePending) {
        emitError(new ControlRequestError("relay connection failed", "transport"));
        return;
      }
      const chunk = payload instanceof ArrayBuffer ? new Uint8Array(payload) : payload;
      for (const listener of [...dataListeners]) listener(chunk);
    };
    ws.onerror = () => {
      emitError(new ControlRequestError("relay websocket error", "transport"));
    };
    ws.onclose = () => {
      for (const listener of [...closeListeners]) listener();
    };
    return {
      write: (data, _encoding, cb) => {
        try {
          ws.send(textEncoder.encode(data));
          cb?.();
        } catch (error) {
          cb?.(error);
        }
      },
      destroy: () => {
        try {
          ws.close();
        } catch {
          // 이미 닫힌 소켓
        }
      },
      on: (event, listener) => {
        if (event === "data") dataListeners.push(listener as (chunk: string | Uint8Array) => void);
        else if (event === "error") errorListeners.push(listener as (error: unknown) => void);
        else closeListeners.push(listener as () => void);
      },
      get remoteAddress() {
        return address;
      },
    };
  };
}

export function connectRelay(
  address: string,
  timeoutMs = 8000,
  tokenProvider?: TokenProvider,
  options?: ConnectOptions,
): Promise<ControlClient> {
  return connectVia(openRelaySocket(address), {
    label: address.trim(),
    secure: true,
    timeoutMs,
    tokenProvider,
    options,
  });
}


interface SocketHandlers {
  onConnect(): void;
}

interface ControlSocketHandle {
  write(data: string, encoding?: string, cb?: (error?: unknown) => void): void;
  destroy(): void;
  on(
    event: "data",
    listener: (chunk: string | Uint8Array) => void,
  ): unknown;
  on(event: "error", listener: (error: unknown) => void): unknown;
  on(event: "close", listener: () => void): unknown;
  readonly remoteAddress?: string | null;
  readonly localAddress?: string | null;
}

type SocketOpener = (handlers: SocketHandlers) => ControlSocketHandle;

function connectVia(
  opener: SocketOpener,
  config: {
    label: string;
    secure: boolean;
    timeoutMs: number;
    tokenProvider?: TokenProvider;
    options?: ConnectOptions;
  },
): Promise<ControlClient> {
  const { label, secure, timeoutMs, tokenProvider, options } = config;
  return new Promise((resolve, reject) => {
    let settled = false;
    const pending = new Map<
      number,
      {
        resolve: (v: unknown) => void;
        reject: (e: Error) => void;
        timer?: ReturnType<typeof setTimeout>;
        command: string;
        timeoutMs: number;
        bytes: number;
      }
    >();
    let pendingBytes = 0;
    let terminalError: ControlRequestError | null = null;
    let nextId = 1;
    // The issued token is immutable for the lifetime of this socket. After
    // the first authenticated probe, keep it in memory so a subsequent
    // startStream reaches socket.write without waiting for another
    // SecureStore/JS turn. Opening a native viewer activity can pause React Native
    // immediately after the call site.
    let cachedToken: string | null | undefined;
    let mode: "handshake" | "plain" | "sealed" = secure ? "handshake" : "plain";
    let tx: StreamSealer | null = null;
    let rx: StreamSealer | null = null;
    let clientHostKey: string | null = null;
    let helloSecret: Uint8Array | null = null;
    let hello: ClientHello | null = null;
    let buffer = "";
    const textEncoder = new TextEncoder();
    const textDecoder = new TextDecoder();

    const fail = (message: string) => {
      const e = new ControlRequestError(message, "transport");
      terminalError = e;
      if (!settled) {
        settled = true;
        reject(e);
      }
      for (const [, h] of pending) {
        clearTimeout(h.timer);
        h.reject(e);
      }
      pending.clear();
      pendingBytes = 0;
      buffer = "";
      helloSecret?.fill(0);
      helloSecret = null;
      socket.destroy();
    };

    const socket = opener({
      onConnect: () => {
        if (settled) return;
        if (!secure) {
          settled = true;
          resolve(makeClient());
          return;
        }
        try {
          const handshake = createClientHello();
          helloSecret = handshake.secret;
          hello = handshake.hello;
          socket.write(`${encodeClientHello(handshake.hello)}\n`, "utf8", (writeError) => {
            if (writeError) fail(`secure handshake write error: ${formatErrorMessage(writeError)}`);
          });
        } catch (e) {
          // 네이티브 콜백 안의 동기 예외는 앱 전체를 강제종료시킨다 — 반드시
          // connect() 프로미스의 rejection으로 바꾼다.
          fail(`secure handshake failed: ${formatErrorMessage(e)}`);
        }
      },
    });

    // 연결 종료 통지: 소켓이 어떤 이유로든 닫히면(오류·상대 종료·close())
    // 세션 상태가 죽은 클라이언트를 "연결됨"으로 계속 표시하지 않도록
    // 등록된 리스너에게 알린다.
    const closedListeners = new Set<() => void>();
    const notifyClosed = () => {
      for (const listener of [...closedListeners]) listener();
    };

    // The Host dispatches this socket's commands in FIFO order. A queued read
    // must not destroy the connection while a preceding resize/start is working.
    const armFrontDeadline = () => {
      const first = pending.entries().next().value;
      if (!first) return;
      const [id, handler] = first;
      if (handler.timer !== undefined) return;
      handler.timer = setTimeout(() => {
        if (!pending.has(id)) return;
        const error = new ControlRequestError(`control request timeout: ${handler.command}`, "timeout");
        terminalError = error;
        for (const entry of pending.values()) {
          clearTimeout(entry.timer);
          entry.reject(error);
        }
        pending.clear();
        pendingBytes = 0;
        // With no response IDs, a late response cannot safely be reused.
        socket.destroy();
      }, handler.timeoutMs);
    };

    const makeClient = (): ControlClient => ({
      whenClosed(listener: () => void): void {
        closedListeners.add(listener);
      },
      request<T>(command: string, args?: unknown, onWritten?: () => void): Promise<T> {
        const issue = (token: string | null) => new Promise<T>((res, rej) => {
          if (terminalError) {
            rej(terminalError);
            return;
          }
          if (pending.size >= MAX_PENDING_REQUESTS) {
            rej(new ControlRequestError("control request queue full", "capacity"));
            return;
          }
          const id = nextId++;
          const envelope = { command, args: args ?? {}, ...(token ? { token } : {}) };
          const payload = JSON.stringify(envelope) + "\n";
          const encodedPayload = textEncoder.encode(payload);
          // Unpadded base64url plus {"e":""} and the delimiter must fit the
          // Host's line reader. Reject before sealing or admitting into FIFO:
          // an oversized write would otherwise retire unrelated requests.
          const wireBytes = mode === "sealed"
            ? Math.ceil((encodedPayload.length + COUNTER_LEN + TAG_LEN) * 4 / 3) + 9
            : encodedPayload.length;
          if (wireBytes > CONTROL_LINE_LIMIT) {
            rej(new ControlRequestError("control request line limit exceeded", "capacity"));
            return;
          }
          if (encodedPayload.length > MAX_PENDING_REQUEST_BYTES - pendingBytes) {
            rej(new ControlRequestError("control request byte budget exceeded", "capacity"));
            return;
          }
          const requestTimeout = REQUEST_TIMEOUT_MS[command] ?? DEFAULT_REQUEST_TIMEOUT_MS;
          pending.set(id, {
            resolve: res as (v: unknown) => void,
            reject: rej,
            command,
            timeoutMs: requestTimeout,
            bytes: encodedPayload.length,
          });
          pendingBytes += encodedPayload.length;
          armFrontDeadline();
          try {
            const wire =
              mode === "sealed" && tx
                ? sealedLine(tx.seal(encodedPayload)) + "\n"
                : payload;
            socket.write(wire, "utf8", (writeError) => {
              if (!writeError) {
                if (!terminalError) onWritten?.();
                return;
              }
              // No response IDs exist on this FIFO channel. Even a failed
              // write may have reached the Host; retire every pending reply.
              if (!terminalError) fail(`control write error: ${formatErrorMessage(writeError)}`);
            });
          } catch (e) {
            if (!terminalError) fail(`control write error: ${formatErrorMessage(e)}`);
          }
        });
        if (cachedToken !== undefined) {
          return issue(cachedToken);
        }
        if (!tokenProvider) {
          cachedToken = null;
          return issue(cachedToken);
        }
        // The initial lookup may be asynchronous, but a rejection occurs
        // before an id is allocated. Every later request is issued
        // synchronously through the cached branch above.
        return tokenProvider().then((token) => {
          cachedToken = token;
          return issue(token);
        });
      },
      close() {
        terminalError = new ControlRequestError("control connection closed", "transport");
        socket.destroy();
      },
      hostKey: clientHostKey,
      remoteAddress: socket.remoteAddress ?? undefined,
      localAddress: socket.localAddress ?? undefined,
    });

    /** 한 줄의 평문 JSON을 응답 매칭으로 처리한다. */
    const handlePlainTextLine = (line: string) => {
      if (!line.trim()) return;
      let parsed: { ok?: boolean; result?: unknown; error?: string };
      try {
        parsed = JSON.parse(line);
      } catch {
        fail("malformed control response");
        return;
      }
      if (!parsed || typeof parsed !== "object" || typeof parsed.ok !== "boolean") {
        fail("malformed control response");
        return;
      }
      // FIFO match: server replies in request order
      const oldest = pending.entries().next().value;
      if (!oldest) return;
      const [id, handlers] = oldest;
      pending.delete(id);
      pendingBytes -= handlers.bytes;
      clearTimeout(handlers.timer);
      armFrontDeadline();
      if (parsed.ok) {
        handlers.resolve(parsed.result);
      } else {
        if (parsed.error === "unauthorized") {
          cachedToken = undefined;
        }
        // The host closes the connection right after "unauthorized"; this
        // rejection is registered (and pending cleared) before the close
        // handler runs, so the specific error wins over the generic one.
        handlers.reject(
          new ControlRequestError(
            parsed.error ?? "control error",
            parsed.error === "unauthorized" ? "unauthorized" : "remote",
          ),
        );
      }
    };

    const drain = () => {
      while (!terminalError) {
        const nl = buffer.indexOf("\n");
        if (nl < 0) return;
        const raw = buffer.slice(0, nl);
        buffer = buffer.slice(nl + 1);
        if (mode === "handshake") {
          try {
            const serverHello = parseServerHello(raw);
            const pinned = options?.pinnedHostKey
              ? base64UrlToBytes(options.pinnedHostKey)
              : null;
            const result = clientFinish(helloSecret as Uint8Array, hello as ClientHello, serverHello, pinned);
            helloSecret?.fill(0);
            helloSecret = null;
            tx = new StreamSealer(result.keys.c2s);
            rx = new StreamSealer(result.keys.s2c);
            clientHostKey = bytesToBase64Url(result.spk);
            mode = "sealed";
            const confirm = JSON.stringify({
              hello: "ok",
              nc: bytesToBase64Url((hello as ClientHello).nc),
            });
            socket.write(
              `${sealedLine(tx.seal(textEncoder.encode(confirm)))}\n`,
              "utf8",
              (writeError) => {
                if (writeError) fail(`secure handshake write error: ${formatErrorMessage(writeError)}`);
              },
            );
            options?.onHostKey?.(clientHostKey);
            settled = true;
            resolve(makeClient());
          } catch (e) {
            fail(`secure handshake failed: ${formatErrorMessage(e)}`);
          }
          continue;
        }
        if (mode === "sealed") {
          const frame = parseSealedLine(raw);
          if (!frame) {
            fail("control channel expected a sealed frame");
            return;
          }
          let plaintext: Uint8Array;
          try {
            plaintext = (rx as StreamSealer).open(frame);
          } catch (e) {
            fail(`sealed frame rejected: ${formatErrorMessage(e)}`);
            return;
          }
          handlePlainTextLine(textDecoder.decode(plaintext));
          continue;
        }
        handlePlainTextLine(raw);
      }
    };

    socket.on("data", (data: string | Uint8Array) => {
      if (terminalError) return;
      const chunk = typeof data === "string" ? data : textDecoder.decode(data);
      let start = 0;
      while (start < chunk.length && !terminalError) {
        // Scan only new text, not the growing partial line on every packet.
        const newline = chunk.indexOf("\n", start);
        const end = newline < 0 ? chunk.length : newline;
        const limit = mode === "handshake" ? HANDSHAKE_LINE_LIMIT : CONTROL_LINE_LIMIT;
        if (buffer.length + end - start > limit) {
          fail("control response exceeds line limit");
          return;
        }
        buffer += chunk.slice(start, end);
        if (newline < 0) return;
        buffer += "\n";
        drain();
        start = newline + 1;
      }
    });

    socket.on("error", (err: unknown) => {
      // 하위 계층이 이미 분류한 오류는 문구를 그대로 보존한다.
      const e =
        err instanceof ControlRequestError
          ? err
          : new ControlRequestError(`control connection error: ${formatErrorMessage(err)}`, "transport");
      terminalError = e;
      if (!settled) {
        settled = true;
        reject(e);
      }
      for (const [, h] of pending) {
        clearTimeout(h.timer);
        h.reject(e);
      }
      pending.clear();
      pendingBytes = 0;
    });

    socket.on("close", () => {
      const e = new ControlRequestError("control connection closed", "transport");
      terminalError = e;
      buffer = "";
      helloSecret?.fill(0);
      helloSecret = null;
      if (!settled) {
        settled = true;
        reject(e);
      }
      for (const [, h] of pending) {
        clearTimeout(h.timer);
        h.reject(e);
      }
      pending.clear();
      pendingBytes = 0;
      notifyClosed();
    });

    setTimeout(() => {
      if (!settled) {
        settled = true;
        socket.destroy();
        reject(new ControlRequestError(`connect timeout to ${label}`, "timeout"));
      }
    }, timeoutMs);
  });
}
