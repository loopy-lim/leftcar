import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { getTranslation } from "@leftcar/ui-tokens";
import { StreamView } from "./viewer/StreamView";
import { StreamWindow } from "./viewer/stream";
import { HubView } from "./viewer/HubView";
import { HubWindow, linkComputer } from "./viewer/hub";
import { dockLabel, fitIdentity } from "./viewer/labels";
import { defaults, problem, type Api, type State } from "./viewer/protocol";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, request: { expectedHash?: string; command?: string; args: { code?: string; host?: string } }) => {
    if (command === "unikit_contract_hash") return request.expectedHash;
    if (command === "unikit_dispatch" && request.command === "normalizePairingCode") return { digits: request.args.code };
    if (command === "unikit_dispatch" && request.command === "checkDiscoveredHost") return { nearby: request.args.host === "studio.local" };
    throw Error(`Unexpected command: ${command}`);
  },
}));

const computer = { name: "Studio Mac", host: "studio.local", port: 7777 };
const display = { name: "Retina", width: 1920, height: 1080, index: 0, sourceId: "d0" };
const t = getTranslation("en");
const d = t.desktopViewer;
function stream(state: State = "connecting") {
  const api = vi.fn().mockResolvedValue(null);
  const model = new StreamWindow(api);
  model.initialize({ ...defaults, computer, display, stream: { state } });
  const html = () => renderToStaticMarkup(<StreamView model={model} language="en" />);
  return { api, model, html };
}

describe("Stream window", () => {
  it("keeps the native picture free of UI and the control action unique", () => {
    const { model, html, api } = stream();
    expect(html()).toContain(d.waiting);
    expect(api).toHaveBeenCalledWith("viewer_set_video_visible", { visible: false });
    model.receive({ kind: "stream", state: "viewOnly" });
    expect(html()).toContain(d.request);
    expect(api).toHaveBeenCalledWith("viewer_set_video_visible", { visible: true });
    model.control();
    model.control();
    model.receive({ kind: "stream", state: "pendingControl" });
    expect(html()).toContain(d.pending);
    expect(html()).not.toContain(d.request);
    model.control();
    expect(api.mock.calls.filter(([command]) => command === "viewer_control")).toHaveLength(1);
    model.receive({ kind: "stream", state: "controlling" });
    model.control();
    expect(html()).toContain(d.stop);
    expect(html()).not.toContain(d.request);
    model.receive({ kind: "stream", state: "viewOnly" });
    expect(html()).toContain(d.request);
  });
  it("keeps full names and an actionable reason after sharing, including before any frame", async () => {
    const { model, html, api } = stream();
    model.receive({ kind: "stream", state: "failed", reason: "HostForced", recovery: "detail" });
    expect(html()).toContain(d.failed);
    expect(html()).toContain(d.forced);
    expect(html()).toContain("Studio Mac · Retina");
    expect(html()).not.toContain("detail</p>");
    await model.retry();
    expect(api).toHaveBeenCalledWith("viewer_open_display", { computer, display, fps: defaults.maxFps });
    model.receive({ kind: "stream", state: "viewOnly" });
    model.receive({ kind: "stream", state: "ended", reason: "stopped" });
    expect(html()).toContain(d.ended);
    expect(html()).toContain(d.stopped);
  });
  it.each([
    ["host did not prove UDP reachability", true],
    ["UDP reachability proof receive failed: socket closed", true],
    ["TCP connect timeout to 192.168.10.42:7777", false],
    ["secure handshake timeout from 192.168.10.42:7777", false],
    ["unauthorized", false],
  ])("classifies the recovery stage: %s", (reason, firewallHint) => {
    const { model, html } = stream();
    model.receive({ kind: "stream", state: "failed", reason, udpPorts: [5001, 5016] });
    expect(html().includes(d.firewallGuide)).toBe(firewallHint);
  });

  it.each(["192.168.10.42", "studio.local", "192.168.001.1", "1.2.3.256", "1.2.3.4\n", "1.2.3.4; id", "::1"])("only suggests a source-scoped firewall rule for canonical IPv4: %j", (host) => {
    const { model, html } = stream();
    model.initialize({ ...defaults, computer: { ...computer, host }, display, stream: {
      state: "failed", reason: "Host: UDP reachability proof failed (timeout)", udpPorts: [7031, 7038],
    } });
    expect(html()).toContain(`<summary>${d.firewallGuide}</summary>`);
    expect(html()).toContain("7031–7038");
    if (host === "192.168.10.42") {
      expect(html()).toContain("ufw allow in proto udp from 192.168.10.42 to any port 7031:7038</code>");
      model.receive({ kind: "stream", state: "failed", reason: "UDP reachability proof failed", udpPorts: [7080, 7080] });
      expect(html()).toContain("port 7080</code>");
    } else expect(html()).not.toContain("ufw allow");
    model.receive({ kind: "stream", state: "failed", reason: "network timeout", udpPorts: [7031, 7038] });
    expect(html()).not.toContain(d.firewallGuide);
    model.receive({ kind: "stream", state: "viewOnly", reason: "UDP reachability proof failed", udpPorts: [7031, 7038] });
    expect(html()).not.toContain(d.firewallGuide);
  });
  it("never forwards before capture or during release, and sends physical keys and committed text immediately", () => {
    const { model, api } = stream("controlling");
    const key = {
      code: "KeyA",
      shiftKey: true,
      altKey: true,
      ctrlKey: true,
      metaKey: true,
      repeat: true,
      preventDefault: vi.fn(),
    };
    model.key(key, true);
    model.text("안");
    expect(key.preventDefault).not.toHaveBeenCalled();
    expect(api).not.toHaveBeenCalledWith("viewer_input", expect.anything());
    model.receive({ kind: "capture", active: false, click: true });
    model.receive({ kind: "capture", active: true });
    model.key(key, true);
    model.key(key, false);
    model.text("안");
    for (const down of [true, false])
      expect(api).toHaveBeenCalledWith("viewer_input", {
        keys: [{ code: "KeyA", meta: 0x11003, down, repeat: true }],
        texts: [],
      });
    expect(api).toHaveBeenCalledWith("viewer_input", { keys: [], texts: ["안"] });
    model.key({ ...key, code: "Escape" }, true);
    expect(api).toHaveBeenCalledWith("viewer_set_capture", { active: false });
    expect(api).toHaveBeenCalledWith("viewer_input", { keys: [], texts: [], releaseAll: true });
    model.receive({ kind: "capture", active: false, click: true });
    model.receive({ kind: "capture", active: true });
    model.control();
    api.mockClear();
    model.receive({ kind: "capture", active: true });
    model.key(key, true);
    model.text("a");
    expect(api.mock.calls).toEqual([["viewer_set_capture", { active: false }]]);
  });
  it("shows a failed release inline and allows a retry without resuming input", () => {
    const { model, api, html } = stream("controlling");
    model.receive({ kind: "capture", active: false, click: true });
    model.receive({ kind: "capture", active: true });
    model.control();
    model.receive({ kind: "control", action: "release", state: "failed", message: "command.not_found" });
    expect(html()).toContain("Could not turn off control: command.not_found");
    expect(renderToStaticMarkup(<StreamView model={model} language="ko" />)).toContain(
      "제어 끄기 실패: command.not_found",
    );
    expect(html()).not.toContain("disabled");
    api.mockClear();
    model.receive({ kind: "capture", active: true });
    model.text("no");
    expect(api.mock.calls).toEqual([["viewer_set_capture", { active: false }]]);
    model.receive({ kind: "capture", active: false, click: true });
    expect(api).toHaveBeenCalledWith("viewer_set_capture", { active: true });
    expect(model.snapshot().capture).toBe(false);
    model.control();
    expect(api).toHaveBeenCalledWith("viewer_control", { action: "release" });
  });
  it("keeps negotiated dimensions and input loss in diagnostics only", () => {
    const { model, html } = stream("viewOnly");
    model.receive({
      kind: "stats",
      fps: 28,
      rttMs: null,
      aus: 150,
      gaps: 6,
      decodeMs: 1,
      uploadMs: 2,
      inputDrops: 2,
      decoder: "NVDEC → OpenH264",
      streamFps: 30,
      width: 800,
      height: 600,
    });
    model.receive({ kind: "reconfigured", width: 920, height: 610, fps: 60 });
    expect(html()).not.toContain("Undelivered inputs");
    model.toggleDiagnostics();
    expect(html()).toContain("920×610 @ 60fps");
    expect(html()).toContain("Undelivered inputs: 2");
    expect(html()).toContain("NVDEC → OpenH264");
    model.toggleCollapsed();
    expect(html().match(/<button/g)).toHaveLength(1);
    expect(html()).toContain("⌃ Open controls");
    model.toggleDock();
    expect(html()).toContain("⌄ Open controls");
  });
  it("applies dashboard defaults without overwriting session or persisted overrides", async () => {
    const { model, api } = stream("viewOnly");
    const setting = { kind: "settings", lang: "en", view: { scale: "native", diagnostics: true } } as const;
    model.receive(setting);
    expect(model.snapshot()).toMatchObject({ scaleMode: "native", diagnostics: true });
    expect(api).not.toHaveBeenCalledWith("viewer_set_policy", expect.anything());
    model.toggleDiagnostics();
    model.size(30);
    model.scale("fit");
    await Promise.resolve();
    model.receive(setting);
    expect(model.snapshot()).toMatchObject({ scaleMode: "fit", diagnostics: false });
    expect(api).toHaveBeenCalledWith("viewer_set_bar", { dock: "bottom", height: 30, diagnostics: false });
    model.toggleCollapsed();
    model.size(12);
    expect(api).toHaveBeenCalledWith("viewer_set_bar", { dock: "bottom", height: 12, collapsed: true });
    const next = new StreamWindow(api);
    next.initialize({ ...defaults, overrides: { scale: true, diagnostics: true } });
    next.receive(setting);
    expect(next.snapshot()).toMatchObject({ scaleMode: "fit", diagnostics: false });
  });
  it("names the dock destination and never shows a bare ellipsis or orphan separator", () => {
    const len = (s: string) => s.length;
    expect(fitIdentity(["Studio", "Retina"], 40, len)).toBe("Studio · Retina");
    expect(fitIdentity(["Studio", "Retina"], 1, len)).toBe("");
    expect(fitIdentity(["127.0.0.1", "HDMI-A-3"], 8, len)).toBe("HDMI-A-3");
    expect(fitIdentity(["Studio", "Retina"], 2, len)).toBe("R…");
    expect(fitIdentity(["Studio", "Retina"], 9, len)).toBe("Retina");
    expect(dockLabel("top", d)).toBe("↓ Dock bar bottom");
    expect(dockLabel("bottom", getTranslation("ko").desktopViewer)).toBe("↑ 바를 위로");
    expect(problem("unauthorized: detail", d)).toBe(d.unauthorized);
    expect(problem("HEVC", d, "OpenH264")).toBe(d.h264);
  });
});

describe("Viewer hub", () => {
  function hub() {
    const api = vi.fn(async (command: string) => {
      if (command === "viewer_computers") return { computers: [] };
      if (command === "viewer_discover") return { discovered: [computer, { ...computer, host: "203.0.113.1" }] };
      if (command === "viewer_catalog") return { displays: [display] };
      if (command === "viewer_pair") return { state: "pending" };
      return null;
    });
    const model = new HubWindow(api as Api);
    const html = () => renderToStaticMarkup(<HubView model={model} language="en" />);
    return { api, model, html };
  }
  it("refreshes an empty display catalog in place and rechecks a matching pairing", async () => {
    vi.useFakeTimers();
    try {
      const api = vi
        .fn()
        .mockResolvedValueOnce({ displays: [] })
        .mockResolvedValue({ displays: [display] });
      const model = new HubWindow(api);
      await model.catalog(computer);
      expect(renderToStaticMarkup(<HubView model={model} language="en" />)).toContain("Check again");
      await vi.advanceTimersByTimeAsync(2000);
      expect(model.snapshot().displays).toEqual([display]);
      model.pairResult({ state: "paired", computer: { ...computer, host: "unrelated" } });
      expect(api).toHaveBeenCalledTimes(2);
      model.pairResult({ state: "paired", computer });
      await vi.advanceTimersByTimeAsync(5000);
      expect(api).toHaveBeenCalledTimes(3);
    } finally {
      vi.useRealTimers();
    }
  });
  it("discovers, asks for approval, recovers a wrong code and opens the approved display", async () => {
    const { api, model, html } = hub();
    await model.initialize(45);
    expect(html()).toContain(t.viewer.emptyComputersTitle);
    expect(html()).toContain("Open Leftcar on the other computer and choose Share my screen.");
    expect(html().match(/<section class="v-first">(.*?)<\/section>/)?.[1].match(/<button/g)).toHaveLength(1);
    expect(html()).toContain(t.host.viewUdpPorts);
    expect(html()).not.toContain(t.host.viewUdpFirst);
    expect(api).not.toHaveBeenCalledWith("viewer_udp_ports");
    await model.add();
    expect(model.snapshot().discovered).toEqual([computer]);
    model.select("code", computer);
    expect(html()).toContain(d.code);
    const code = { kind: "code", code: "000123" } as const;
    await model.pair(computer, code);
    expect(html()).toContain(d.waitPair);
    model.pairResult({ state: "failed", message: "errPairingCodeInvalid" });
    expect(html()).toContain(d.wrongCode);
    await model.pair(computer, code);
    model.pairResult({ state: "paired", computer });
    await Promise.resolve();
    expect(html()).toContain(t.viewer.connectedHeroTitle);
    expect(html()).toContain("1920 × 1080");
    await model.open([display]);
    expect(api).toHaveBeenCalledWith("viewer_open_display", { computer, display, fps: 45 });
  });
  it("reads and updates only the viewer-scoped port preference", async () => {
    const api = vi.fn().mockResolvedValueOnce([5001, 5016]).mockResolvedValueOnce([6200, 6200]);
    const model = new HubWindow(api);
    await expect(model.udpPorts()).resolves.toEqual([5001, 5016]);
    await expect(model.udpPorts([6200, 6200])).resolves.toEqual([6200, 6200]);
    await expect(model.udpPorts([6201, 6200])).rejects.toThrow();
    expect(api.mock.calls).toEqual([["viewer_udp_ports"], ["viewer_set_udp_ports", { udpPorts: [6200, 6200] }]]);
  });
  it("cancels pending pairing without navigating or applying late results", async () => {
    const { model, api } = hub();
    await model.add();
    await model.pair(computer, { kind: "code", code: "000123" });
    await model.cancel();
    model.pairResult({ state: "paired", computer });
    expect(model.snapshot().pending).toBe(false);
    expect(model.snapshot().page).toBe("add");
    expect(api).toHaveBeenCalledWith("viewer_cancel_pair");
    expect(api).not.toHaveBeenCalledWith("viewer_close_window");
    expect(linkComputer(' {"h":"studio.local","p":7777} ')).toEqual({
      name: computer.host,
      host: computer.host,
      port: computer.port,
    });
    expect(linkComputer("not a link")).toBeNull();
  });
});
