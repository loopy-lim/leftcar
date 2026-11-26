// 호스트 ID — 페어링 대신 사용자가 한 번 입력하는 8자리 식별자.
// 0/1/I/L/O/U를 뺀 base32 문자열(혼동 없는 대문자+숫자)로 만든다.

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

export function newHostId(): string {
  const random = crypto.getRandomValues(new Uint8Array(5));
  let value = 0;
  for (const byte of random) value = value * 256 + byte;
  let id = "";
  for (let position = 0; position < 8; position += 1) {
    id = ALPHABET[value % 32] + id;
    value = Math.floor(value / 32);
  }
  return id;
}

export function isValidHostId(id: string): boolean {
  return /^[0123456789ABCDEFGHJKMNPQRSTVWXYZ]{8}$/.test(id);
}

export function isValidPublicKeyHex(key: string): boolean {
  return /^[0-9a-f]{64}$/.test(key);
}
