import { expect, test } from "nsh/test";
import { errorKind, isRelayAddress, parseResponseLine, requestEnvelope } from "./catalog/control-client";

test("ws/wss addresses select the relay transport", () => {
  expect(isRelayAddress("wss://leftcar.ll3.kr/v1/relay/7QK2M9AB")).toBe(true);
  expect(isRelayAddress("ws://192.168.0.7:8787/v1/relay/7QK2M9AB")).toBe(true);
  expect(isRelayAddress("192.168.0.7")).toBe(false);
  expect(isRelayAddress("192.168.0.7:7777")).toBe(false);
});

test("request envelopes carry the token only when paired", () => {
  expect(requestEnvelope("getCatalog", {}, null)).toBe('{"command":"getCatalog","args":{}}');
  expect(requestEnvelope("pair", { code: "123456" }, null)).toBe('{"command":"pair","args":{"code":"123456"}}');
  expect(requestEnvelope("getCatalog", {}, "abc")).toBe('{"command":"getCatalog","args":{},"token":"abc"}');
});

test("response lines parse ok answers and error answers", () => {
  expect(parseResponseLine('{"ok":true,"result":{"token":"x"}}')).toEqual({ ok: true, result: { token: "x" } });
  expect(parseResponseLine('{"ok":false,"error":"unauthorized"}')).toEqual({ ok: false, error: "unauthorized" });
  expect(parseResponseLine('{"ok":false}')).toEqual({ ok: false, error: "request failed" });
});

test("malformed responses are transport failures", () => {
  for (const broken of ["null", "[]", "{", '{"ok":1}']) {
    expect(() => parseResponseLine(broken)).toThrow("malformed control response");
  }
});

test("only the unauthorized error maps to the unauthorized kind", () => {
  expect(errorKind("unauthorized")).toBe("unauthorized");
  expect(errorKind("pairing rejected")).toBe("transport");
  expect(errorKind("request failed")).toBe("transport");
});
