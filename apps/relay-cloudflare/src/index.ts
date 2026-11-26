// Leftcar 릴레이 — Cloudflare Workers(Hono) + 룸 Durable Object + D1.
//
// 라우트:
//   GET /v1/host?key=<공개키 hex>   호스트 WSS(챌린지-서명 인증)
//   GET /v1/relay/:hostId           뷰어 WSS(호스트 룸으로 중계)
//   GET /v1/hosts/:hostId           presence(온라인 여부·이름)
//   GET /healthz                    생존 확인
//
// 릴레이는 제어 프로토콜의 암호문만 운반한다 — End-to-End 키 협상과 페어링
// 검증은 호스트·뷰어 양 끝에서 그대로 일어난다(docs/07 §신뢰 경계).

import { Hono } from "hono";
import { isValidHostId, isValidPublicKeyHex } from "./ids";
import type { Env } from "./room";
import { HostRoom } from "./room";

export { HostRoom };

const app = new Hono<{ Bindings: Env }>();

app.get("/healthz", (context) => context.json({ ok: true }));

app.get("/v1/host", (context) => {
  const key = context.req.query("key") ?? "";
  if (!isValidPublicKeyHex(key)) return context.json({ error: "bad_key" }, 400);
  const url = new URL(`/host?key=${encodeURIComponent(key)}`, context.req.url);
  return context.env.ROOM.get(context.env.ROOM.idFromName(key)).fetch(new Request(url, context.req.raw));
});

app.get("/v1/relay/:id", async (context) => {
  const hostId = context.req.param("id");
  if (!isValidHostId(hostId)) return context.json({ error: "unknown_host" }, 404);
  const row = await context.env.DB.prepare("SELECT pubkey FROM hosts WHERE id = ?1").bind(hostId).first<{ pubkey: string }>();
  if (row === null) return context.json({ error: "unknown_host" }, 404);
  const url = new URL("/viewer", context.req.url);
  return context.env.ROOM.get(context.env.ROOM.idFromName(row.pubkey)).fetch(new Request(url, context.req.raw));
});

app.get("/v1/hosts/:id", async (context) => {
  const hostId = context.req.param("id");
  if (!isValidHostId(hostId)) return context.json({ error: "unknown_host" }, 404);
  const row = await context.env.DB.prepare("SELECT id, name, pubkey FROM hosts WHERE id = ?1").bind(hostId).first<{ id: string; name: string; pubkey: string }>();
  if (row === null) return context.json({ error: "unknown_host" }, 404);
  const status = await context.env.ROOM.get(context.env.ROOM.idFromName(row.pubkey)).fetch(new URL("/status", context.req.url));
  const online = (await status.json<{ online?: unknown }>()).online === true;
  return context.json({ id: row.id, name: row.name, online });
});

app.notFound((context) => context.json({ error: "not_found" }, 404));

export default app;
