import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { getTranslation } from "@leftcar/ui-tokens";
import { invoke } from "@tauri-apps/api/core";
import { ViewSettingsSection } from "./ViewSettingsSection";
import { createViewSettingsStore } from "./viewSettings";
import { SystemAlertBanners } from "./components/SystemAlertBanners";
import { DesktopModes } from "./components/DesktopModes";
import FileShareCard from "./components/FileShareCard";
import SessionPipelineDiagnostics from "./SessionPipelineDiagnostics";
import SessionEncoderDiagnostics from "./SessionEncoderDiagnostics";
import { StopStreamModal } from "./modals/DashboardModals";
import type { SessionRow } from "./sessionTypes";
import QualityOverride from "./QualityOverride";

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
    for (const label of [copy.host.viewSection, copy.common.toggleLanguage, copy.host.viewLanguageHint, copy.host.viewDiagnostics, copy.host.viewScale, copy.host.viewFit, "1:1", "F11", copy.host.viewDoubleClick, "Esc", copy.host.viewReleaseKeyboard, copy.host.viewWindowDefaults]) {
      expect(html).toContain(label);
    }
    expect(html).toMatch(/role="switch"[^>]*disabled|disabled[^>]*role="switch"/);
  });

  it("saves only the selected setting before sending each live snapshot", async () => {
    const api = vi.mocked(invoke).mockReset();
    const store = createViewSettingsStore();
    const initial = { diagnosticsDefault: false, scale: "fit" };
    await store.toggleDiagnostics();
    expect(api).not.toHaveBeenCalled();
    api.mockResolvedValueOnce(initial)
      .mockResolvedValueOnce({ ...initial, diagnosticsDefault: true }).mockResolvedValueOnce(undefined)
      .mockResolvedValueOnce({ diagnosticsDefault: true, scale: "native" }).mockResolvedValueOnce(undefined);
    await store.load();
    expect(store.snapshot().settings).toEqual(initial);
    const saving = store.toggleDiagnostics();
    expect(store.snapshot().settings?.diagnosticsDefault).toBe(true);
    await store.selectScale("native");
    await saving;
    await store.selectScale("native");
    await store.selectScale("native");
    expect(api.mock.calls).toEqual([
      ["get_view_settings"], ["set_view_settings", { diagnosticsDefault: true }], ["viewer_settings_changed"],
      ["set_view_settings", { scale: "native" }], ["viewer_settings_changed"],
    ]);
    expect(store.snapshot().settings).toEqual({ diagnosticsDefault: true, scale: "native" });
  });

  it("rolls back a failed save but retains the saved value if only the viewer write fails", async () => {
    const api = vi.mocked(invoke).mockReset();
    const store = createViewSettingsStore();
    const initial = { diagnosticsDefault: false, scale: "fit" };
    api.mockResolvedValueOnce(initial).mockRejectedValueOnce("disk");
    await store.load();
    await store.toggleDiagnostics();
    expect(store.snapshot().settings).toEqual(initial);
    expect(api).not.toHaveBeenCalledWith("viewer_settings_changed");
    api.mockResolvedValueOnce({ ...initial, diagnosticsDefault: true }).mockRejectedValueOnce("pipe");
    await store.retry();
    expect(store.snapshot().settings?.diagnosticsDefault).toBe(true);
    expect(store.snapshot().failure?.action.type).toBe("sync");
    api.mockClear().mockResolvedValueOnce(undefined);
    await store.retry();
    expect(api.mock.calls).toEqual([["viewer_settings_changed"]]);
    expect(store.snapshot().failure).toBeNull();
  });
});

describe("Host user-visible safety states", () => {
  it("offers both desktop roles when idle, without duplicating the sharing action during a stream", () => {
    const idle = renderToStaticMarkup(<DesktopModes language="en" t={t} onShare={() => {}} />);
    expect(idle).toContain(t.host.desktopShare);
    expect(idle).toContain(t.host.desktopConnect);
    const streaming = renderToStaticMarkup(<DesktopModes language="en" t={t} />);
    expect(streaming).not.toContain(t.host.desktopShare);
    expect(streaming).toContain(t.host.desktopConnect);
  });

  it("announces a pending quality change beside its disabled controls", () => {
    const html = renderToStaticMarkup(<QualityOverride session={session} qualitySupported qualityPercent={40} qualityBusy language="en" onSetQuality={async () => {}} />);
    expect(html).toContain('role="status"');
    expect(html).toContain(t.host.inspector.qualityApplying);
    expect(html).toContain('aria-busy="true"');
  });
  it("does not claim a permission is denied before the initial status reply", () => {
    const props = {
      ready: false,
      error: null,
      inputActionError: null,
      inputPermission: false,
      screenPermission: false,
      platform: "macos" as const,
      inputBusy: null,
      t,
      onRequestPermission() {},
      onOpenAccessibility() {},
      onRefresh() {},
    };
    const html = renderToStaticMarkup(<SystemAlertBanners {...props} />);
    expect(html).not.toContain("Remote Control Permission Required");
    expect(html).not.toContain("Screen Recording Permission Required");
    expect(html).toContain('role="status"');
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
