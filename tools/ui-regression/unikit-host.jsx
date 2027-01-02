import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import { UnikitDesktopApp } from "../../apps/host-desktop/src/native/UnikitDesktopApp";

const params = new URLSearchParams(location.search);
const language = params.get("lang") === "en" ? "en" : "ko";
const firstRun = params.has("firstRun");
const expiresIn = Number(params.get("expiresIn") ?? 180);
const streamScenario = params.get("stream");
const computer = { name: "Studio Mac", host: "127.0.0.1", port: 7777 };
const secondComputer = { name: "Studio Linux", host: "127.0.0.2", port: 7777 };
const display = { sourceId: "panel", index: 0, name: "HEADLESS-1", width: 1920, height: 1080 };
const secondDisplay = { sourceId: "hdmi", index: 1, name: "HEADLESS-2", width: 1920, height: 1080 };
const session = {
  session: 7,
  deviceName: "Galaxy Tab S9",
  sourceIndex: 0,
  sourceName: "Display 1 (DP-1)",
  viewerAddr: "192.168.1.42",
  mediaTransport: "udp",
  state: "running",
  fps: 60,
  kbps: 11400,
  dropped: 0,
  inputEnabled: true,
  inputRateHz: 120,
};
const offlineDetail = params.has("offline") ? (params.get("offlineDetail") ?? "") : "";
const snapshot = {
  runtime: { connected: !params.has("offline"), port: params.has("offline") ? 0 : 7777, detail: offlineDetail },
  sessions: firstRun ? [] : [session],
  inputRequests: [],
  pendingPairings: params.has("pending")
    ? [{ offer_id: "pend-1", device_name: "Pixel 9", requested_at: "10:30" }]
    : [],
  pairedState: { revision: 4, devices: [] },
  sources: [{ sourceId: "dp-1", index: 0, name: "Display 1 (DP-1)", width: 2560, height: 1440 }],
  controlPort: 7777,
  lanIp: "192.168.1.24",
  screenPermission: true,
  inputPermission: true,
  fileShareEnabled: true,
  shareQueue: [],
  partialErrors: [],
};
const streamStates = {
  wait: { active: true, framesRendered: 0, inputEnabled: true },
  control: { active: true, framesRendered: 3, inputEnabled: false },
  controlRejected: { active: true, framesRendered: 3, inputEnabled: false },
  requestFailedEarly: { active: true, framesRendered: 0, inputEnabled: false, commandError: "requestInputEnable rejected by host" },
  openFailed: { active: true, framesRendered: 0, inputEnabled: false, error: "decoder unavailable" },
  requestFailed: { active: true, framesRendered: 5, inputEnabled: false, commandError: "requestInputEnable rejected by host" },
  terminated: { active: false, framesRendered: 12, inputEnabled: false, terminatedReason: "stopped" },
  endedSilently: { active: false, framesRendered: 0, inputEnabled: false },
  unauthorized: { active: false, framesRendered: 0, inputEnabled: false, commandError: "unauthorized: 다시 페어링해 주세요." },
  unauthorizedLate: { active: false, framesRendered: 3, inputEnabled: false, commandError: "unauthorized: 다시 페어링해 주세요." },
  live: { active: true, framesRendered: 9, inputEnabled: false },
};
const io = {
  calls: [],
  offers: 0,
  clipboard: null,
  controlGranted: null,
  controlError: null,
  controlThrow: null,
  reconnectOutcome: null,
  reconnected: false,
  deferCatalog: false,
  deferOpenStream: false,
  deferPairing: false,
  deferStop: false,
  pendingCatalogs: [],
  pendingOpens: [],
  pendingPair: [],
  pendingStops: [],
  pairStatus: "idle",
  trayActions: [],
  resolvePair(status) {
    this.pairStatus = status;
  },
  grantControl() {
    this.controlGranted = true;
  },
  resolvePairing() {
    this.pendingPair.shift()?.(nextOffer());
  },
  computers: params.has("twoComputers") ? [computer, secondComputer] : [computer],
  catalog: params.has("unauthorized")
    ? { status: "unauthorized", unauthorized: true, error: "", displays: [] }
    : {
        status: "ok",
        unauthorized: false,
        error: "",
        displays: params.has("twoDisplays") ? [display, secondDisplay] : [display],
      },
};
window.unikitIo = io;

function record(name) {
  return (...args) => {
    io.calls.push([name, ...args]);
  };
}

function nextOffer() {
  io.offers += 1;
  const code = String(482912 + io.offers);
  return { offer_id: `offer-${io.offers}`, qr_payload: `leftcar://pair?code=${code}`, code, expires_in_secs: expiresIn };
}

function streamState(options = {}) {
  const scenario = io.reconnected
    ? streamStates.live
    : (streamStates[streamScenario] ?? streamStates.wait);
  return {
    active: true,
    host: options.host ?? computer.host,
    port: options.port ?? computer.port,
    surfaceName: options.surfaceName ?? "leftcar-viewer",
    width: options.width ?? display.width,
    height: options.height ?? display.height,
    fps: 60,
    framesRendered: 0,
    inputEnabled: false,
    rttMs: null,
    error: null,
    commandError: null,
    terminatedReason: null,
    ...scenario,
    inputEnabled: io.controlGranted ?? scenario.inputEnabled ?? false,
    commandError: io.controlError ?? scenario.commandError ?? null,
  };
}

const bridge = {
  panelCall: async (command, args) => {
    io.calls.push(["panelCall", command, args]);
    return null;
  },
  loadHostSnapshot: async () => {
    io.calls.push(["loadHostSnapshot"]);
    return structuredClone(snapshot);
  },
  loadSettings: async () => ({ clipboardShare: true, privacyCurtain: false, streamingBadge: true, wanAccess: false }),
  loadExperiments: async () => ({ maxEncodeInFlight: null, frameTrace: false }),
  setExperiments: async (experiment) => experiment,
  requestInputPermission: async () => true,
  beginPairing: async () => {
    io.calls.push(["beginPairing"]);
    if (io.deferPairing) return new Promise((resolve) => io.pendingPair.push(resolve));
    return nextOffer();
  },
  cancelPairing: async (offerId) => {
    io.calls.push(["cancelPairing", offerId]);
  },
  renderQrMatrix: async () => ({ size: 21, modules: "110010010010010010011".repeat(21) }),
  approvePendingPairing: async () => undefined,
  rejectPendingPairing: async () => undefined,
  setSourceGrants: async () => ({ credentialId: "cred-1", stateRevision: 5, sourceIds: [], revision: 3, reviewRequired: false, input: true }),
  revokePairedDevice: async () => ({ removedDevices: [], stateRevision: 5, persistenceErrors: [] }),
  revokeAllDevices: async () => ({ removedDevices: [], stateRevision: 5, persistenceErrors: [] }),
  setSessionInput: async () => undefined,
  setSessionQuality: async () => undefined,
  forceStopSession: async () => undefined,
  setFileShare: async () => undefined,
  addShareFiles: async () => ({ entries: [], rejected: [] }),
  removeShareFile: async () => undefined,
  setSetting: async () => undefined,
  setLanguage: async (language) => {
    io.calls.push(["setLanguage", language]);
  },
  copyText: (text) => {
    io.calls.push(["copyText", text]);
    io.clipboard = text;
    return true;
  },
  setWindowTitle: record("setWindowTitle"),
  setWindowFullscreen: record("setWindowFullscreen"),
  setWindowAlwaysOnTop: record("setWindowAlwaysOnTop"),
  listViewerComputers: async () => {
    io.calls.push(["listViewerComputers"]);
    return [...io.computers];
  },
  saveViewerComputer: async (next) => {
    io.calls.push(["saveViewerComputer", next]);
    if (!io.computers.some((entry) => entry.host === next.host && entry.port === next.port)) {
      io.computers = [...io.computers, next];
    }
    return [...io.computers];
  },
  forgetViewerComputer: async (host, port) => {
    io.calls.push(["forgetViewerComputer", host, port]);
    io.computers = io.computers.filter((entry) => entry.host !== host || entry.port !== port);
    return [...io.computers];
  },
  probeComputer: async (host, port) => ({ reachable: true, latency: 4, error: "" }),
  discoverViewerComputers: async () => [],
  pairViewerComputer: async (host, port, code, deviceName) => {
    io.calls.push(["pairViewerComputer", host, port, code, deviceName]);
    io.pairStatus = "pending";
    return { status: "pending", detail: "" };
  },
  viewerPairState: async () => {
    io.calls.push(["viewerPairState"]);
    return { status: io.pairStatus, detail: "" };
  },
  cancelViewerPair: async () => {
    io.calls.push(["cancelViewerPair"]);
    return true;
  },
  loadViewerCatalog: async (host, port) => {
    io.calls.push(["loadViewerCatalog", host, port]);
    if (io.deferCatalog) {
      return new Promise((resolve) => io.pendingCatalogs.push(() => resolve(structuredClone(io.catalog))));
    }
    return structuredClone(io.catalog);
  },
  openViewerStream: async (options) => {
    io.calls.push(["openViewerStream", options]);
    if (io.deferOpenStream) {
      return new Promise((resolve) => io.pendingOpens.push(() => resolve(streamState(options))));
    }
    if (io.reconnectOutcome === "ok") io.reconnected = true;
    else if (io.reconnectOutcome) throw new Error(io.reconnectOutcome);
    return streamState(options);
  },
  closeViewerStream: async () => {
    io.calls.push(["closeViewerStream"]);
    return true;
  },
  viewerStreamState: async () => {
    io.calls.push(["viewerStreamState"]);
    return streamState();
  },
  setViewerControl: async (enabled) => {
    io.calls.push(["setViewerControl", enabled]);
    if (io.controlThrow) throw new Error(io.controlThrow);
    if (streamScenario === "controlRejected" && enabled) {
      io.controlError = "requestInputEnable rejected by host";
    }
    return true;
  },
  forceStopSession: async (session) => {
    io.calls.push(["forceStopSession", session]);
    if (io.deferStop) {
      await new Promise((resolve) => io.pendingStops.push(resolve));
    }
    snapshot.sessions = snapshot.sessions.filter((item) => item.session !== session);
  },
  updateTray: async (snapshot) => {
    io.calls.push(["updateTray", snapshot]);
    return { ok: true, detail: "" };
  },
  takeTrayActions: () => {
    const actions = io.trayActions;
    io.trayActions = [];
    return actions;
  },
  showWindow: () => {
    io.calls.push(["showWindow"]);
  },
  quit: () => {
    io.calls.push(["quit"]);
  },
  sendViewerInput: async (input) => {
    io.calls.push(["sendViewerInput", input]);
    return true;
  },
};

function Fixture() {
  const [mounted, setMounted] = useState(true);
  window.mountUnikit = setMounted;
  return mounted ? <UnikitDesktopApp bridge={bridge} initialLanguage={language} /> : null;
}

createRoot(document.getElementById("root")).render(<Fixture />);
