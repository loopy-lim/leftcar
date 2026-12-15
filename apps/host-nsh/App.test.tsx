import { open, test } from "nsh/test";

function createMockHostModules(overrides?: {
  sessions?: unknown[];
  pendingPairings?: unknown[];
  pairedDevices?: unknown[];
  hostSources?: unknown[];
  computers?: Array<{ name: string; host: string; port: number }>;
}) {
  let sessions = [...(overrides?.sessions ?? [])];
  let pending = [...(overrides?.pendingPairings ?? [])];
  let devices = [...(overrides?.pairedDevices ?? [])];
  const sources = overrides?.hostSources ?? [
    { id: "display-1", index: 0, name: "Built-in Display", width: 2560, height: 1600 },
  ];
  let computers = [...(overrides?.computers ?? [])];
  let clipboard = false;
  let fileShare = false;

  return {
    "leftcar-host-native": {
      "HostBridge.runtimeInfo": () => ({
        platform: "linux",
        tokenFile: "/tmp/panel-token",
        portFile: "/tmp/panel-port",
      }),
      "HostBridge.call": async (command: string, argsJson: string | null) => {
        const args = argsJson ? JSON.parse(argsJson) : {};
        switch (command) {
          case "get_status":
            return JSON.stringify({ sessions });
          case "list_input_requests":
            return JSON.stringify([]);
          case "get_host_platform":
            return JSON.stringify("linux");
          case "get_control_port":
            return JSON.stringify(7777);
          case "get_lan_ip":
            return JSON.stringify("192.168.1.42");
          case "get_input_permission":
          case "get_screen_permission":
            return JSON.stringify(true);
          case "list_pending_pairings":
            return JSON.stringify(pending);
          case "list_paired_devices":
            return JSON.stringify(devices);
          case "list_host_sources":
            return JSON.stringify(sources);
          case "begin_pairing":
            return JSON.stringify({
              id: "offer-test-1",
              code: "482913",
              qrPayload: "leftcar://pair?host=192.168.1.42&port=7777&id=offer-test-1",
              expiresInSecs: 120,
            });
          case "cancel_pairing":
          case "set_language":
            return JSON.stringify(null);
          case "approve_pending_pairing":
            pending = pending.filter((p) => (p as { id: string }).id !== args.id);
            devices = [
              ...devices,
              { deviceId: "dev-1", deviceName: "Galaxy Tab S9", pairedAtMs: Date.now() },
            ];
            return JSON.stringify(null);
          case "force_stop_session":
            sessions = sessions.filter((s) => (s as { session: number }).session !== args.session);
            return JSON.stringify(null);
          case "get_clipboard_share":
            return JSON.stringify(clipboard);
          case "set_clipboard_share":
            clipboard = Boolean(args.enabled);
            return JSON.stringify(null);
          case "get_file_share":
            return JSON.stringify(fileShare);
          case "set_file_share":
            fileShare = Boolean(args.enabled);
            return JSON.stringify(null);
          case "get_privacy_settings":
          case "get_wan_access":
            return JSON.stringify(false);
          case "get_streaming_badge":
            return JSON.stringify(true);
          case "get_km_consent":
            return JSON.stringify({ macToAndroid: false, androidToMac: false });
          case "virtual_display_status":
            return JSON.stringify({ supported: false, active: false });
          case "list_share_queue":
            return JSON.stringify([]);
          default:
            return JSON.stringify(null);
        }
      },
      "ViewerBridge.listComputers": async () => computers,
      "ViewerBridge.saveComputer": async (name: string, host: string, port: number) => {
        computers = [{ name, host, port }, ...computers];
        return computers;
      },
      "ViewerBridge.removeComputer": async (host: string, port: number) => {
        computers = computers.filter((c) => !(c.host === host && c.port === port));
        return computers;
      },
      "ViewerBridge.fetchCatalog": async () =>
        JSON.stringify({
          displays: [{ sourceId: "disp-0", index: 0, name: "Studio Display", width: 2560, height: 1440 }],
        }),
    },
  };
}

test("initial status settles without starting another poll on connection state changes", async () => {
  const modules = createMockHostModules();
  const bridge = modules["leftcar-host-native"];
  const call = bridge["HostBridge.call"];
  let reads = 0;
  bridge["HostBridge.call"] = (command, args) => {
    if (command === "get_status") reads++;
    return call(command, args);
  };
  const app = await open("./App.tsx", { modules });
  await app.waitFor("id:primary-pair-btn");
  await app.wait(150);
  if (reads !== 1) throw new Error(`Expected one initial status request, got ${reads}`);
});

test("idle host dashboard opens pairing dialog with 6-digit code", async () => {
  const app = await open("./App.tsx", {
    modules: createMockHostModules(),
  });
  await app.waitFor("192.168.1.42:7777");
  await app.press("id:primary-pair-btn");
  await app.waitFor("482 913");
  await app.waitFor("id:copy-pairing-code");
  await app.waitFor("id:copy-pairing-link");
  await app.press("id:pairing-close");
});

test("Leftcar lists local displays and keeps the viewer reachable without an address", async () => {
  const app = await open("./App.tsx", { modules: createMockHostModules() });
  await app.setViewport(1050, 690);
  await app.waitFor("Leftcar");
  await app.waitFor("Built-in Display");
  await app.waitFor("2560 × 1600");
  if (app.texts().some((text) => text.includes("NSH · v"))) throw new Error("Version in workspace");
  await app.press("id:open-viewer-mode");
  await app.waitFor("id:viewer-search");
  await app.setViewport(570, 610);
  await app.waitFor("id:open-settings");
  if (app.count("id:toggle-theme") !== 1) throw new Error("Expected one toolbar after resize");
  await app.press("id:mode-host");
  await app.waitFor("id:primary-pair-btn");
});

test("an empty discovery result keeps manual connection available", async () => {
  const mocks = createMockHostModules();
  const app = await open("./App.tsx", {
    platform: "linux",
    modules: { "leftcar-host-native": {
      ...mocks["leftcar-host-native"],
      "ViewerBridge.nearby": async () => [],
    } },
  });
  await app.press("id:mode-viewer");
  await app.press("id:viewer-search");
  await app.waitFor("id:viewer-scan-notice");
  await app.press("id:viewer-empty-add");
  await app.waitFor("id:computer-address-input");
});

test("pending pairing approval grants device access", async () => {
  const app = await open("./App.tsx", {
    modules: createMockHostModules({
      pendingPairings: [
        {
          id: "req-1",
          deviceName: "Galaxy Tab S9",
          remoteAddr: "192.168.1.99",
          expiresInSecs: 90,
        },
      ],
    }),
  });
  await app.waitFor("Galaxy Tab S9");
  await app.press("id:approve-req-1");
  await app.waitFor("id:primary-pair-btn");
});

test("opening macOS Accessibility does not approve pending input or hide Stop", async () => {
  const modules = createMockHostModules({
    sessions: [{ session: 8, sourceName: "Display", deviceName: "Tablet", state: "streaming", inputEnabled: false }],
  });
  const bridge = modules["leftcar-host-native"];
  const call = bridge["HostBridge.call"];
  const changes: string[] = [];
  bridge["HostBridge.call"] = async (command, args) => {
    if (command === "get_host_platform") return JSON.stringify("macos");
    if (command === "get_input_permission") return "false";
    if (command === "list_input_requests") return JSON.stringify([{ session: 8, device: "Tablet", ageMs: 1 }]);
    if (command === "open_system_settings") changes.push(JSON.parse(args ?? "{}").pane);
    if (command === "set_session_input") changes.push("input");
    return call(command, args);
  };
  const app = await open("./App.tsx", { modules });
  await app.waitFor("id:open-accessibility-8");
  await app.press("id:open-accessibility-8");
  await app.waitFor("id:stop-session-8");
  if (changes.join() !== "accessibility") throw new Error(`Unexpected changes: ${changes}`);
});

test("active stream shows live metrics and stops on confirmation", async () => {
  const app = await open("./App.tsx", {
    modules: createMockHostModules({
      sessions: [
        {
          session: 7,
          deviceName: "Galaxy Tab S9",
          sourceIndex: 0,
          sourceName: "Built-in Display",
          viewerAddr: "192.168.1.99:5001",
          state: "streaming",
          fps: 60,
          kbps: 14500,
          inputEnabled: true,
          inputRateHz: 120,
          receiverRttMs: 4.2,
          mediaTransport: "UDP",
        },
      ],
    }),
  });
  await app.waitFor("Galaxy Tab S9");
  await app.press("id:mode-viewer");
  await app.waitFor("id:viewer-hub-panel");
  await app.waitFor("id:stop-session-7");
  await app.press("id:mode-host");
  await app.press("id:toggle-inspector");
  await app.waitFor("4.2 ms");

  app.onDialog(() => "화면 공유 종료");
  await app.press("id:stop-session-7");
  await app.waitFor("id:idle-panel");
});

test("nearby computer offers pairing without entering an address", async () => {
  const mocks = createMockHostModules();
  const app = await open("./App.tsx", {
    platform: "linux",
    modules: { "leftcar-host-native": {
      ...mocks["leftcar-host-native"],
      "ViewerBridge.nearby": async () => [{ name: "Studio", host: "192.168.1.9", port: 7777 }],
      "ViewerBridge.fetchCatalog": async () => { throw new Error("pairing required"); },
    } },
  });
  await app.press("id:mode-viewer");
  await app.press("id:viewer-search");
  await app.waitFor("Studio");
  await app.press("id:nearby-192.168.1.9");
  await app.press("id:viewer-open-pair");
  await app.waitFor("id:viewer-otp-input");
});

test("opens the selected display in a separate viewer and closes it", async () => {
  const mocks = createMockHostModules({ computers: [{ name: "Studio", host: "studio.local", port: 7777 }] });
  const closed: number[] = [];
  const app = await open("./App.tsx", {
    platform: "linux",
    modules: { "leftcar-host-native": {
      ...mocks["leftcar-host-native"],
      "ViewerBridge.openStream": 12,
      "ViewerBridge.streamState": { width: 1280, height: 720, enabled: false, pending: false, decoder: "OpenH264" },
      "ViewerBridge.closeStream": (id: number) => { closed.push(id); },
    } },
  });
  await app.press("id:mode-viewer");
  await app.press("id:connect-studio.local");
  await app.waitFor("Studio Display");
  await app.press("id:viewer-open-0");
  const viewer = app.windowIds().find((id) => id.startsWith("viewer-"));
  if (!viewer) throw new Error("No viewer window");
  await app.window(viewer).pressClose();
  if (closed.join() !== "12") throw new Error(`Unexpected closed sessions: ${closed}`);
  await app.waitFor("Studio Display");
});

test("remote diagnostics are opt-in and control waits for host permission", async () => {
  const requests: boolean[] = [];
  const app = await open("./tests/RemoteWindow.tsx", {
    platform: "linux",
    modules: { "leftcar-host-native": {
      "ViewerBridge.openStream": 4,
      "ViewerBridge.streamState": {
        width: 1920, height: 1080, enabled: false, pending: false, decoder: "OpenH264",
        rttMs: 13, decodeUs: 2500, frameGaps: 2, inputDrops: 0,
      },
      "ViewerBridge.streamControl": (_id: number, request: boolean) => { requests.push(request); },
      "ViewerBridge.closeStream": () => {},
    } },
  });
  await app.waitFor("id:remote-control");
  const hasStats = () => app.texts().some(text => text.includes("RTT"));
  if (hasStats()) throw new Error("Diagnostics open at rest");
  await app.press("id:remote-details");
  if (!app.texts().some(text => text.includes("RTT 13 ms") && text.includes("2.5 ms"))) {
    throw new Error("Network and decode times must be separate");
  }
  await app.press("id:remote-details");
  if (hasStats()) throw new Error("Diagnostics still visible");
  await app.press("id:remote-control");
  if (requests.join() !== "true" || app.texts().includes("제어 끄기")) {
    throw new Error("A control request cannot grant permission");
  }
});

test("settings dialog toggles clipboard sharing and built-in viewer adds computer", async () => {
  const app = await open("./App.tsx", {
    modules: createMockHostModules(),
  });
  await app.waitFor("192.168.1.42:7777");

  await app.press("id:open-settings");
  await app.waitFor("id:settings-dialog");
  await app.press("id:setting-clipboard");
  await app.press("id:settings-done");

  await app.press("id:mode-viewer");
  await app.waitFor("id:viewer-empty");
  await app.press("id:viewer-empty-add");
  await app.waitFor("id:add-computer-dialog");
  await app.type("id:computer-name-input", "MacBook Pro");
  await app.type("id:computer-address-input", "192.168.1.50:7777");
  await app.press("id:save-computer-btn");
  await app.waitFor("MacBook Pro");
});
