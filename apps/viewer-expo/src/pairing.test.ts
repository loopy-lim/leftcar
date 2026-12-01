import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Socket interaction lives inside control.connect(); the test never touches a
// real react-native-tcp-socket — both native modules are mocked at the boundary.

// expo-constants is mocked too: the real package transitively loads
// expo-modules-core's raw TypeScript source, which the vitest/vite SSR
// transform cannot parse (native modules are boundaries in tests anyway).
vi.mock("expo-constants", () => ({
  default: { deviceName: "Android 뷰어 테스트" },
}));

vi.mock("expo-secure-store", () => {
  const store = new Map<string, string>();
  return {
    getItemAsync: vi.fn(async (key: string) => store.get(key) ?? null),
    setItemAsync: vi.fn(async (key: string, value: string) => {
      store.set(key, value);
    }),
    deleteItemAsync: vi.fn(async (key: string) => {
      store.delete(key);
    }),
    __store: store,
  };
});

const requestMock = vi.fn();
const closeMock = vi.fn();

vi.mock("./control", () => {
  class ControlRequestError extends Error {
    constructor(
      message: string,
      readonly kind: "remote" | "timeout" | "transport" | "unauthorized",
    ) {
      super(message);
      this.name = "ControlRequestError";
    }
  }
  return {
    ControlRequestError,
    connect: vi.fn(async () => ({
      request: requestMock,
      close: closeMock,
      whenClosed: closeMock,
    })),
    isUnauthorizedError: vi.fn(
      (e: unknown) =>
        e instanceof Error && e.name === "ControlRequestError" && e.message.includes("unauthorized"),
    ),
  };
});

import * as SecureStore from "expo-secure-store";
import { connect, type ControlClient } from "./control";
import type { QrPayload } from "./pairing";
import {
  clearToken,
  deviceName,
  getDeviceId,
  getStoredToken,
  getStoredCredential,
  clearStoredCredential,
  createPairingAttempt,
  isTrustedHost,
  isPairingRejectedError,
  isPairingUnsupportedError,
  pairWithHost,
  pairWithHostApproval,
  pairWithHostByCode,
  formatHostEndpoint,
  parseHostEndpoint,
  parseQrPayload,
  canSubmitPairingCode,
  resolvePairingHost,
} from "./pairing";

const store = (SecureStore as unknown as { __store: Map<string, string> }).__store;

const OFFER_ID = "offer-123e4567-e89b-42d3-a456-426614174000";
const OFFER_SECRET = "A".repeat(43);
const HOST_KEY = "B".repeat(43);
const validQr =
  `{"v":2,"id":"${OFFER_ID}","s":"${OFFER_SECRET}","k":"${HOST_KEY}","h":"192.168.1.5","p":7777}`;

function makePayload(): QrPayload {
  return { id: OFFER_ID, secret: OFFER_SECRET, hostKey: HOST_KEY, host: "192.168.1.5", port: 7777 };
}

const TOKEN_64HEX = "a".repeat(64);

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((next) => {
    resolve = next;
  });
  return { promise, resolve };
}

function makeQrClient(): ControlClient {
  return {
    request: vi.fn(async () => ({ status: "pending" })) as ControlClient["request"],
    close: vi.fn(),
    whenClosed: vi.fn(),
    hostKey: HOST_KEY,
  };
}

/** pairing.ts의 v2 키 규칙(호스트는 SecureStore 허용 문자로만 구성된다). */
function tokenKeyOf(host: string, port: number): string {
  return `leftcar.token.v2.${host}.${port}`;
}

beforeEach(() => {
  store.clear();
  vi.clearAllMocks();
  vi.mocked(SecureStore.setItemAsync).mockImplementation(async (key, value) => {
    store.set(key, value);
  });
  vi.mocked(SecureStore.deleteItemAsync).mockImplementation(async (key) => {
    store.delete(key);
  });
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("parseQrPayload", () => {
  it("parseQrPayload_valid: extracts id/secret/host/port", () => {
    expect(parseQrPayload(validQr)).toEqual({
      id: OFFER_ID,
      secret: OFFER_SECRET,
      hostKey: HOST_KEY,
      host: "192.168.1.5",
      port: 7777,
    });
  });

  it("accepts an optional tailnet alias and rejects a malformed one", () => {
    const withAlias =
      `{"v":2,"id":"${OFFER_ID}","s":"${OFFER_SECRET}","k":"${HOST_KEY}","h":"192.168.1.5","p":7777,"ts":"100.80.133.120"}`;
    expect(parseQrPayload(withAlias)).toEqual({
      id: OFFER_ID,
      secret: OFFER_SECRET,
      hostKey: HOST_KEY,
      host: "192.168.1.5",
      port: 7777,
      ts: "100.80.133.120",
    });
    const badAlias = withAlias.replace("100.80.133.120", "not a host");
    expect(parseQrPayload(badAlias)).toBeNull();
    const tsNetAlias = withAlias.replace("100.80.133.120", "mac.example.ts.net");
    expect(parseQrPayload(tsNetAlias)?.ts).toBe("mac.example.ts.net");
  });

  it("never trusts a code embedded in a QR payload", () => {
    const qrWithCode =
      `{"v":2,"id":"${OFFER_ID}","s":"${OFFER_SECRET}","k":"${HOST_KEY}","h":"192.168.1.5","p":7777,"c":"123456"}`;
    expect(parseQrPayload(qrWithCode)).toEqual({
      id: OFFER_ID,
      secret: OFFER_SECRET,
      hostKey: HOST_KEY,
      host: "192.168.1.5",
      port: 7777,
    });
  });

  it("parseQrPayload_wrong_version_and_missing_fields → null", () => {
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4","p":7777}')).toBeNull(); // v1은 거부
    expect(parseQrPayload(`{"v":2,"id":"o","s":"s","h":"1.2.3.4","p":7777}`)).toBeNull(); // missing k
    expect(
      parseQrPayload('{"v":2,"id":"o","h":"1.2.3.4","p":7777}'),
    ).toBeNull(); // missing s
    expect(
      parseQrPayload('{"v":1,"id":"o","s":"s","p":7777}'),
    ).toBeNull(); // missing h
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4"}')).toBeNull(); // missing p
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4","p":"7777"}')).toBeNull(); // port not number
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4","p":7777.5}')).toBeNull(); // non-integer
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4","p":0}')).toBeNull(); // out of range (low)
    expect(parseQrPayload('{"v":1,"id":"o","s":"s","h":"1.2.3.4","p":70000}')).toBeNull(); // out of range (high)
    expect(parseQrPayload("not json")).toBeNull();
  });
});

describe("host endpoint", () => {
  it("prefers an explicit pairing route over a stale connected host", () => {
    expect(resolvePairingHost("192.168.0.134:7777", "192.168.0.134:64098")).toBe(
      "192.168.0.134:7777",
    );
  });

  it("roundtrips the selected LAN endpoint for the pairing route", () => {
    const routeEndpoint = formatHostEndpoint("192.168.0.134", 7777);
    expect(parseHostEndpoint(routeEndpoint)).toEqual({ host: "192.168.0.134", port: 7777 });
    const relay = "wss://relay.example/v1/relay/7VNEZZAV";
    expect(formatHostEndpoint(relay, 443)).toBe(relay);
    expect(parseHostEndpoint(formatHostEndpoint(relay, 443))).toEqual({ host: relay, port: 443 });
  });

  it("uses the control default port only for an explicit host", () => {
    expect(parseHostEndpoint("192.168.0.134")).toEqual({
      host: "192.168.0.134",
      port: 7777,
    });
    expect(parseHostEndpoint("localhost:7777")).toEqual({ host: "localhost", port: 7777 });
  });

  it("never invents localhost when the target is missing or malformed", () => {
    expect(parseHostEndpoint("")).toBeNull();
    expect(parseHostEndpoint("   ")).toBeNull();
    expect(parseHostEndpoint(":7777")).toBeNull();
    expect(parseHostEndpoint("192.168.0.134:not-a-port")).toBeNull();
    expect(parseHostEndpoint("192.168.0.134:0")).toBeNull();
  });

  it("accepts private, Tailscale, and public unicast IPv4 targets but rejects invalid hosts", () => {
    expect(isTrustedHost("10.0.0.5")).toBe(true);
    expect(isTrustedHost("100.100.20.30")).toBe(true);
    expect(isTrustedHost("my-mac.example.ts.net")).toBe(true);
    expect(isTrustedHost("8.8.8.8")).toBe(true);
    expect(isTrustedHost("1.217.35.59")).toBe(true);
    expect(isTrustedHost("example.com")).toBe(false);
    expect(isTrustedHost("0.0.0.0")).toBe(false);
    expect(isTrustedHost("224.0.0.1")).toBe(false);
    expect(isTrustedHost("255.255.255.255")).toBe(false);
    expect(parseHostEndpoint("8.8.8.8:7777")).toEqual({ host: "8.8.8.8", port: 7777 });
  });
});

describe("getDeviceId", () => {
  it("generates and persists: second call returns the same id without re-creating", async () => {
    const first = await getDeviceId();
    expect(first).toBeTruthy();
    expect(store.get("leftcar.deviceId")).toBe(first);
    const second = await getDeviceId();
    expect(second).toBe(first);
    expect(SecureStore.setItemAsync).toHaveBeenCalledTimes(1);
  });
});

describe("pairWithHost", () => {
  it("success: stores token and returns it", async () => {
    requestMock.mockResolvedValueOnce({ token: TOKEN_64HEX });
    const token = await pairWithHost(makePayload(), "123456");
    expect(token).toBe(TOKEN_64HEX);
    expect(connect).toHaveBeenCalledWith("192.168.1.5", 7777, 5000, undefined, {
      pinnedHostKey: HOST_KEY,
    });
    expect(requestMock).toHaveBeenCalledWith("pair", {
      offerId: OFFER_ID,
      secret: OFFER_SECRET,
      code: "123456",
      deviceId: store.get("leftcar.deviceId"),
      deviceName: deviceName(),
    });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe(TOKEN_64HEX);
    expect(store.get("leftcar.token")).toBeUndefined(); // 구버전 전역 키는 치운다
    expect(closeMock).toHaveBeenCalledTimes(1); // no leaked connection
  });

  it("requires the separately displayed code", async () => {
    await expect(pairWithHost(makePayload(), "")).rejects.toThrow(
      "leftcar:errPairingCodeInvalid",
    );
    expect(connect).not.toHaveBeenCalled();
  });

  it("pairs directly with a host endpoint and six-digit code", async () => {
    requestMock.mockResolvedValueOnce({ token: TOKEN_64HEX });

    const token = await pairWithHostByCode("192.168.1.5", 7777, "123 456");

    expect(token).toBe(TOKEN_64HEX);
    expect(connect).toHaveBeenCalledWith("192.168.1.5", 7777, 5000, undefined, {
      pinnedHostKey: null,
    });
    expect(requestMock).toHaveBeenCalledWith("pair", {
      code: "123456",
      deviceId: expect.any(String),
      deviceName: "Android 뷰어 테스트",
    });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe(TOKEN_64HEX);
    expect(closeMock).toHaveBeenCalledTimes(1);
  });

  it("failure: throws and stores nothing", async () => {
    requestMock.mockRejectedValueOnce(new Error("pairing failed"));
    await expect(pairWithHost(makePayload(), "000000")).rejects.toThrow("pairing failed");
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(closeMock).toHaveBeenCalledTimes(1); // closed even on failure
  });

  it("failure keeps a previously stored token for another host", async () => {
    // 토큰은 발급한 호스트의 것이다 — 다른 호스트에 대한 실패한 페어링
    // 시도(예: 옛 호스트 QR 폴백에서 코드 오타)가 그 토큰을 지우면
    // 이미 페어링된 기기가 잠긴다. 만료 토큰은 연결 시 401로 자정된다.
    store.set(tokenKeyOf("192.168.1.5", 7777), "a".repeat(64));
    requestMock.mockRejectedValueOnce(new Error("pairing failed"));
    await expect(pairWithHost(makePayload(), "000000")).rejects.toThrow("pairing failed");
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe("a".repeat(64));
  });

  it("rejects a malformed issued token instead of storing it", async () => {
    requestMock.mockResolvedValueOnce({ token: "not-a-valid-token" });
    await expect(pairWithHost(makePayload(), "123456")).rejects.toThrow(
      "leftcar:errPairingResponseInvalid",
    );
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(closeMock).toHaveBeenCalledTimes(1);
  });

  it("stores one token per host endpoint so pairing A does not clobber pairing B", async () => {
    const tokenA = "a".repeat(64);
    const tokenB = "b".repeat(64);
    requestMock.mockResolvedValueOnce({ token: tokenA }).mockResolvedValueOnce({ token: tokenB });

    await pairWithHost(makePayload(), "123456"); // 192.168.1.5:7777
    await pairWithHostByCode("192.168.1.9", 8888, "123456");

    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe(tokenA);
    expect(store.get(tokenKeyOf("192.168.1.9", 8888))).toBe(tokenB);
    expect(await getStoredToken({ host: "192.168.1.5", port: 7777 })).toBe(tokenA);
    expect(await getStoredToken({ host: "192.168.1.9", port: 8888 })).toBe(tokenB);
    // 새 키로 옮겨 갔으므로 구버전 전역 키는 없다.
    expect(store.get("leftcar.token")).toBeUndefined();
  });
});

describe("pairing code readiness", () => {
  it("requires six digits and any known host target", () => {
    expect(canSubmitPairingCode("12345", true, false)).toBe(false);
    expect(canSubmitPairingCode("123456", false, false)).toBe(false);
    expect(canSubmitPairingCode("123456", true, true)).toBe(false);
    expect(canSubmitPairingCode("123456", true, false)).toBe(true);
  });

  it("normalizes pasted whitespace before checking the six-digit code", () => {
    expect(canSubmitPairingCode("123 456", true, false)).toBe(true);
  });
});

describe("token storage", () => {
  it("a lookup paused before serialization cannot overwrite a newer same-host pairing", async () => {
    const endpoint = { host: "192.168.1.5", port: 7777 };
    const identityKey = `leftcar.token.v3.${HOST_KEY}`;
    const endpointKey = tokenKeyOf(endpoint.host, endpoint.port);
    const staleToken = "a".repeat(64);
    const freshToken = "b".repeat(64);
    store.set(identityKey, staleToken);
    store.set(endpointKey, staleToken);

    const identityRead = deferred<void>();
    const releaseIdentityRead = deferred<void>();
    let pauseIdentityRead = true;
    vi.mocked(SecureStore.getItemAsync).mockImplementation(async (key) => {
      if (key === identityKey && pauseIdentityRead) {
        pauseIdentityRead = false;
        identityRead.resolve();
        await releaseIdentityRead.promise;
        return staleToken;
      }
      return store.get(key) ?? null;
    });

    const staleLookup = getStoredCredential(endpoint, HOST_KEY);
    await identityRead.promise;

    requestMock.mockResolvedValueOnce({ token: freshToken });
    vi.mocked(connect).mockResolvedValueOnce({
      request: requestMock,
      close: closeMock,
      whenClosed: closeMock,
      hostKey: HOST_KEY,
    });
    const freshPairing = pairWithHostByCode(endpoint.host, endpoint.port, "123456");
    await Promise.resolve();
    // The lookup owns the serialized read/migration boundary, so pairing waits
    // instead of committing T2 underneath an already captured T1.
    expect(store.get(identityKey)).toBe(staleToken);

    releaseIdentityRead.resolve();
    await staleLookup;
    await freshPairing;

    expect(store.get(identityKey)).toBe(freshToken);
    expect(store.get(endpointKey)).toBe(freshToken);
  });

  it("prefers the stable identity token only after verification and refreshes its endpoint alias", async () => {
    const identityToken = "b".repeat(64);
    store.set(`leftcar.token.v3.${HOST_KEY}`, identityToken);
    store.set(tokenKeyOf("192.168.1.99", 7777), TOKEN_64HEX);

    expect(
      await getStoredCredential({ host: "192.168.1.99", port: 7777 }, HOST_KEY),
    ).toMatchObject({ token: identityToken, hostKey: HOST_KEY });
    expect(await getStoredToken({ host: "192.168.1.99", port: 7777 })).toBe(identityToken);
  });

  it("safely migrates an endpoint token after verification without deleting the endpoint key", async () => {
    const endpoint = { host: "192.168.1.99", port: 7777 };
    store.set(tokenKeyOf(endpoint.host, endpoint.port), TOKEN_64HEX);

    const credential = await getStoredCredential(endpoint, HOST_KEY);

    expect(credential).toMatchObject({ token: TOKEN_64HEX, hostKey: HOST_KEY });
    expect(store.get(tokenKeyOf(endpoint.host, endpoint.port))).toBe(TOKEN_64HEX);
    expect(store.get(`leftcar.token.v3.${HOST_KEY}`)).toBe(TOKEN_64HEX);
    expect(store.get("leftcar.recent_hosts")).toContain(HOST_KEY);
  });

  it("keeps a different verified host identity isolated when clearing A", async () => {
    const hostKeyB = "C".repeat(43);
    store.set(`leftcar.token.v3.${HOST_KEY}`, TOKEN_64HEX);
    store.set(`leftcar.token.v3.${hostKeyB}`, "b".repeat(64));
    const credentialA = await getStoredCredential(
      { host: "192.168.1.5", port: 7777 },
      HOST_KEY,
    );

    await clearStoredCredential(credentialA!);

    expect(store.get(`leftcar.token.v3.${HOST_KEY}`)).toBeUndefined();
    expect(store.get(`leftcar.token.v3.${hostKeyB}`)).toBe("b".repeat(64));
  });

  it("a stale credential incarnation cannot clear a newly re-paired token for the same host", async () => {
    const endpoint = { host: "192.168.1.5", port: 7777 };
    store.set(`leftcar.token.v3.${HOST_KEY}`, TOKEN_64HEX);
    store.set(tokenKeyOf(endpoint.host, endpoint.port), TOKEN_64HEX);
    const stale = await getStoredCredential(endpoint, HOST_KEY);
    expect(stale).not.toBeNull();

    const fresh = "c".repeat(64);
    store.set(`leftcar.token.v3.${HOST_KEY}`, fresh);
    store.set(tokenKeyOf(endpoint.host, endpoint.port), fresh);
    await clearStoredCredential(stale!);

    expect(store.get(`leftcar.token.v3.${HOST_KEY}`)).toBe(fresh);
    expect(store.get(tokenKeyOf(endpoint.host, endpoint.port))).toBe(fresh);
  });

  it("rolls identity, endpoint, and alias persistence back together on failure", async () => {
    const endpointKey = tokenKeyOf("192.168.1.5", 7777);
    const identityKey = `leftcar.token.v3.${HOST_KEY}`;
    const recentKey = "leftcar.recent_hosts";
    const previousRecent = JSON.stringify([{ host: "192.168.1.5", port: 7777, lastConnected: 1 }]);
    store.set(endpointKey, TOKEN_64HEX);
    store.set(identityKey, TOKEN_64HEX);
    store.set(recentKey, previousRecent);
    requestMock.mockResolvedValue({ token: "c".repeat(64) });
    vi.mocked(connect).mockResolvedValueOnce({
      request: requestMock,
      close: closeMock,
      whenClosed: closeMock,
      hostKey: HOST_KEY,
    });
    let failed = false;
    vi.mocked(SecureStore.setItemAsync).mockImplementation(async (key, value) => {
      if (key === recentKey && !failed) {
        failed = true;
        throw new Error("recent alias write failed");
      }
      store.set(key, value);
    });

    await expect(
      pairWithHostByCode("192.168.1.5", 7777, "123456"),
    ).rejects.toThrow("recent alias write failed");

    expect(store.get(endpointKey)).toBe(TOKEN_64HEX);
    expect(store.get(identityKey)).toBe(TOKEN_64HEX);
    expect(store.get(recentKey)).toBe(previousRecent);
  });

  it("a cancelled pairing lifetime rolls back credentials persisted before connect", async () => {
    const attempt = createPairingAttempt();
    requestMock.mockResolvedValue({ token: TOKEN_64HEX });
    vi.mocked(connect).mockResolvedValueOnce({
      request: requestMock,
      close: closeMock,
      whenClosed: closeMock,
      hostKey: HOST_KEY,
    });

    await pairWithHostByCode("192.168.1.5", 7777, "123456", { attempt });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe(TOKEN_64HEX);
    expect(store.get(`leftcar.token.v3.${HOST_KEY}`)).toBe(TOKEN_64HEX);

    await attempt.cancel();

    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(store.get(`leftcar.token.v3.${HOST_KEY}`)).toBeUndefined();
    expect(store.get("leftcar.recent_hosts")).toBeUndefined();
  });

  it("getStoredToken_none_returns_null", async () => {
    expect(await getStoredToken({ host: "192.168.1.5", port: 7777 })).toBeNull();
  });

  it("getStoredToken_returns_stored_value", async () => {
    store.set(tokenKeyOf("192.168.1.5", 7777), TOKEN_64HEX);
    expect(await getStoredToken({ host: "192.168.1.5", port: 7777 })).toBe(TOKEN_64HEX);
  });

  it("getStoredToken is scoped to its endpoint — another host reads null", async () => {
    store.set(tokenKeyOf("192.168.1.5", 7777), TOKEN_64HEX);
    expect(await getStoredToken({ host: "192.168.1.9", port: 8888 })).toBeNull();
  });

  it("clearToken_removes", async () => {
    store.set(tokenKeyOf("192.168.1.5", 7777), TOKEN_64HEX);
    await clearToken({ host: "192.168.1.5", port: 7777 });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(await getStoredToken({ host: "192.168.1.5", port: 7777 })).toBeNull();
  });

  it("clearToken removes only the given host's key", async () => {
    store.set(tokenKeyOf("192.168.1.5", 7777), TOKEN_64HEX);
    store.set(tokenKeyOf("192.168.1.9", 8888), "b".repeat(64));
    await clearToken({ host: "192.168.1.5", port: 7777 });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(store.get(tokenKeyOf("192.168.1.9", 8888))).toBe("b".repeat(64));
  });
});

describe("deviceName", () => {
  it("is a sane non-empty string", () => {
    const name = deviceName();
    expect(typeof name).toBe("string");
    expect(name.length).toBeGreaterThan(0);
  });
});

describe("approval-based QR pairing", () => {
  it("cancellation during the approval handshake closes the late client without issuing pair", async () => {
    const attempt = createPairingAttempt();
    const connected = deferred<ReturnType<typeof makeQrClient>>();
    const qrClient = makeQrClient();
    vi.mocked(connect).mockImplementationOnce(() => connected.promise);

    const pending = pairWithHostApproval(makePayload(), { attempt, pollMs: 1 });
    await vi.waitFor(() => expect(connect).toHaveBeenCalledTimes(1));
    await attempt.cancel();
    connected.resolve(qrClient);

    await expect(pending).rejects.toMatchObject({ name: "AbortError" });
    expect(qrClient.request).not.toHaveBeenCalled();
    expect(qrClient.close).toHaveBeenCalledTimes(1);
  });

  it("polls pending until the host completes approval, then stores the token", async () => {
    requestMock
      .mockResolvedValueOnce({ status: "pending" })
      .mockResolvedValueOnce({ status: "pending" })
      .mockResolvedValueOnce({ token: TOKEN_64HEX });

    const onPending = vi.fn();
    const result = await pairWithHostApproval(makePayload(), { pollMs: 1, onPending });

    expect(result).toEqual({ kind: "approved", token: TOKEN_64HEX });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBe(TOKEN_64HEX);
    expect(requestMock).toHaveBeenCalledTimes(3);
    expect(onPending).toHaveBeenCalledTimes(2);
    // 코드는 비워 보낸다 — 승인은 Mac 사용자의 몫이다.
    expect(requestMock).toHaveBeenLastCalledWith("pair", {
      offerId: OFFER_ID,
      secret: OFFER_SECRET,
      code: "",
      deviceId: expect.any(String),
      deviceName: "Android 뷰어 테스트",
    });
  });

  it("returns rejected when the host reports an explicit denial", async () => {
    const { ControlRequestError } = (await import("./control")) as {
      ControlRequestError: new (message: string, kind: string) => Error;
    };
    requestMock.mockRejectedValue(new ControlRequestError("pairing rejected", "remote"));

    const result = await pairWithHostApproval(makePayload(), { pollMs: 1 });

    expect(result).toEqual({ kind: "rejected" });
    expect(store.get("leftcar.token")).toBeUndefined();
  });

  it("keeps polling through an individual request timeout", async () => {
    const { ControlRequestError } = (await import("./control")) as {
      ControlRequestError: new (message: string, kind: string) => Error;
    };
    requestMock
      .mockResolvedValueOnce({ status: "pending" })
      .mockRejectedValueOnce(new ControlRequestError("control request timeout: pair", "timeout"))
      .mockResolvedValueOnce({ token: TOKEN_64HEX });

    const result = await pairWithHostApproval(makePayload(), { pollMs: 1 });

    expect(result).toEqual({ kind: "approved", token: TOKEN_64HEX });
    expect(requestMock).toHaveBeenCalledTimes(3);
  });

  it("surfaces old-host pairing failures so the caller can fall back to the PIN entry", async () => {
    const { ControlRequestError } = (await import("./control")) as {
      ControlRequestError: new (message: string, kind: string) => Error;
    };
    requestMock.mockRejectedValue(new ControlRequestError("pairing failed", "remote"));

    await expect(
      pairWithHostApproval(makePayload(), { pollMs: 1 }),
    ).rejects.toMatchObject({ message: "pairing failed" });
    expect(isPairingUnsupportedError(new Error("pairing failed"))).toBe(true);
    expect(isPairingUnsupportedError(new Error("pairing rejected"))).toBe(false);
  });

  it("times out when approval never arrives", async () => {
    requestMock.mockResolvedValue({ status: "pending" });

    await expect(
      pairWithHostApproval(makePayload(), { pollMs: 1, timeoutMs: 30 }),
    ).rejects.toMatchObject({ message: "leftcar:errPairingApprovalTimeout" });
  });

  it("stops polling when the caller aborts (screen unmounted)", async () => {
    requestMock.mockResolvedValue({ status: "pending" });
    const controller = new AbortController();
    const onPending = vi.fn(() => controller.abort());

    await expect(
      pairWithHostApproval(makePayload(), {
        pollMs: 1,
        signal: controller.signal,
        onPending,
      }),
    ).rejects.toMatchObject({ name: "AbortError" });

    expect(onPending).toHaveBeenCalledTimes(1);
    expect(requestMock).toHaveBeenCalledTimes(1);
  });

  it("rejects immediately when the signal is already aborted", async () => {
    const controller = new AbortController();
    controller.abort();

    await expect(
      pairWithHostApproval(makePayload(), { signal: controller.signal }),
    ).rejects.toMatchObject({ name: "AbortError" });
    expect(connect).not.toHaveBeenCalled();
  });

  it("does not store the token when the caller cancels during the approval wait", async () => {
    // F18: 요청이 끝난 직후(store 전)에도 취소를 검사한다 — 취소가 늦게
    // 도착한 토큰을 저장해 페어링을 되살리면 안 된다.
    let release!: (value: { token: string }) => void;
    requestMock.mockImplementationOnce(
      () =>
        new Promise<{ token: string }>((resolve) => {
          release = resolve;
        }),
    );
    const controller = new AbortController();
    const pending = pairWithHostApproval(makePayload(), {
      pollMs: 1,
      signal: controller.signal,
    });

    await vi.waitFor(() => expect(requestMock).toHaveBeenCalledTimes(1));
    controller.abort();
    release({ token: TOKEN_64HEX });

    await expect(pending).rejects.toMatchObject({ name: "AbortError" });
    expect(store.get(tokenKeyOf("192.168.1.5", 7777))).toBeUndefined();
    expect(closeMock).toHaveBeenCalled();
  });

  it("classifies rejection errors for the caller", () => {
    expect(isPairingRejectedError(new Error("pairing rejected"))).toBe(true);
    expect(isPairingRejectedError(new Error("pairing failed"))).toBe(false);
  });
});
