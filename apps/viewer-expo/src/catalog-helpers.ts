import { isControlTransportError } from "./control";
import { AmbiguousControlError, ControlRequestError } from "./control-error";
import { LocalizedError } from "./localized-error";
import {
  bindRequestContext,
  captureRequestContext,
  reconnectHost,
  isRequestContextCurrent,
} from "./session";
import type { StreamControlRequest } from "./launch-stream";

/** Pin each operation to the current selection of the window's owning Host.
 * A new operation after a catalog remount can use its new control connection;
 * an already pending operation must still stop if the selection changes. */
export function requestForCurrentSelection(expectedHost: string): StreamControlRequest {
  const selected = captureRequestContext();
  const origin = selected && `${selected.target.host}:${selected.target.port}` === expectedHost ? selected : null;
  return <T>(command: string, args?: unknown) => {
    const current = captureRequestContext();
    if (!origin || !current || !isRequestContextCurrent(current) ||
        current.selectionGeneration !== origin.selectionGeneration) {
      return Promise.reject(new Error("Host selection changed; this stream operation was cancelled"));
    }
    return requestWithReconnect<T>(command, args);
  };
}

/** 단축키는 여러 창이 열려 있어도 가장 최근에 연 화면으로 보낸다. */
export function latestStartedStream<T extends { startedAt: number }>(streams: readonly T[]): T | null {
  return streams.reduce<T | null>(
    (latest, item) => !latest || item.startedAt >= latest.startedAt ? item : latest,
    null,
  );
}

const HIDABLE_DISPLAY_LABELS = ["leftcar hub", "leftcarhub"];

export function isHubDisplay(name: string): boolean {
  const normalized = name.trim().toLowerCase();
  return HIDABLE_DISPLAY_LABELS.some((label) => normalized.includes(label));
}

/** 호스트가 만든 확장(가상) 디스플레이의 고정 이름 — shim 브리지가 항상
 * 이 이름으로 만든다(CGVirtualDisplayBridge). 제거 카드 노출 판단에 쓴다. */
const EXTENSION_DISPLAY_LABEL = "leftcar display";

export function isExtensionDisplay(name: string): boolean {
  return name.trim().toLowerCase() === EXTENSION_DISPLAY_LABEL;
}

export function catalogDisplayHost(catalogHost: string): string {
  return catalogHost.split(":")[0] ?? "";
}

export function isPrivateOrLocal(host: string): boolean {
  const normalized = host.toLowerCase().replace(/\.$/, "");
  if (normalized === "localhost" || normalized.endsWith(".local")) return true;
  const octets = normalized.split(".").map(Number);
  if (octets.length !== 4 || octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) {
    return false;
  }
  const [a, b] = octets;
  return (
    a === 127 ||
    a === 10 ||
    (a === 172 && b! >= 16 && b! <= 31) ||
    (a === 192 && b! === 168) ||
    (a === 169 && b! === 254)
  );
}

export function isTailscale(host: string): boolean {
  const normalized = host.toLowerCase().replace(/\.$/, "");
  if (normalized.endsWith(".ts.net")) return true;
  const octets = normalized.split(".").map(Number);
  if (octets.length !== 4 || octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) {
    return false;
  }
  return octets[0] === 100 && octets[1]! >= 64 && octets[1]! <= 127;
}

/**
 * LAN 밖 경로(테일넷·공인 주소) 여부. 외부 경로는 대역폭·지연 예산이 다르므로
 * 시작 스트림 타깃을 낮추는 근거가 된다. mDNS(.local)는 LAN이다.
 */
export function isExternalRouteAddress(host?: string | null): boolean {
  if (!host) return false;
  const normalized = host.trim().toLowerCase().replace(/\.$/, "");
  if (!normalized || normalized === "localhost" || normalized.endsWith(".local")) return false;
  return isTailscale(normalized) || !isPrivateOrLocal(normalized);
}

/**
 * A LAN unicast address the viewer dialed itself: an RFC1918 literal, not
 * loopback or link-local. The control connection already proved this route.
 */
function isDialableLanIp(host: string): boolean {
  const octets = host.split(".").map(Number);
  if (octets.length !== 4 || octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) {
    return false;
  }
  const [a, b] = octets;
  return a === 10 || (a === 172 && b! >= 16 && b! <= 31) || (a === 192 && b === 168);
}

export function catalogMediaHost(
  controlEndpoint: string,
  advertisedHost?: string | null,
  connectedPeer?: string,
  publicMediaEndpoint?: string | null,
): string {
  const selected = connectedPeer || catalogDisplayHost(controlEndpoint);
  const publicHost = publicMediaEndpoint ? catalogDisplayHost(publicMediaEndpoint) : undefined;

  // The route the control connection proved reachable wins whenever the
  // viewer dialed a unicast address itself: a tailnet one, or a LAN IP that
  // may differ from the Host's advertised address (multi-homed Host, routed
  // subnet, or a NAT such as the Android emulator's — whose media then
  // arrives from the dialed address, never from the advertised LAN one).
  if (isTailscale(selected) || isDialableLanIp(selected)) return selected;

  // For direct LAN/loopback connections, preserve the local route or advertised LAN host.
  if (isPrivateOrLocal(selected)) {
    return advertisedHost?.trim() || selected;
  }

  // For external/WAN connections, prefer the UPnP/NAT-mapped publicMediaEndpoint,
  // or preserve the selected public host. Never fall back to internal LAN advertisedHost.
  return publicHost?.trim() || selected;
}

export function catalogErrorMessage(error: unknown): string {
  if (error instanceof LocalizedError) return error.format();
  if (error instanceof ControlRequestError) {
    if (error.kind === "timeout") return new LocalizedError("errHostTimeout").format();
    if (error.kind === "unauthorized") return new LocalizedError("errUnauthorized").format();
    if (error.kind === "transport") return new LocalizedError("errConnectFailed").format();
  }
  const message = String(error instanceof Error ? error.message : error);
  if (/source_(access_denied|refresh_required|unavailable)/.test(message)) {
    return new LocalizedError("errSourceAccess").format();
  }
  if (message.includes("SCShareableContent timed out")) {
    return new LocalizedError("errCatalogSourceSlow").format();
  }
  if (message.includes("screen-recording permission")) {
    return new LocalizedError("errCatalogScreenPermission").format();
  }
  const normalized = message.toLowerCase();
  if (normalized.includes("pinned key")) {
    return new LocalizedError("errHostKeyMismatch").format();
  }
  if (normalized.includes("unauthorized")) {
    return new LocalizedError("errUnauthorized").format();
  }
  if (normalized.includes("timeout")) {
    return new LocalizedError("errHostTimeout").format();
  }
  if (
    normalized.includes("connection closed") ||
    normalized.includes("connection error") ||
    normalized.includes("econn")
  ) {
    return new LocalizedError("errConnectFailed").format();
  }
  return message;
}

// Closed allowlist: unknown/new commands require an explicit safety decision.
// File chunk reads address an immutable transfer range and can repeat exactly.
const REPLAYABLE_CONTROL_READS = new Set([
  "getCatalog", "getStatus", "getClipboard", "listShareQueue", "fetchFileChunk",
]);

export async function requestWithReconnect<T>(
  command: string,
  args?: unknown,
): Promise<T> {
  const origin = captureRequestContext();
  if (!origin) throw new LocalizedError("errNotConnected");
  if (!isRequestContextCurrent(origin)) throw new Error("Host selection changed; this stream operation was cancelled");
  try {
    return await origin.client.request<T>(command, args);
  } catch (error) {
    bindRequestContext(error, origin);
    const uncertain = isControlTransportError(error) ||
      (error instanceof ControlRequestError && error.kind === "timeout");
    if (uncertain && !REPLAYABLE_CONTROL_READS.has(command)) {
      const ambiguous = new AmbiguousControlError(command, error);
      bindRequestContext(ambiguous, origin);
      throw ambiguous;
    }
    if (!isControlTransportError(error)) throw error;
    const client = await reconnectHost(origin);
    const retry = captureRequestContext();
    try {
      return await client.request<T>(command, args);
    } catch (retryError) {
      if (retry) bindRequestContext(retryError, retry);
      throw retryError;
    }
  }
}
