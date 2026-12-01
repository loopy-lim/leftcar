/**
 * 릴레이 주소 형식(wss://…/v1/relay/<hostId>)의 순수 파서 — 전송 계층 의존이
 * 없어 어느 모듈에서나 (테스트 포함) 부담 없이 쓸 수 있다.
 */

export function isRelayAddress(address: string): boolean {
  return /^wss?:\/\//i.test(address.trim());
}

export function relayHostId(address: string): string | null {
  const match = address.trim().match(/^wss?:\/\/[^/]+\/v1\/relay\/([A-Za-z0-9_-]+)/i);
  return match ? match[1] : null;
}
