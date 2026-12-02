import { describe, expect, it } from "vitest";
import { transportBadgeLabel } from "./transport-label";

describe("media route labels", () => {
  it.each([
    ["usb", "USB"], ["udp", "네트워크 (UDP)"], ["tcp", "네트워크 (TCP)"],
    ["adbTcp", "ADB"], ["unknown", "—"],
  ])("labels %s without inferring the physical network interface", (route, label) => {
    expect(transportBadgeLabel(route, "네트워크")).toBe(label);
  });
});
