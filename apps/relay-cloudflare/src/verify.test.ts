import { describe, expect, it } from "vitest";
import { ed25519 } from "@noble/curves/ed25519.js";
import { verifyHostProof } from "./verify";

const randomBytes = () => crypto.getRandomValues(new Uint8Array(32));

describe("relay host proof", () => {
  it("accepts a genuine Ed25519 signature over the nonce", async () => {
    const secret = randomBytes();
    const publicKey = ed25519.getPublicKey(secret);
    const nonce = randomBytes();
    const signature = ed25519.sign(nonce, secret);
    const toHex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    expect(verifyHostProof(toHex(publicKey), nonce, toHex(signature))).toBe(true);
  });

  it("rejects a signature for another key or nonce", async () => {
    const secret = randomBytes();
    const publicKey = ed25519.getPublicKey(secret);
    const nonce = randomBytes();
    const signature = ed25519.sign(randomBytes(), secret);
    const toHex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    expect(verifyHostProof(toHex(publicKey), nonce, toHex(signature))).toBe(false);
    const otherKey = ed25519.getPublicKey(randomBytes());
    expect(verifyHostProof(toHex(otherKey), nonce, toHex(ed25519.sign(nonce, secret)))).toBe(false);
  });

  it("rejects malformed hex", () => {
    expect(verifyHostProof("zz".repeat(32), new Uint8Array(32), "1a".repeat(64))).toBe(false);
    expect(verifyHostProof("ab".repeat(32), new Uint8Array(32), "1a".repeat(63))).toBe(false);
  });
});
