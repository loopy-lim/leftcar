import { expect, test } from "nsh/test";
import { copy } from "./copy";
import {
  createGuestModel,
  GuestHostKeyMismatch,
  GuestPairRejected,
  GuestTransport,
  GuestUnauthorized,
  type GuestConnector,
  type GuestPairOutcome,
  type GuestStore,
} from "./catalog/guest-model";

const DISPLAYS = [
  { index: 0, name: "Studio Display", width: 2560, height: 1440 },
  { index: 1, name: "Built-in", width: 1920, height: 1080 },
];

const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

interface Harness {
  reads: Record<string, string>;
  writes: Record<string, string>;
  calls: { op: "pair" | "catalog"; code?: string; token?: string }[];
  respond: { pair: (code: string) => GuestPairOutcome; catalog: (token: string) => typeof DISPLAYS };
  model: ReturnType<typeof createGuestModel>;
}

function harness(stored: Record<string, string> = {}): Harness {
  const reads = { ...stored };
  const writes: Record<string, string> = {};
  const calls: Harness["calls"] = [];
  const harness = {} as Harness;
  const store: GuestStore = {
    read: async (key) => (key in reads ? reads[key] : null),
    write: async (key, value) => {
      writes[key] = value;
      reads[key] = value;
    },
  };
  const connector: GuestConnector = {
    pair: async (code) => {
      calls.push({ op: "pair", code });
      return harness.respond.pair(code);
    },
    catalog: async (token) => {
      calls.push({ op: "catalog", token });
      return harness.respond.catalog(token);
    },
  };
  harness.reads = reads;
  harness.writes = writes;
  harness.calls = calls;
  harness.respond = {
    pair: (code) => (code === "123456" ? { status: "token", token: "t-ok", hostKey: "hk-1" } : Promise.reject(new GuestPairRejected()) as unknown as GuestPairOutcome),
    catalog: () => DISPLAYS,
  };
  harness.model = createGuestModel(
    () => copy.ko.viewer.deviceLabel,
    () => "failure",
    () => copy.ko.guest.hostKeyResetNotice,
    { connector, store, pollMs: 1 },
  );
  return harness;
}

test("boots to the code phase when nothing is stored", async () => {
  const app = harness();
  await settle();
  expect(app.model.phase().kind).toBe("code");
  expect(app.calls).toEqual([]);
});

test("boots straight to the catalog when a token is stored", async () => {
  const app = harness({ "leftcar.token": "t-ok", "leftcar.hostKey": "hk-1" });
  await settle();
  expect(app.model.phase().kind).toBe("ready");
  expect(app.model.displays()).toEqual(DISPLAYS);
  expect(app.calls).toEqual([{ op: "catalog", token: "t-ok" }]);
});

test("a six-digit code pairs, stores token and host key, then connects", async () => {
  const app = harness();
  await settle();
  app.model.setCode("123456");
  app.model.submit();
  expect(app.model.phase().kind).toBe("pairing");
  await settle();
  expect(app.model.phase().kind).toBe("ready");
  expect(app.model.displays()).toEqual(DISPLAYS);
  expect(app.writes["leftcar.token"]).toBe("t-ok");
  expect(app.writes["leftcar.hostKey"]).toBe("hk-1");
  expect(app.calls[0].op).toBe("pair");
  expect(app.calls[1]).toEqual({ op: "catalog", token: "t-ok" });
});

test("pending pairing polls until the host approves", async () => {
  const app = harness();
  await settle();
  let answered = false;
  app.respond.pair = (code) => {
    if (code !== "123456") return Promise.reject(new GuestPairRejected()) as unknown as GuestPairOutcome;
    if (answered) return { status: "token", token: "t-ok", hostKey: "hk-1" };
    answered = true;
    return { status: "pending" };
  };
  app.model.setCode("123456");
  app.model.submit();
  await settle();
  expect(app.model.phase().kind).toBe("pending");
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(app.model.phase().kind).toBe("ready");
  expect(app.calls.filter((call) => call.op === "pair").length).toBe(2);
});

test("a rejected code stays on the code phase with a notice", async () => {
  const app = harness();
  await settle();
  app.model.setCode("000000");
  app.model.submit();
  await settle();
  expect(app.model.phase().kind).toBe("code");
  expect(app.model.notice()).toBe("failure");
  expect(app.writes["leftcar.token"]).toBe(undefined);
});

test("a short code never reaches the connector", async () => {
  const app = harness();
  await settle();
  app.model.setCode("123");
  app.model.submit();
  expect(app.calls).toEqual([]);
});

test("unauthorized catalog clears the stored token and asks for a code", async () => {
  const app = harness({ "leftcar.token": "t-expired", "leftcar.hostKey": "hk-1" });
  app.respond.catalog = () => {
    throw new GuestUnauthorized();
  };
  await settle();
  expect(app.model.phase().kind).toBe("code");
  expect(app.writes["leftcar.token"]).toBe("");
});

test("a host key change clears both stored values with the reset notice", async () => {
  const app = harness({ "leftcar.token": "t-ok", "leftcar.hostKey": "hk-old" });
  app.respond.catalog = () => {
    throw new GuestHostKeyMismatch();
  };
  await settle();
  expect(app.model.phase().kind).toBe("code");
  expect(app.model.notice()).toBe(copy.ko.guest.hostKeyResetNotice);
  expect(app.writes["leftcar.token"]).toBe("");
  expect(app.writes["leftcar.hostKey"]).toBe("");
});

test("a transport failure lands on the failed phase and retry reconnects", async () => {
  const app = harness({ "leftcar.token": "t-ok" });
  let failing = true;
  app.respond.catalog = () => {
    if (failing) {
      failing = false;
      throw new GuestTransport("timeout");
    }
    return DISPLAYS;
  };
  await settle();
  expect(app.model.phase()).toEqual({ kind: "failed", message: "failure" });
  app.model.retry();
  await settle();
  expect(app.model.phase().kind).toBe("ready");
  expect(app.model.displays()).toEqual(DISPLAYS);
});

test("refresh re-reads the catalog while ready", async () => {
  const app = harness({ "leftcar.token": "t-ok" });
  await settle();
  expect(app.model.phase().kind).toBe("ready");
  app.respond.catalog = () => [DISPLAYS[0]];
  app.model.refresh();
  await settle();
  expect(app.model.busy()).toBe(false);
  expect(app.model.displays()).toEqual([DISPLAYS[0]]);
});
