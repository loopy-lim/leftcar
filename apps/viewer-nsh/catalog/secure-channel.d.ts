export const SIG_CONTEXT = "leftcar-ctrl-v1";
export const HANDSHAKE_INFO = "leftcar/control/v1";
export const COUNTER_LEN = 8;
export const TAG_LEN = 16;
export const MAX_PLAINTEXT = 16 * 1024 * 1024;

export type RandomSource = (length: number) => Uint8Array;
export function setRandomSource(source: RandomSource | null): void;
export function randomBytes(length: number): Uint8Array;
export function bytesToBase64Url(bytes: Uint8Array): string;
export function base64UrlToBytes(encoded: string): Uint8Array;
export function toHex(bytes: Uint8Array): string;
export function hexToBytes(hex: string): Uint8Array;

export interface ClientHello {
  nc: Uint8Array;
  xk: Uint8Array;
}

export interface ServerHello {
  ns: Uint8Array;
  xk: Uint8Array;
  spk: Uint8Array;
  sig: Uint8Array;
}

export interface SessionKeys {
  c2s: Uint8Array;
  s2c: Uint8Array;
}

export interface HandshakeResult {
  keys: SessionKeys;
  spk: Uint8Array;
}

export function createClientHello(): { hello: ClientHello; secret: Uint8Array };
export function encodeClientHello(hello: ClientHello): string;
export function parseServerHello(line: string): ServerHello;
export function signedTranscript(
  nc: Uint8Array,
  ns: Uint8Array,
  xkC: Uint8Array,
  xkS: Uint8Array,
  spk: Uint8Array,
): Uint8Array;
export function clientFinish(
  clientSecret: Uint8Array,
  client: ClientHello,
  server: ServerHello,
  pinnedHostKey: Uint8Array | null,
): HandshakeResult;
export function deriveKeys(shared: Uint8Array, nc: Uint8Array, ns: Uint8Array): SessionKeys;

export class StreamSealer {
  constructor(key: Uint8Array);
  seal(plaintext: Uint8Array): Uint8Array;
  open(frame: Uint8Array): Uint8Array;
}

export function sealedLine(frame: Uint8Array): string;
export function parseSealedLine(line: string): Uint8Array | null;
