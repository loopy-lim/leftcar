import { describe, expect, it } from "vitest";
import { isValidHostId, isValidPublicKeyHex, newHostId } from "./ids";
import { decodeSlotFrame, encodeSlotFrame, parseRelayControl } from "./protocol";

describe("relay ids", () => {
  it("issues 8-char ids from the confusion-free alphabet", () => {
    for (let attempt = 0; attempt < 100; attempt += 1) {
      const id = newHostId();
      expect(id).toMatch(/^[0123456789ABCDEFGHJKMNPQRSTVWXYZ]{8}$/);
    }
  });

  it("accepts only well-formed host ids", () => {
    expect(isValidHostId("7QK2M9AB")).toBe(true);
    expect(isValidHostId("0V5N3M8R")).toBe(true);
    expect(isValidHostId("7qk2m9ab")).toBe(false);
    expect(isValidHostId("1ILOU8Z9")).toBe(false);
    expect(isValidHostId("7QK2M9A")).toBe(false);
    expect(isValidHostId("7QK2M9ABC")).toBe(false);
    expect(isValidHostId("")).toBe(false);
  });

  it("accepts only lowercase 32-byte hex keys", () => {
    expect(isValidPublicKeyHex("ab".repeat(32))).toBe(true);
    expect(isValidPublicKeyHex("AB".repeat(32))).toBe(false);
    expect(isValidPublicKeyHex("zz".repeat(32))).toBe(false);
    expect(isValidPublicKeyHex("ab".repeat(31))).toBe(false);
  });
});

describe("relay control framing", () => {
  it("round-trips slot frames", () => {
    const payload = new TextEncoder().encode('{"e":"sealed"}');
    const frame = encodeSlotFrame(7, payload);
    const decoded = decodeSlotFrame(frame);
    expect(decoded).toEqual({ slot: 7, payload });
  });

  it("rejects empty frames", () => {
    expect(decodeSlotFrame(new Uint8Array(0))).toBeNull();
  });

  it("keeps slot 0 distinct from missing slots", () => {
    const decoded = decodeSlotFrame(encodeSlotFrame(0, new Uint8Array([10, 20])));
    expect(decoded?.slot).toBe(0);
    expect(Array.from(decoded?.payload ?? [])).toEqual([10, 20]);
  });
});

describe("relay control messages", () => {
  it("parses a challenge with a 32-byte nonce", () => {
    const nonce = "0f".repeat(32);
    expect(parseRelayControl(`{"type":"challenge","nonce":"${nonce}"}`)).toEqual({ type: "challenge", nonce });
  });

  it("rejects a malformed nonce", () => {
    expect(parseRelayControl('{"type":"challenge","nonce":"short"}')).toBeNull();
  });

  const signature = "1a".repeat(64);

  it("parses hello with signature and clamps the name", () => {
    const message = parseRelayControl(`{"type":"hello","name":"MacBook","signature":"${signature}"}`);
    expect(message).toEqual({ type: "hello", name: "MacBook", signature });
  });

  it("ignores retired enrollment fields without rejecting a signed hello", () => {
    const message = parseRelayControl(`{"type":"hello","name":"n","signature":"${signature}","account":"legacy-host","enroll":"AB2DEFGH"}`);
    expect(message).toEqual({ type: "hello", name: "n", signature });
  });

  it("rejects hello without a 64-byte signature", () => {
    expect(parseRelayControl('{"type":"hello","name":"x","signature":"12"}')).toBeNull();
  });

  it("parses join and leave slots in range", () => {
    expect(parseRelayControl('{"type":"join","slot":0}')).toEqual({ type: "join", slot: 0 });
    expect(parseRelayControl('{"type":"leave","slot":255}')).toEqual({ type: "leave", slot: 255 });
    expect(parseRelayControl('{"type":"join","slot":256}')).toBeNull();
    expect(parseRelayControl('{"type":"join","slot":-1}')).toBeNull();
    expect(parseRelayControl('{"type":"join","slot":"3"}')).toBeNull();
  });

  it("rejects unknown types and non-JSON", () => {
    expect(parseRelayControl('{"type":"reset","slot":1}')).toBeNull();
    expect(parseRelayControl("not json")).toBeNull();
    expect(parseRelayControl('{"type":"ping"}')).toEqual({ type: "ping" });
  });
});
