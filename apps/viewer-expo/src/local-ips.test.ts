import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  modules: {} as Record<string, unknown>,
  getLocalIpv4Addresses: vi.fn<() => Promise<unknown>>(),
}));

vi.mock("react-native", () => ({
  NativeModules: native.modules,
}));

import { readLocalIpv4Addresses } from "./local-ips";

const launcher = () => ({ getLocalIpv4Addresses: native.getLocalIpv4Addresses });

describe("readLocalIpv4Addresses", () => {
  beforeEach(() => {
    native.modules.StreamLauncher = launcher();
  });

  afterEach(() => {
    vi.resetAllMocks();
  });

  it("returns the physical LAN addresses used to order host routes", async () => {
    native.getLocalIpv4Addresses.mockResolvedValue(["192.168.0.12", "10.0.0.9"]);

    await expect(readLocalIpv4Addresses()).resolves.toEqual(["192.168.0.12", "10.0.0.9"]);
    expect(native.getLocalIpv4Addresses).toHaveBeenCalledTimes(1);
  });

  it("keeps only non-empty strings from the native reader", async () => {
    native.getLocalIpv4Addresses.mockResolvedValue([
      "192.168.0.12",
      "",
      21,
      null,
      "100.65.75.77",
    ]);

    await expect(readLocalIpv4Addresses()).resolves.toEqual(["192.168.0.12", "100.65.75.77"]);
  });

  it("yields no addresses when the reader is missing, fails, or returns a non-list", async () => {
    delete native.modules.StreamLauncher;
    await expect(readLocalIpv4Addresses()).resolves.toEqual([]);

    native.modules.StreamLauncher = {};
    await expect(readLocalIpv4Addresses()).resolves.toEqual([]);

    native.modules.StreamLauncher = launcher();
    native.getLocalIpv4Addresses.mockRejectedValue(new Error("interface enumeration failed"));
    await expect(readLocalIpv4Addresses()).resolves.toEqual([]);

    native.getLocalIpv4Addresses.mockResolvedValue("192.168.0.12");
    await expect(readLocalIpv4Addresses()).resolves.toEqual([]);
  });
});
