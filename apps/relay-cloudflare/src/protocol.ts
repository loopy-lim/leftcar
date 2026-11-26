// 릴레이 회선 규약 — 호스트·룸 DO·뷰어가 공유하는 프레이밍.
//
// 제어 프로토콜(개행 JSON)은 바이트를 바꾸지 않고 그대로 흐른다. 릴레이가
// 새로 정의하는 것은 두 가지다:
//   - 텍스트 프레임 = 릴레이 제어 JSON(인증·조인·핑)
//   - 바이너리 프레임 = 호스트 쪽 1바이트 슬롯 접두 + 페이로드,
//     뷰어 쪽은 순수 페이로드(슬롯은 DO가 붙인다).
//
// 문서: docs/03 §transport bake-off, apps/relay-cloudflare/README.md.

export const MAX_SLOT = 255;

export type RelayControl =
  | { type: "challenge"; nonce: string }
  | { type: "hello"; name: string; signature: string }
  | { type: "ready"; hostId: string; name: string }
  | { type: "join"; slot: number }
  | { type: "leave"; slot: number }
  | { type: "ping" }
  | { type: "pong" }
  | { type: "error"; code: string };

interface ControlField {
  type: string;
  nonce?: unknown;
  name?: unknown;
  signature?: unknown;
  hostId?: unknown;
  slot?: unknown;
  code?: unknown;
}

function slotNumber(value: unknown): number | null {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 0 || value > MAX_SLOT) return null;
  return value;
}

function hexString(value: unknown, bytes: number): string | null {
  if (typeof value !== "string" || value.length !== bytes * 2 || !/^[0-9a-f]+$/.test(value)) return null;
  return value;
}

export function parseRelayControl(raw: string): RelayControl | null {
  let parsed: ControlField;
  try {
    parsed = JSON.parse(raw) as ControlField;
  } catch {
    return null;
  }
  if (typeof parsed !== "object" || parsed === null) return null;
  switch (parsed.type) {
    case "challenge": {
      const nonce = hexString(parsed.nonce, 32);
      return nonce === null ? null : { type: "challenge", nonce };
    }
    case "hello": {
      const signature = hexString(parsed.signature, 64);
      const name = typeof parsed.name === "string" && parsed.name.length <= 64 ? parsed.name : "";
      return signature === null ? null : { type: "hello", name, signature };
    }
    case "ready": {
      if (typeof parsed.hostId !== "string" || typeof parsed.name !== "string") return null;
      return { type: "ready", hostId: parsed.hostId, name: parsed.name };
    }
    case "join":
    case "leave": {
      const slot = slotNumber(parsed.slot);
      return slot === null ? null : { type: parsed.type, slot };
    }
    case "ping":
    case "pong":
      return { type: parsed.type };
    case "error":
      return typeof parsed.code === "string" ? { type: "error", code: parsed.code } : null;
    default:
      return null;
  }
}

export function encodeSlotFrame(slot: number, payload: Uint8Array): Uint8Array {
  const frame = new Uint8Array(payload.length + 1);
  frame[0] = slot;
  frame.set(payload, 1);
  return frame;
}

export function decodeSlotFrame(frame: Uint8Array): { slot: number; payload: Uint8Array } | null {
  if (frame.length < 1) return null;
  const slot = frame[0];
  if (!Number.isInteger(slot) || slot < 0 || slot > MAX_SLOT) return null;
  return { slot, payload: frame.subarray(1) };
}
