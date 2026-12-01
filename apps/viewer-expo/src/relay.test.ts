import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  getRelayPinnedHostKey,
  getRelayToken,
  relayAddressForHost,
  relayEndpointHostId,
  relayOriginFromAddress,
  setRelayToken,
} from "./relay";
import { isRelayAddress, relayHostId } from "./relay-address";

vi.mock("expo-secure-store", () => ({
  getItemAsync: vi.fn(async (key: string) => store.get(key) ?? null),
  setItemAsync: vi.fn(async (key: string, value: string) => void store.set(key, value)),
  deleteItemAsync: vi.fn(async (key: string) => void store.delete(key)),
}));

const store = new Map<string, string>();

describe("relay address helpers", () => {
  it("detects ws(s) relay addresses", () => {
    expect(isRelayAddress("wss://relay.example/v1/relay/7VNEZZAV")).toBe(true);
    expect(isRelayAddress("ws://192.168.0.7:8787/v1/relay/CCPNPVAS")).toBe(true);
    expect(isRelayAddress("192.168.0.7")).toBe(false);
    expect(isRelayAddress("  wss://relay.example/v1/relay/X ")).toBe(true);
  });

  it("extracts the host id from /v1/relay/<id>", () => {
    expect(relayHostId("wss://relay.example/v1/relay/7VNEZZAV")).toBe("7VNEZZAV");
    expect(relayHostId("wss://relay.example/other")).toBeNull();
  });

  it("round-trips the relay origin and address", () => {
    expect(relayOriginFromAddress("wss://relay.example/v1/relay/7VNEZZAV")).toBe(
      "https://relay.example",
    );
    expect(relayOriginFromAddress("ws://192.168.0.7:8787/v1/relay/X")).toBe(
      "http://192.168.0.7:8787",
    );
    expect(relayAddressForHost("https://relay.example/", "7VNEZZAV")).toBe(
      "wss://relay.example/v1/relay/7VNEZZAV",
    );
    expect(relayAddressForHost("http://192.168.0.7:8787", "X")).toBe(
      "ws://192.168.0.7:8787/v1/relay/X",
    );
  });

  it("falls back to a sanitized key when the address is not canonical", () => {
    expect(relayEndpointHostId("wss://relay.example/v1/relay/AB")).toBe("AB");
    expect(relayEndpointHostId("wss://relay.example/other")).toBe("wss___relay.example_other");
  });
});

describe("relay secure storage", () => {
  beforeEach(() => {
    store.clear();
  });

  it("stores tokens per relay host id", async () => {
    await setRelayToken("7VNEZZAV", "tok-1");
    await expect(getRelayToken("7VNEZZAV")).resolves.toBe("tok-1");
    await expect(getRelayToken("OTHER")).resolves.toBeNull();
  });

  it("stores the pinned host key separately from the token", async () => {
    await expect(getRelayPinnedHostKey("7VNEZZAV")).resolves.toBeNull();
    const { rememberRelayPinnedHostKey } = await import("./relay");
    await rememberRelayPinnedHostKey("7VNEZZAV", "k1");
    await expect(getRelayPinnedHostKey("7VNEZZAV")).resolves.toBe("k1");
    await expect(getRelayToken("7VNEZZAV")).resolves.toBeNull();
  });

});
