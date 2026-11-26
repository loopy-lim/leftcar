// 호스트 챌린지-응답 검증 — 룸 DO가 Ed25519 서명을 공개키로 대조한다.
// 호스트의 장기 정체 키(secure_channel::HostIdentity)와 같은 곡선이며
// 릴레이는 개인키를 절대 보관하지 않는다.

import { ed25519 } from "@noble/curves/ed25519.js";

function bytesFromHex(hex: string): Uint8Array | null {
  if (hex.length % 2 !== 0) return null;
  const bytes = new Uint8Array(hex.length / 2);
  for (let index = 0; index < bytes.length; index += 1) {
    const value = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
    if (!Number.isInteger(value) || value < 0 || value > 255) return null;
    bytes[index] = value;
  }
  return bytes;
}

export function verifyHostProof(publicKeyHex: string, message: Uint8Array, signatureHex: string): boolean {
  const publicKey = bytesFromHex(publicKeyHex);
  const signature = bytesFromHex(signatureHex);
  if (publicKey === null || publicKey.length !== 32) return false;
  if (signature === null || signature.length !== 64) return false;
  return ed25519.verify(signature, message, publicKey);
}
