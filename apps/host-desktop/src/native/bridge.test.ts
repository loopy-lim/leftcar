import { describe, expect, it, vi } from "vitest";
import {
  createHostDesktopBridge,
  extractGrantableSourceIds,
  mapStagePointToRemote,
  type NativeHostBridgeModule,
  type TrayAction,
} from "./bridge";

vi.mock("react-native", () => ({
  NativeModules: {},
}));

function createFakeModule(): NativeHostBridgeModule {
  return {
    panelRequest: vi.fn(async (command: string, payload?: string) => {
      if (command === "get_clipboard_share") return "true";
      if (command === "get_privacy_settings") return "false";
      if (command === "get_streaming_badge") return "true";
      if (command === "get_wan_access") return "false";
      if (command === "get_experiments") return JSON.stringify({ maxEncodeInFlight: 3, frameTrace: true });
      if (command === "set_experiments") {
        const parsed = payload ? (JSON.parse(payload) as { experiment: unknown }) : { experiment: {} };
        return JSON.stringify(parsed.experiment);
      }
      if (command === "set_session_quality") return "null";
      if (command === "set_file_share") return "null";
      if (command === "remove_share_file") return "null";
      if (command === "add_share_files") {
        return JSON.stringify({
          entries: [{ queueId: "q1", name: "report.pdf", size: 2048 }],
          rejected: [],
        });
      }
      if (command === "set_source_grants") {
        const parsed = payload ? (JSON.parse(payload) as { sourceIds: string[] }) : { sourceIds: [] };
        return JSON.stringify({ sourceIds: parsed.sourceIds, input: false, reviewRequired: false });
      }
      return "null";
    }),
    hostSnapshot: vi.fn(async () =>
      JSON.stringify({
        runtime: { connected: true, port: 44123, detail: "", managed: true },
        sessions: [],
        inputRequests: [{ session: 7, device: "Galaxy Tab S9", ageMs: 800 }],
        pendingPairings: [],
        pairedState: { revision: 3, devices: [] },
        sources: [
          { sourceId: "dp-1", index: 0, name: "DP-1", width: 2560, height: 1440 },
          { sourceId: null, index: 1, name: "Pending Display", width: 1920, height: 1080 },
        ],
        controlPort: 7777,
        lanIp: "192.168.1.40",
        screenPermission: true,
        inputPermission: false,
        fileShareEnabled: true,
        shareQueue: [{ queueId: "q1", name: "report.pdf", size: 2048 }],
        partialErrors: [],
      }),
    ),
    renderQrMatrix: vi.fn(async () => ({ size: 3, modules: "101010101" })),
    listViewerComputers: vi.fn(async () =>
      JSON.stringify([{ name: "Studio", host: "192.168.1.40", port: 7777 }]),
    ),
    saveViewerComputer: vi.fn(async (name, host, port) =>
      JSON.stringify([{ name, host, port }]),
    ),
    forgetViewerComputer: vi.fn(async () => JSON.stringify([])),
    probeComputer: vi.fn(async () => ({ reachable: true, latency: 4, error: "" })),
    discoverViewerComputers: vi.fn(async () =>
      JSON.stringify([{ name: "Mac Studio", host: "192.168.1.50", port: 7777 }]),
    ),
    pairViewerComputer: vi.fn(async (host, port) =>
      JSON.stringify({ status: "pending", host, port, detail: "" }),
    ),
    viewerPairState: vi.fn(async () =>
      JSON.stringify({ status: "paired", host: "192.168.1.50", port: 7777, detail: "" }),
    ),
    cancelViewerPair: vi.fn(async () => true),
    loadViewerCatalog: vi.fn(async () =>
      JSON.stringify({
        status: "ok",
        unauthorized: false,
        error: "",
        displays: [{ sourceId: "main", index: 0, name: "Display 1", width: 2560, height: 1440 }],
      }),
    ),
    openViewerStream: vi.fn(async (host, port, _sourceId, _index, width, height, fps, surfaceName) =>
      JSON.stringify({
        active: true,
        host,
        port,
        surfaceName,
        width,
        height,
        fps,
        framesRendered: 1,
        inputEnabled: false,
        rttMs: 6,
        error: null,
        terminatedReason: null,
      }),
    ),
    closeViewerStream: vi.fn(async () => true),
    viewerStreamState: vi.fn(async () =>
      JSON.stringify({
        active: true,
        host: "192.168.1.50",
        port: 7777,
        surfaceName: "leftcar-viewer",
        width: 1920,
        height: 1080,
        fps: 60,
        framesRendered: 42,
        inputEnabled: true,
        rttMs: 5,
        error: null,
        terminatedReason: null,
      }),
    ),
    setViewerControl: vi.fn(async () => true),
    sendViewerInput: vi.fn(async () => true),
    trayUpdate: vi.fn(async () => ({ ok: true, detail: "" })),
    trayTakeActions: vi.fn((): { actions: TrayAction[] } => ({ actions: [] })),
    quit: vi.fn(async () => true),
  };
}

describe("createHostDesktopBridge", () => {
  it("loads batched host snapshot with DisplayInfo sourceId and file share state", async () => {
    const mod = createFakeModule();
    const bridge = createHostDesktopBridge(() => mod);

    const snapshot = await bridge.loadHostSnapshot();
    expect(snapshot.runtime.connected).toBe(true);
    expect(snapshot.runtime.managed).toBe(true);
    expect(snapshot.controlPort).toBe(7777);
    expect(snapshot.lanIp).toBe("192.168.1.40");
    expect(snapshot.inputPermission).toBe(false);
    expect(snapshot.fileShareEnabled).toBe(true);
    expect(snapshot.shareQueue).toHaveLength(1);
    expect(snapshot.inputRequests).toEqual([{ session: 7, device: "Galaxy Tab S9", ageMs: 800 }]);
    expect(extractGrantableSourceIds(snapshot.sources)).toEqual(["dp-1"]);

    const grant = await bridge.setSourceGrants("dev-1", extractGrantableSourceIds(snapshot.sources), "cred-1");
    expect(grant.sourceIds).toEqual(["dp-1"]);
  });

  it("loads settings, experiments, file share, and session quality commands", async () => {
    const mod = createFakeModule();
    const bridge = createHostDesktopBridge(() => mod);

    const settings = await bridge.loadSettings();
    expect(settings).toEqual({
      clipboardShare: true,
      privacyCurtain: false,
      streamingBadge: true,
      wanAccess: false,
    });

    const experiments = await bridge.loadExperiments();
    expect(experiments).toEqual({ maxEncodeInFlight: 3, frameTrace: true });

    await bridge.setSessionQuality(7, 0.35);
    expect(mod.panelRequest).toHaveBeenCalledWith(
      "set_session_quality",
      JSON.stringify({ session: 7, quality: 0.35 }),
    );

    const outcome = await bridge.addShareFiles();
    expect(outcome.entries[0]?.queueId).toBe("q1");
  });

  it("round-trips QR matrix and viewer discovery, pairing, catalog, and stream commands", async () => {
    const mod = createFakeModule();
    const bridge = createHostDesktopBridge(() => mod);

    const qr = await bridge.renderQrMatrix("leftcar://pair?code=123456");
    expect(qr.size).toBe(3);

    const nearby = await bridge.discoverViewerComputers();
    expect(nearby[0]?.name).toBe("Mac Studio");

    const pairStart = await bridge.pairViewerComputer("192.168.1.50", 7777, "123456", "Leftcar Desktop");
    expect(pairStart.status).toBe("pending");
    const pairDone = await bridge.viewerPairState();
    expect(pairDone.status).toBe("paired");

    const catalog = await bridge.loadViewerCatalog("192.168.1.50", 7777);
    expect(catalog.status).toBe("ok");
    expect(catalog.displays[0]?.sourceId).toBe("main");

    const stream = await bridge.openViewerStream({
      host: "192.168.1.50",
      port: 7777,
      sourceId: "main",
      sourceIndex: 0,
      width: 1920,
      height: 1080,
      fps: 60,
    });
    expect(stream.active).toBe(true);
    expect(stream.surfaceName).toBe("leftcar-viewer");

    await bridge.setViewerControl(true);
    await bridge.sendViewerInput({ kind: "button", x: 32768, y: 16384, button: 1, down: true });
    expect(mod.sendViewerInput).toHaveBeenCalledWith({
      kind: "button",
      x: 32768,
      y: 16384,
      button: 1,
      down: true,
    });
  });

  it("persists and probes viewer computers through the Rustra bridge", async () => {
    const mod = createFakeModule();
    const bridge = createHostDesktopBridge(() => mod);

    const saved = await bridge.saveViewerComputer({ name: "Lab", host: "10.0.0.8", port: 7777 });
    expect(saved).toEqual([{ name: "Lab", host: "10.0.0.8", port: 7777 }]);

    const probe = await bridge.probeComputer("10.0.0.8", 7777);
    expect(probe.reachable).toBe(true);
    expect(probe.latency).toBe(4);
  });

  it("maps contain-letterboxed stage coordinates accurately and rejects pillarbox bars", () => {
    expect(mapStagePointToRemote(50, 100, 1000, 800, 1600, 900)).toBeNull();
    expect(mapStagePointToRemote(0, 118.75, 1000, 800, 1600, 900)).toEqual({ x: 0, y: 0 });
    expect(mapStagePointToRemote(500, 400, 1000, 800, 1600, 900)).toEqual({ x: 32768, y: 32768 });
    expect(mapStagePointToRemote(100, 500, 1000, 800, 900, 1600)).toBeNull();
    expect(mapStagePointToRemote(500, 400, 1000, 800, 900, 1600)).toEqual({ x: 32768, y: 32768 });
  });

  it("publishes tray snapshots, drains tray actions, and quits on request", async () => {
    const mod = createFakeModule();
    const bridge = createHostDesktopBridge(() => mod);
    const snapshot = {
      title: "Leftcar Host",
      detail: "sharing 1 screen",
      sharing: true,
      showLabel: "show",
      pairingLabel: "pair",
      stopLabel: "stop",
      quitLabel: "quit",
    };
    expect(await bridge.updateTray(snapshot)).toEqual({ ok: true, detail: "" });
    expect(mod.trayUpdate).toHaveBeenCalledWith(snapshot);
    mod.trayTakeActions = vi.fn((): { actions: TrayAction[] } => ({ actions: ["show", "stop_sharing"] }));
    expect(bridge.takeTrayActions()).toEqual(["show", "stop_sharing"]);
    bridge.quit();
    expect(mod.quit).toHaveBeenCalled();
  });

  it("throws an explicit error when the bridge returns invalid JSON", async () => {
    const mod = createFakeModule();
    mod.listViewerComputers = vi.fn(async () => "{broken");
    const bridge = createHostDesktopBridge(() => mod);

    await expect(bridge.listViewerComputers()).rejects.toThrow("Invalid viewer_computers JSON");
  });
});
