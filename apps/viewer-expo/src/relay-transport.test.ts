import { beforeEach, describe, expect, it, vi } from "vitest";
import { ed25519, x25519 } from "@noble/curves/ed25519";
import {
  base64UrlToBytes,
  bytesToBase64Url,
  deriveKeys,
  parseSealedLine,
  sealedLine,
  signedTranscript,
  StreamSealer,
} from "./secure-channel";
vi.mock("react-native-tcp-socket", () => ({
  default: {
    createConnection() {
      throw new Error("TCP sockets are not used by the relay transport");
    },
  },
}));

import { connectRelay } from "./control";

/**
 * 릴레이 웹소켓 전송 계층: 첫 텍스트 프레임(ready/error) 소진, 이후 바이너리
 * 프레임 ↔ TCP 청크 변환, 봉인 라인 왕복까지 FakeWebSocket으로 검증한다.
 */

interface SentFrame {
  payload: Uint8Array;
}

class FakeWebSocket {
  static instances: FakeWebSocket[] = [];
  binaryType: string = "blob";
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onerror: (() => void) | null = null;
  onclose: (() => void) | null = null;
  readonly url: string;
  sent: SentFrame[] = [];
  closed = false;

  constructor(url: string) {
    this.url = url;
    FakeWebSocket.instances.push(this);
  }

  send(payload: Uint8Array): void {
    this.sent.push({ payload });
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    queueMicrotask(() => this.onclose?.());
  }

  serverText(text: string): void {
    this.onmessage?.({ data: text });
  }

  serverBinary(bytes: Uint8Array): void {
    this.onmessage?.({ data: bytes.slice().buffer });
  }
}

const enc = new TextEncoder();
const dec = new TextDecoder();

function b64u(bytes: Uint8Array): string {
  return bytesToBase64Url(bytes);
}

interface ScriptedServer {
  serverKeys: { c2s: Uint8Array; s2c: Uint8Array };
  spkB64: string;
}

/** ClientHello(첫 바이너리 프레임)를 읽어 ServerHello를 바이너리로 되돌려준다. */
async function handshakeAsRelayServer(socket: FakeWebSocket): Promise<ScriptedServer> {
  const hello = JSON.parse(dec.decode(socket.sent[0].payload).trim()) as {
    nc: string;
    xk: string;
  };
  const nc = base64UrlToBytes(hello.nc);
  const clientXk = base64UrlToBytes(hello.xk);
  const serverSecret = new Uint8Array(32).fill(11);
  const serverXk = x25519.getPublicKey(serverSecret);
  const serverSeed = new Uint8Array(32).fill(12);
  const spk = ed25519.getPublicKey(serverSeed);
  const ns = new Uint8Array(32).fill(13);
  const sig = ed25519.sign(signedTranscript(nc, ns, clientXk, serverXk, spk), serverSeed);
  socket.serverBinary(
    enc.encode(
      `${JSON.stringify({
        v: 1,
        hello: "s",
        ns: b64u(ns),
        xk: b64u(serverXk),
        spk: b64u(spk),
        sig: b64u(sig),
      })}\n`,
    ),
  );
  await vi.waitFor(() => expect(socket.sent.length).toBeGreaterThanOrEqual(2));
  const confirm = parseSealedLine(dec.decode(socket.sent[1].payload).trim());
  const shared = x25519.getSharedSecret(serverSecret, clientXk);
  const serverKeys = deriveKeys(shared, nc, ns);
  const plaintext = new StreamSealer(serverKeys.c2s).open(confirm as Uint8Array);
  expect(JSON.parse(dec.decode(plaintext))).toEqual({ hello: "ok", nc: hello.nc });
  return { serverKeys, spkB64: b64u(spk) };
}

describe("connectRelay", () => {
  beforeEach(() => {
    FakeWebSocket.instances = [];
    vi.stubGlobal("WebSocket", FakeWebSocket as unknown as typeof WebSocket);
    return () => vi.unstubAllGlobals();
  });

  const address = "wss://relay.example/v1/relay/7VNEZZAV";

  function lastSocket(): FakeWebSocket {
    return FakeWebSocket.instances[FakeWebSocket.instances.length - 1];
  }

  it("rejects the error prelude with the offline reason", async () => {
    const pending = connectRelay(address);
    const socket = lastSocket();
    socket.serverText(JSON.stringify({ type: "error", code: "host_offline" }));
    await expect(pending).rejects.toMatchObject({ kind: "transport" });
    await expect(pending).rejects.toThrow(/relay host is offline/);
    expect(socket.closed).toBe(true);
  });

  it("rejects a malformed prelude as a connection failure", async () => {
    const pending = connectRelay(address);
    lastSocket().serverText("not json");
    await expect(pending).rejects.toMatchObject({ kind: "transport" });
    await expect(pending).rejects.toThrow(/relay connection failed/);
  });

  it("handshakes after the ready prelude and seals requests over binary frames", async () => {
    const pending = connectRelay(address, 5000, async () => "relay-token");
    const socket = lastSocket();
    socket.serverText(JSON.stringify({ type: "ready" }));
    const server = await handshakeAsRelayServer(socket);
    const client = await pending;
    expect(client.hostKey).toBe(server.spkB64);

    const request = client.request<{ displays: number[] }>("getCatalog", {});
    await vi.waitFor(() => expect(socket.sent.length).toBeGreaterThanOrEqual(3));
    const tx = new StreamSealer(server.serverKeys.s2c);
    socket.serverBinary(
      enc.encode(
        `${sealedLine(tx.seal(enc.encode(JSON.stringify({ ok: true, result: { displays: [1] } }))))}\n`,
      ),
    );
    await expect(request).resolves.toEqual({ displays: [1] });
    // 쓰기도 전부 바이너리 프레임 — 릴레이 서버가 텍스트 프레임을 거절한다.
    expect(socket.sent.every((frame) => frame.payload instanceof Uint8Array)).toBe(true);

    let closed = false;
    client.whenClosed(() => {
      closed = true;
    });
    socket.close();
    await vi.waitFor(() => expect(closed).toBe(true));
  });
});
