// 룸 Durable Object — 호스트당 하나. `idFromName(공개키 hex)`로 만들어진다.
//
// 역할은 세 가지다:
//   1. 호스트 인증: 최초 접속에서 D1에 공개키→호스트 ID를 등록하고, 이후
//      매 연결마다 챌린지-서명으로 정체를 확인한다(방 스쿼팅 방지).
//   2. 뷰어 멀티플렉싱: 뷰어 WebSocket마다 슬롯 번호를 붙여 호스트에게
//      join/leave를 알리고, 호스트로부터 온 프레임은 슬롯 접두로 분배한다.
//   3. 바이트 중계: 그 외 모든 바이너리 프레임은 양방향으로 그대로 흘린다.
//      제어 프로토콜의 E2E 암호화 때문에 릴레이는 평문을 볼 수 없다.

import { newHostId } from "./ids";
import { decodeSlotFrame, encodeSlotFrame, parseRelayControl } from "./protocol";
import { verifyHostProof } from "./verify";

export interface Env {
  ROOM: DurableObjectNamespace;
  DB: D1Database;
}

interface HostSession {
  socket: WebSocket;
  publicKeyHex: string;
}

export class HostRoom {
  private readonly state: DurableObjectState;
  private readonly env: Env;
  private host: HostSession | null = null;
  private candidate: HostSession | null = null;
  private readonly viewers = new Map<number, WebSocket>();
  private nextSlot = 0;

  constructor(state: DurableObjectState, env: Env) {
    this.state = state;
    this.env = env;
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/status") return this.status();
    if (url.pathname === "/host" && request.headers.get("Upgrade") === "websocket") return this.acceptHost(url, request);
    if (url.pathname === "/viewer" && request.headers.get("Upgrade") === "websocket") return this.acceptViewer();
    return new Response(JSON.stringify({ error: "not_found" }), { status: 404 });
  }

  private status(): Response {
    return new Response(JSON.stringify({ online: this.host !== null }), { headers: { "content-type": "application/json" } });
  }

  private acceptHost(url: URL, request: Request): Response {
    // DO 이름 자체가 공개키다 — Worker는 idFromName(공개키)으로 라우팅하고,
    // 여기서는 요청의 키가 룸의 이름과 일치하는지만 대조한다.
    const name = this.state.id.name;
    const key = url.searchParams.get("key") ?? "";
    if (typeof name !== "string" || key !== name) {
      return new Response(JSON.stringify({ error: "bad_key" }), { status: 403 });
    }
    void request;
    const pair = new WebSocketPair();
    const server = pair[1];
    server.accept();
    this.candidate?.socket.close(4001, "replaced");
    this.candidate = { socket: server, publicKeyHex: key };
    const nonce = crypto.getRandomValues(new Uint8Array(32));
    const nonceHex = Array.from(nonce, (byte) => byte.toString(16).padStart(2, "0")).join("");
    this.state.waitUntil(
      (async () => {
        const pending = new Uint8Array(nonce);
        server.addEventListener("message", (event) => this.onCandidateMessage(server, key, pending, event));
        server.addEventListener("close", () => {
          if (this.candidate?.socket === server) this.candidate = null;
        });
        server.send(JSON.stringify({ type: "challenge", nonce: nonceHex }));
      })(),
    );
    return new Response(null, { status: 101, webSocket: pair[0] });
  }

  private onCandidateMessage(server: WebSocket, publicKeyHex: string, nonce: Uint8Array, event: MessageEvent): void {
    if (this.candidate?.socket !== server || typeof event.data !== "string") return;
    const message = parseRelayControl(event.data);
    if (message === null || message.type !== "hello") {
      server.close(4003, "auth failed");
      this.candidate = null;
      return;
    }
    if (!verifyHostProof(publicKeyHex, nonce, message.signature)) {
      server.close(4003, "auth failed");
      this.candidate = null;
      return;
    }
    this.upgradeCandidateToHost(server, publicKeyHex, message.name).catch((cause: unknown) => {
      server.close(1011, `registration failed: ${cause instanceof Error ? cause.message : "unknown"}`);
      if (this.candidate?.socket === server) this.candidate = null;
    });
  }

  private async upgradeCandidateToHost(server: WebSocket, publicKeyHex: string, name: string): Promise<void> {
    const now = Date.now();
    for (let attempt = 0; attempt < 5; attempt += 1) {
      const id = newHostId();
      try {
        await this.env.DB.prepare(
          `INSERT INTO hosts (id, pubkey, name, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?4)
           ON CONFLICT(pubkey) DO UPDATE SET name = ?3, updated_at = ?4`,
        )
          .bind(id, publicKeyHex, name, now)
          .run();
      } catch (cause) {
        // 호스트 ID 충돌(다른 공개키가 같은 ID 선점)이면 다시 뽑는다.
        if (!(cause instanceof Error) || !/UNIQUE|PRIMARY KEY/i.test(cause.message)) throw cause;
        continue;
      }
      const row = await this.env.DB.prepare("SELECT id, name FROM hosts WHERE pubkey = ?1").bind(publicKeyHex).first<{ id: string; name: string }>();
      if (row === null) throw new Error("registration disappeared");
      this.candidate = null;
      this.host?.socket.close(4001, "replaced");
      this.host = { socket: server, publicKeyHex };
      server.addEventListener("message", (event) => this.onHostMessage(event));
      server.addEventListener("close", () => this.onHostClose(server));
      server.send(JSON.stringify({ type: "ready", hostId: row.id, name: row.name }));
      return;
    }
    throw new Error("host id collision exhausted retries");
  }

  private acceptViewer(): Response {
    const pair = new WebSocketPair();
    const server = pair[1];
    if (this.host === null || this.nextSlot > 255) {
      server.accept();
      server.send(JSON.stringify({ type: "error", code: this.host === null ? "host_offline" : "relay_full" }));
      server.close(this.host === null ? 4404 : 1013, this.host === null ? "host offline" : "relay full");
      return new Response(null, { status: 101, webSocket: pair[0] });
    }
    const slot = this.nextSlot;
    this.nextSlot += 1;
    const host = this.host.socket;
    this.viewers.set(slot, server);
    server.accept();
    this.state.waitUntil(
      (async () => {
        server.addEventListener("message", (event) => this.onViewerMessage(slot, event));
        server.addEventListener("close", () => {
          this.viewers.delete(slot);
          if (this.host !== null) this.host.socket.send(JSON.stringify({ type: "leave", slot }));
        });
        server.send(JSON.stringify({ type: "ready" }));
        host.send(JSON.stringify({ type: "join", slot }));
      })(),
    );
    return new Response(null, { status: 101, webSocket: pair[0] });
  }

  private onViewerMessage(slot: number, event: MessageEvent): void {
    if (this.host === null || typeof event.data === "string") return;
    const payload = event.data instanceof ArrayBuffer ? new Uint8Array(event.data) : new Uint8Array();
    this.host.socket.send(encodeSlotFrame(slot, payload));
  }

  private onHostMessage(event: MessageEvent): void {
    if (this.host === null) return;
    if (typeof event.data === "string") {
      const message = parseRelayControl(event.data);
      if (message === null) return;
      if (message.type === "leave") this.dropViewer(message.slot, 1011, "host ended session");
      else if (message.type === "ping") this.host.socket.send(JSON.stringify({ type: "pong" }));
      return;
    }
    const frame = event.data instanceof ArrayBuffer ? new Uint8Array(event.data) : new Uint8Array();
    const decoded = decodeSlotFrame(frame);
    if (decoded === null) return;
    this.viewers.get(decoded.slot)?.send(decoded.payload);
  }

  private dropViewer(slot: number, code: number, reason: string): void {
    const viewer = this.viewers.get(slot);
    this.viewers.delete(slot);
    if (viewer !== undefined) viewer.close(code, reason);
  }

  private onHostClose(server: WebSocket): void {
    if (this.host?.socket === server) this.host = null;
    if (this.candidate?.socket === server) this.candidate = null;
    for (const [slot] of this.viewers) this.dropViewer(slot, 1011, "host relay disconnected");
  }
}
