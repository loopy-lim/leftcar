import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getTranslation } from "@leftcar/ui-tokens";
import { invoke } from "@tauri-apps/api/core";
import { ViewSettingsSection } from "./ViewSettingsSection";
import { createViewSettingsStore } from "./viewSettings";
import { SystemAlertBanners } from "./components/SystemAlertBanners";
import { DesktopModes } from "./components/DesktopModes";
import { SessionCard } from "./components/SessionCard";
import FileShareCard from "./components/FileShareCard";
import SessionPipelineDiagnostics from "./SessionPipelineDiagnostics";
import SessionEncoderDiagnostics from "./SessionEncoderDiagnostics";
import { StopStreamModal } from "./modals/DashboardModals";
import type { SessionRow } from "./sessionTypes";
import QualityOverride from "./QualityOverride";
import { DashboardHeader } from "./components/DashboardHeader";
import { IdleStudioView } from "./components/IdleStudioView";
import RevokeConfirmDialog from "./RevokeConfirmDialog";
import { createTerminationNotice } from "./streamTermination";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const t = getTranslation("en");
const session: SessionRow = {
  session: 7,
  sourceName: "Display 1",
  viewerAddr: "192.168.1.2",
  state: "running",
  sourceIndex: 0,
  fps: 60,
  kbps: 0,
  inputRateHz: 0,
  inputEnabled: false,
};
afterEach(() => vi.unstubAllGlobals());

describe("Viewing settings", () => {
  it.each(["ko", "en"] as const)("shows the language action and read-only window shortcuts in %s", (lang) => {
    const copy = getTranslation(lang);
    const html = renderToStaticMarkup(<ViewSettingsSection t={copy} onToggleLanguage={() => {}} />);
    for (const label of [copy.host.viewSection, copy.common.toggleLanguage, copy.host.viewLanguageHint, copy.host.viewDiagnostics, copy.host.viewScale, copy.host.viewFit, copy.host.viewUdpFirst, copy.host.viewUdpLast, copy.host.viewUdpSave, "1:1", "F11", copy.host.viewDoubleClick, "Esc", copy.host.viewReleaseKeyboard, copy.host.viewWindowDefaults]) {
      expect(html).toContain(label);
    }
    expect(html).toMatch(/role="switch"[^>]*disabled|disabled[^>]*role="switch"/);
  });

  it("saves only the selected setting once", async () => {
    const api = vi.mocked(invoke).mockReset();
    const store = createViewSettingsStore();
    const initial = { diagnosticsDefault: false, scale: "fit" };
    await store.toggleDiagnostics();
    expect(api).not.toHaveBeenCalled();
    api.mockResolvedValueOnce(initial)
      .mockResolvedValueOnce({ ...initial, diagnosticsDefault: true })
      .mockResolvedValueOnce({ diagnosticsDefault: true, scale: "native" });
    await store.load();
    expect(store.snapshot().settings).toEqual(initial);
    const saving = store.toggleDiagnostics();
    expect(store.snapshot().settings?.diagnosticsDefault).toBe(true);
    await store.selectScale("native");
    await saving;
    await store.selectScale("native");
    await store.selectScale("native");
    expect(api.mock.calls).toEqual([
      ["get_view_settings"], ["set_view_settings", { diagnosticsDefault: true }],
      ["set_view_settings", { scale: "native" }],
    ]);
    expect(store.snapshot().settings).toEqual({ diagnosticsDefault: true, scale: "native" });
  });

  it("saves a bounded range without changing the confirmed range until the write succeeds", async () => {
    const api = vi.mocked(invoke).mockReset();
    const store = createViewSettingsStore();
    const initial = { diagnosticsDefault: false, scale: "fit", udpPorts: [5001, 5016] };
    api.mockResolvedValueOnce(initial);
    await store.load();
    for (const [first, last] of [[1023, 1024], [65535, 65536], [2000, 1999], [2000, 2064], [2000.5, 2001]]) {
      await store.saveUdpPorts([first, last]);
    }
    expect(api.mock.calls).toEqual([["get_view_settings"]]);
    for (const range of [[1024, 1087], [65535, 65535]] as const) {
      const before = store.snapshot().settings;
      const saved = { ...initial, udpPorts: range };
      api.mockRejectedValueOnce("write failed").mockResolvedValueOnce(saved);
      const write = store.saveUdpPorts([...range]);
      expect(store.snapshot().settings).toEqual(before);
      await write;
      expect(store.snapshot().failure?.detail).toContain("write failed");
      await store.refresh();
      expect(store.snapshot().failure?.action).toEqual({ type: "save", patch: { udpPorts: range } });
      await store.retry();
      expect(api.mock.calls.slice(-2)).toEqual(Array(2).fill(["set_view_settings", { udpPorts: range }]));
      expect(store.snapshot().settings).toEqual(saved);
    }
  });

  it("rolls back a failed save and retries the same setting", async () => {
    const api = vi.mocked(invoke).mockReset();
    const store = createViewSettingsStore();
    const initial = { diagnosticsDefault: false, scale: "fit" };
    api.mockResolvedValueOnce(initial).mockRejectedValueOnce("disk");
    await store.load();
    await store.toggleDiagnostics();
    expect(store.snapshot().settings).toEqual(initial);
    expect(store.snapshot().failure?.action.type).toBe("save");
    api.mockClear().mockResolvedValueOnce({ ...initial, diagnosticsDefault: true });
    await store.retry();
    expect(store.snapshot().settings?.diagnosticsDefault).toBe(true);
    expect(api.mock.calls).toEqual([["set_view_settings", { diagnosticsDefault: true }]]);
    expect(store.snapshot().failure).toBeNull();
  });
});

describe("Host user-visible safety states", () => {
  it("offers both desktop roles when idle, without duplicating the sharing action during a stream", () => {
    const idle = renderToStaticMarkup(<DesktopModes t={t} onShare={() => {}} />);
    expect(idle).toContain(t.host.desktopShare);
    expect(idle).toContain(t.host.desktopConnect);
    const streaming = renderToStaticMarkup(<DesktopModes t={t} />);
    expect(streaming).not.toContain(t.host.desktopShare);
    expect(streaming).toContain(t.host.desktopConnect);
  });

  it("announces a pending quality change beside its disabled controls", () => {
    const html = renderToStaticMarkup(<QualityOverride session={session} qualitySupported qualityPercent={40} qualityBusy language="en" onSetQuality={async () => {}} />);
    expect(html).toContain('role="status"');
    expect(html).toContain(t.host.inspector.qualityApplying);
    expect(html).toContain('aria-busy="true"');
  });
  it.each([false, true])("does not show idle permission prompts with status ready=%s", (ready) => {
    const props = {
      ready,
      error: null,
      inputActionError: null,
      platform: "macos" as const,
      t,
      onRefresh() {},
    };
    const html = renderToStaticMarkup(<SystemAlertBanners {...props} />);
    expect(html).not.toContain(t.host.inputPermBannerTitle);
    expect(html).not.toContain(t.host.setupScreenStep);
    if (!ready) expect(html).toContain('role="status"');
  });

  it("explains unavailable input for a requesting viewer without offering macOS settings", () => {
    const markup = renderToStaticMarkup(
      <SessionCard session={session} t={t} inputRequested inputPermission={false}
        canSetUpInputPermission={false} inputBusy={false} showInspector={false}
        qualityBusy={false} checkInputPermission={async () => false}
        onToggleInput={async () => {}} onSetQuality={async () => {}}
        onForceStop={() => {}} />,
    );
    expect(markup).toContain(t.host.remoteInputUnavailable);
    expect(markup).not.toContain(t.host.setUpAccessibility);
  });

  it("keeps file sharing locked while its confirmed setting is unknown", () => {
    const html = renderToStaticMarkup(<FileShareCard t={t} />);
    expect(html).toMatch(
      /role="switch"[^>]*disabled|disabled[^>]*role="switch"/,
    );
    expect(html).toContain('role="status"');
  });

  it("renders absent latency telemetry as unknown rather than plausible measurements", () => {
    const html = renderToStaticMarkup(
      <SessionPipelineDiagnostics
        session={session}
        transportLabel="Wi-Fi"
        language="en"
      />,
    );
    expect(html).not.toMatch(/(?:&lt;2|0\.1|0\.2|1\.2|0\.5)ms/);
    expect(html).toContain("Measuring");
  });

  it("does not invent network defaults or zero counters for missing telemetry", () => {
    const html = renderToStaticMarkup(
      <SessionPipelineDiagnostics
        session={session}
        transportLabel="Wi-Fi"
        language="en"
      />,
    );
    expect(html).not.toContain("legacy");
    expect(html).not.toContain("0 sent");
    expect(html).not.toContain("0 failed");
    expect(html).not.toContain("0B");
  });

  it("does not invent a capture backend when no backend has been reported", () => {
    const html = renderToStaticMarkup(
      <SessionEncoderDiagnostics session={session} language="en" />,
    );
    expect(html).not.toContain("ScreenCaptureKit");
  });

  it("starts a new computer with pairing and waits for the host before offering it", () => {
    const unpaired = renderToStaticMarkup(
      <IdleStudioView deviceState="unpaired" t={t} ready={false} paused={false} onOpenPairing={() => {}} />,
    );
    expect(unpaired).toContain(t.host.btnCreatePairing);
    expect(unpaired).not.toContain(t.host.desktopShare);
    expect(unpaired).toMatch(/<button[^>]*disabled/);
    const paired = renderToStaticMarkup(
      <IdleStudioView deviceState="paired" t={t} ready paused={false} onOpenPairing={() => {}} />,
    );
    expect(paired).toContain(t.host.btnCreatePairing);
    expect(paired).not.toContain("bg-action");
    const unknown = renderToStaticMarkup(
      <IdleStudioView deviceState="unknown" t={t} ready={false} paused={false} onOpenPairing={() => {}} />,
    );
    expect(unknown).not.toContain("<button");
  });

  it("keeps the window title out of the app header", () => {
    const html = renderToStaticMarkup(
      <DashboardHeader isStreaming={false} sessionCount={0} viewerConnected={false} themeMode="system" themeLabel="System" language="en" t={t}
        onHelp={() => {}} onTheme={() => {}} onToggleLanguage={() => {}} onOpenSettings={() => {}} onOpenPairing={() => {}} />,
    );
    expect(html).not.toContain("<h1");
    expect(html).toContain(t.host.statusIdle);
    expect(html).toContain(`aria-label="${t.host.btnManageDevices.replace(/&/g, "&amp;")}"`);
  });

  it("offers the screen-recording shortcut for a permission failure before the status is known", () => {
    const props = {
      ready: false,
      error: { message: "denied", kind: "screen-permission" as const },
      inputActionError: null,
      t,
      onRefresh() {},
    };
    const mac = renderToStaticMarkup(<SystemAlertBanners {...props} platform="macos" />);
    expect(mac).toContain(t.host.openScreenCaptureSettings);
    const windows = renderToStaticMarkup(<SystemAlertBanners {...props} platform="windows" />);
    expect(windows).not.toContain(t.host.openScreenCaptureSettings);
  });

  it("names the one setting that would have prevented a permission ending", () => {
    const ended = { session: 7, sourceName: "Display 1", viewerAddr: "192.168.1.2", state: "error" };
    expect(createTerminationNotice({ ...ended, error: "Screen Recording permission denied" }, new Date(0), "en").recovery).toBe("screen-permission");
    expect(createTerminationNotice({ ...ended, error: "connection lost" }, new Date(0), "en").recovery).toBeUndefined();
  });

  it("gives stopping a screen and removing a device the same confirmation structure", () => {
    const stop = renderToStaticMarkup(<StopStreamModal session={session} busy={false} t={t} onCancel={() => {}} onConfirm={() => {}} />);
    const revoke = renderToStaticMarkup(
      <RevokeConfirmDialog confirm={{ deviceId: "d", name: "Phone" }} revoking={null} t={t} onCancel={() => {}} onConfirm={() => {}} />,
    );
    for (const html of [stop, revoke]) {
      expect(html).toContain("<dialog");
      expect(html).toContain('class="min-h-0 space-y-4 overflow-y-auto p-4"');
      expect(html).toContain("justify-end");
    }
  });

  it("shows a failed stop inside the confirmation dialog", () => {
    const props = {
      session,
      busy: false,
      error: "Unable to stop this stream",
      t,
      onCancel() {},
      onConfirm() {},
    };
    const html = renderToStaticMarkup(<StopStreamModal {...props} />);
    expect(html).toContain("Unable to stop this stream");
    expect(html).toContain('role="alert"');
  });
});
