import {
  defaults,
  hasPicture,
  Observable,
  type Api,
  type Format,
  type Scale,
  type ViewerEvent,
  type WindowState,
} from "./protocol";

type Model = WindowState & {
  ready: boolean;
  presented: boolean;
  capture: boolean;
  action: "request" | "release" | null;
  releaseFailure?: string;
  diagnostic?: string;
  format?: Format;
  error: string;
};
type Key = Pick<
  KeyboardEvent,
  "code" | "shiftKey" | "altKey" | "ctrlKey" | "metaKey" | "repeat" | "preventDefault"
>;
export function modifiers(key: Key) {
  return (
    (key.shiftKey ? 1 : 0) | (key.altKey ? 2 : 0) | (key.ctrlKey ? 0x1000 : 0) | (key.metaKey ? 0x10000 : 0)
  );
}

export class StreamWindow extends Observable<Model> {
  constructor(private readonly api: Api) {
    super({
      ...defaults,
      ready: false,
      presented: false,
      capture: false,
      action: null,
      error: "",
    });
  }
  frame(viewport: number[], paintedUs: number | null) {
    return this.api<ArrayBuffer>("viewer_frame", { viewport, paintedUs });
  }
  pointer(position: number[], button?: [number, boolean], scroll?: number[]) {
    if (this.canCapture) void this.api("viewer_pointer", { position, button, scroll }).catch(this.fail);
  }
  initialize(snapshot: WindowState) {
    this.diagnosticsOverride = !!snapshot.overrides?.diagnostics;
    this.scaleOverride = !!snapshot.overrides?.scale;
    this.update({ ...snapshot, ready: true });
    if (snapshot.stats) this.receive({ ...snapshot.stats, kind: "stats" });
    this.receive({ ...(snapshot.stream ?? { state: "connecting" }), kind: "stream" });
  }
  readonly fail = (error: unknown) => this.update({ error: String(error) });
  receive(event: ViewerEvent) {
    if (event.kind === "stream") {
      const picture = hasPicture(event.state);
      const format =
        event.width && event.height && event.fps
          ? { width: event.width, height: event.height, fps: event.fps }
          : this.value.format;
      if (event.state !== "controlling") this.deactivate();
      this.update({
        stream: event,
        format,
        presented: this.value.presented || picture || event.state === "ended",
        action: event.state === "controlling" && this.value.action === "release" ? "release" : null,
        releaseFailure: event.state === "controlling" ? this.value.releaseFailure : undefined,
        diagnostic: event.diagnostic,
      });
      if (this.videoVisible !== picture) {
        this.videoVisible = picture;
        void this.api("viewer_set_video_visible", { visible: picture }).catch(this.fail);
      }
    } else if (event.kind === "settings" && event.view) {
      if (!this.diagnosticsOverride && this.value.diagnostics !== event.view.diagnostics)
        this.update({ diagnostics: event.view.diagnostics });
      if (!this.scaleOverride && this.value.scaleMode !== event.view.scale)
        this.update({ scaleMode: event.view.scale });
    } else if (event.kind === "capture") {
      if (event.click && this.canCapture && !this.captureRequested) {
        this.captureRequested = true;
        void this.api("viewer_set_capture", { active: true }).catch((e) => {
          this.captureRequested = false;
          this.fail(e);
        });
      } else if (!event.click) {
        if (!event.active) this.captureRequested = false;
        const capture = event.active && this.canCapture && this.captureRequested;
        this.update({ capture });
        if (event.active && !capture) void this.api("viewer_set_capture", { active: false }).catch(this.fail);
      }
    } else if (event.kind === "control") {
      this.captureRequested = false;
      this.update({ action: null, releaseFailure: event.message, capture: false });
    } else if (event.kind === "diagnostic") {
      this.update({ diagnostic: event.message });
    } else if (event.kind === "stats") {
      const format =
        event.width && event.height && event.streamFps
          ? { width: event.width, height: event.height, fps: event.streamFps }
          : this.value.format;
      this.update({ stats: event, format });
    } else if (event.kind === "reconfigured") {
      this.update({ format: event, diagnostic: undefined });
    }
  }
  private captureRequested = false;
  private diagnosticsOverride = false;
  private scaleOverride = false;
  private scaleChange = 0;
  private videoVisible?: boolean;
  private bar?: string;
  private barChange: { collapsed?: boolean; diagnostics?: boolean } = {};
  private get canCapture() {
    return this.value.stream?.state === "controlling" && !this.value.action;
  }
  private get forwarding() {
    return this.canCapture && this.value.capture;
  }
  private releaseKeys() {
    if (!this.value.capture) return;
    this.update({ capture: false });
    void this.api("viewer_input", { keys: [], texts: [], releaseAll: true }).catch(this.fail);
  }
  readonly deactivate = () => {
    if (!this.value.capture && !this.captureRequested) return;
    this.captureRequested = false;
    this.releaseKeys();
    void this.api("viewer_set_capture", { active: false }).catch(this.fail);
  };
  key(key: Key, down: boolean) {
    if (!this.forwarding || key.code === "F11") return;
    key.preventDefault();
    if (key.code === "Escape") {
      this.deactivate();
      return;
    }
    void this.api("viewer_input", {
      keys: [{ code: key.code, meta: modifiers(key), down, repeat: key.repeat }],
      texts: [],
    }).catch(this.fail);
  }
  text(text: string) {
    if (this.forwarding && text) void this.api("viewer_input", { keys: [], texts: [text] }).catch(this.fail);
  }
  control() {
    if (this.value.action || !["controlling", "viewOnly"].includes(this.value.stream?.state ?? "")) return;
    const action = this.value.stream?.state === "controlling" ? "release" : "request";
    if (action === "release") this.deactivate();
    this.update({ action, releaseFailure: undefined, error: "" });
    void this.api("viewer_control", { action }).catch((error) => {
      if (action === "release") this.update({ action: null, releaseFailure: String(error) });
      else this.update({ action: null, error: String(error) });
    });
  }
  size(height: number) {
    const { dock } = this.value;
    if (!this.value.ready || (this.bar === `${dock}:${height}` && !Object.keys(this.barChange).length))
      return;
    this.bar = `${dock}:${height}`;
    const change = this.barChange;
    this.barChange = {};
    void this.api("viewer_set_bar", { dock, height, ...change }).catch(this.fail);
  }
  toggleDock() {
    this.update({ dock: this.value.dock === "top" ? "bottom" : "top" });
  }
  toggleCollapsed() {
    const collapsed = !this.value.collapsed;
    this.barChange.collapsed = collapsed;
    this.update({ collapsed });
  }
  toggleDiagnostics() {
    this.diagnosticsOverride = true;
    const diagnostics = !this.value.diagnostics;
    this.barChange.diagnostics = diagnostics;
    this.update({ diagnostics });
    if (!hasPicture(this.value.stream?.state ?? "connecting")) this.size(this.value.collapsed ? 12 : 30);
  }
  scale(scaleMode: Scale) {
    this.scaleOverride = true;
    this.setScale(scaleMode);
  }
  private setScale(scaleMode: Scale) {
    const change = ++this.scaleChange;
    void this.api("viewer_set_policy", { maxFps: this.value.maxFps, scaleMode })
      .then(() => {
        if (change === this.scaleChange) this.update({ scaleMode });
      })
      .catch(this.fail);
  }
  toggleWindow(key: "fullscreen" | "alwaysOnTop") {
    const on = !this.value[key];
    const command = key === "fullscreen" ? "viewer_fullscreen" : "viewer_always_on_top";
    void this.api(command, { on })
      .then(() => this.update({ [key]: on }))
      .catch(this.fail);
  }
  async close() {
    this.deactivate();
    try {
      await this.api("viewer_close_display");
      await this.api("viewer_close_window");
    } catch (error) {
      this.fail(error);
    }
  }
  async retry() {
    const { computer, display, maxFps } = this.value;
    if (!computer || !display) return;
    this.update({ presented: false, stats: undefined, format: undefined, error: "" });
    this.receive({ kind: "stream", state: "connecting" });
    try {
      await this.api("viewer_open_display", { computer, display, fps: maxFps });
    } catch (error) {
      this.receive({ kind: "stream", state: "failed", reason: String(error) });
    }
  }
}
