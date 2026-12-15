import { open, test } from "nsh/test";

function createMockViewerModules(options?: {
  recent?: Array<{
    name: string;
    host: string;
    port: number;
    lastConnectedMs: number;
    aliases: string[];
  }>;
  unauthorized?: boolean;
  sentTexts?: string[];
  sentKeys?: Array<{ code: number; meta: number; down: boolean }>;
}) {
  let recent = [...(options?.recent ?? [])];
  let unauthorized = Boolean(options?.unauthorized);
  const sentTexts = options?.sentTexts ?? [];
  const sentKeys = options?.sentKeys ?? [];

  return {
    "leftcar-viewer-native": {
      "ViewerCore.nearby": async () => [{ name: "Studio Mac", host: "192.168.1.42", port: 7777 }],
      "ViewerCore.listRecentHosts": async () => recent,
      "ViewerCore.saveRecentHost": async (
        name: string,
        host: string,
        port: number,
        alias: string | null,
      ) => {
        recent = [
          {
            name,
            host,
            port,
            lastConnectedMs: Date.now(),
            aliases: alias ? [alias] : [],
          },
          ...recent.filter((r) => !(r.host === host && r.port === port)),
        ];
        return recent;
      },
      "ViewerCore.removeRecentHost": async (host: string, port: number) => {
        recent = recent.filter((r) => !(r.host === host && r.port === port));
        return recent;
      },
      "ViewerCore.clearRecentHosts": async () => {
        recent = [];
      },
      "ViewerCore.pairByCode": async (host: string, port: number, code: string) => {
        if (code !== "123456") throw new Error("Invalid pairing code");
        unauthorized = false;
        return { host, port, paired: true };
      },
      "ViewerCore.startStream": async (
        host: string,
        _controlPort: number,
        _sourceId: string | null,
        _sourceIndex: number,
        width: number,
        height: number,
        fps: number,
      ) => ({
        sessionId: 42,
        instanceId: "src-5001",
        port: 5001,
        host,
        width,
        height,
        fps,
      }),
      "ViewerCore.stopStream": async () => undefined,
      "ViewerCore.sendText": (_instanceId: string, text: string) => {
        sentTexts.push(text);
        return 0;
      },
      "ViewerCore.sendKey": (
        _instanceId: string,
        keyCode: number,
        _scanCode: number,
        metaState: number,
        down: boolean,
      ) => {
        sentKeys.push({ code: keyCode, meta: metaState, down });
        return 0;
      },
      "ViewerCore.requestControl": async (
        _host: string,
        _port: number,
        command: string,
      ) => {
        if (unauthorized) throw new Error("401 unauthorized");
        if (command === "getCatalog") {
          return JSON.stringify({
            hostName: "Studio Mac",
            displays: [
              {
                sourceId: "disp-0",
                index: 0,
                name: "Built-in Retina",
                width: 2560,
                height: 1600,
              },
            ],
          });
        }
        return JSON.stringify({ ok: true });
      },
    },
  };
}

test("first-run home opens pairing screen and pairs with 6-digit code", async () => {
  const app = await open("./App.tsx", {
    modules: createMockViewerModules(),
  });
  await app.waitFor("id:home-first-run");
  await app.press("id:home-primary-add");
  await app.waitFor("id:pairing-code-card");
  await app.press("id:pairing-tab-qr");
  await app.waitFor("id:pairing-qr-card");
  if (app.count("id:pairing-scan-camera")) throw new Error("No scanner without an embedded host");

  await app.press("id:pairing-tab-code");
  await app.waitFor("id:pairing-code-card");
  await app.type("id:pairing-host-input", "192.168.1.42:7777");
  await app.type("id:pairing-otp", "123456");
  await app.waitFor("Built-in Retina");
});

test("nearby search opens the host picker on a wide first run", async () => {
  const app = await open("./App.tsx", { modules: createMockViewerModules() });
  await app.setViewport(900, 510);
  await app.waitFor("Leftcar");
  await app.waitFor("id:home-first-run");
  await app.press("id:home-find-host");
  await app.waitFor("id:nearby-192.168.1.42");
  await app.waitFor("id:manual-host-input");
  await app.press("id:host-back");
  await app.waitFor("id:home-primary-add");
});

test("a nearby computer can be paired without typing its address", async () => {
  const app = await open("./App.tsx", { modules: createMockViewerModules({ unauthorized: true }) });
  await app.waitFor("id:home-find-host");
  await app.press("id:home-find-host");
  await app.waitFor("id:nearby-192.168.1.42");
  await app.press("id:nearby-192.168.1.42");
  await app.waitFor("id:catalog-repair-btn");
  await app.press("id:catalog-repair-btn");
  await app.waitFor("id:pairing-otp");
  await app.type("id:pairing-otp", "123456");
  await app.waitFor("Built-in Retina");
});

test("saved computer opens display catalog, launches stream, and adjusts settings", async () => {
  const sentTexts: string[] = [];
  const sentKeys: Array<{ code: number; meta: number; down: boolean }> = [];
  const app = await open("./App.tsx", {
    modules: createMockViewerModules({
      recent: [
        {
          name: "Studio Mac",
          host: "192.168.1.42",
          port: 7777,
          lastConnectedMs: Date.now(),
          aliases: [],
        },
      ],
      sentTexts,
      sentKeys,
    }),
  });
  await app.waitFor("Studio Mac");
  await app.press("id:open-host-192.168.1.42");
  await app.waitFor("Built-in Retina");

  await app.press("id:open-display-0");
  await app.waitFor("id:stream-screen");
  await app.press("id:stream-expand-bar");
  await app.press("id:stream-keyboard-btn");
  await app.waitFor("id:stream-keyboard-bar");

  await app.type("id:stream-text-input", "안녕");
  await app.press("id:stream-send-enter-btn");
  if (!sentTexts.includes("안녕")) {
    throw new Error(`Expected '안녕' in sentTexts, got ${JSON.stringify(sentTexts)}`);
  }
  if (!sentKeys.some((k) => k.code === 66 && k.down)) {
    throw new Error(`Expected Enter (66) keydown in sentKeys, got ${JSON.stringify(sentKeys)}`);
  }

  await app.press("id:mod-ctrl");
  await app.press("id:key-tab");
  if (!sentKeys.some((k) => k.code === 61 && k.meta === 4096 && k.down)) {
    throw new Error(`Expected Ctrl+Tab in sentKeys, got ${JSON.stringify(sentKeys)}`);
  }

  await app.press("id:stream-typing-mode-btn");
  await app.type("id:stream-text-input", "ls");
  if (!sentTexts.join("").includes("ls")) {
    throw new Error(`Expected live 'ls' in sentTexts, got ${JSON.stringify(sentTexts)}`);
  }

  await app.press("id:stream-close-btn");
  await app.waitFor("Built-in Retina");

  await app.press("id:catalog-settings");
  await app.waitFor("id:catalog-settings-sheet");
  await app.press("id:quality-clarity");
});

test("unauthorized catalog offers direct pairing recovery next to the error", async () => {
  const app = await open("./App.tsx", {
    modules: createMockViewerModules({
      recent: [
        {
          name: "Studio Mac",
          host: "192.168.1.42",
          port: 7777,
          lastConnectedMs: Date.now(),
          aliases: [],
        },
      ],
      unauthorized: true,
    }),
  });
  await app.waitFor("Studio Mac");
  await app.press("id:open-host-192.168.1.42");
  await app.waitFor("id:catalog-error");
  if (app.count("id:display-list") || app.texts().some((text) => text.includes("401"))) {
    throw new Error("Pairing recovery must replace the display list and protocol error");
  }
  await app.press("id:catalog-repair-btn");
  await app.waitFor("id:pairing-code-card");
});
