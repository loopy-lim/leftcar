import { cleanup, signal, Text, View, type KeyEvent, type Point, type ViewRef } from "nsh";
import { currentWindow, Window } from "nsh/desktop";
import { RemotePicture, ViewerBridge, type StreamState } from "leftcar-host-native";
import { t } from "../i18n";
import type { DesktopComputer, RemoteDisplay } from "../types";
import { FrameMark } from "../ui/icons";
import { Button } from "../ui/primitives";

export function openRemoteScreen(computer: DesktopComputer, display: RemoteDisplay) {
  const id = JSON.stringify([computer.host, computer.port, display.sourceId ?? display.index]);
  Window.open(() => <RemoteScreen computer={computer} display={display} />, {
    id: `viewer-${id}`,
    title: `${computer.name} · ${display.name}`,
    defaultSize: { width: 1024, height: 640 },
    minSize: { width: 440, height: 280 },
  });
}

export function RemoteScreen(props: { computer: DesktopComputer; display: RemoteDisplay }) {
  const win = currentWindow();
  const id = signal(0);
  const state = signal<StreamState | null>(null);
  const failure = signal("");
  const captured = signal(false);
  const details = signal(false);
  const diagnostics = signal("");
  function describe(s: StreamState) {
    const decode = s.decodeUs == null ? "—" : `${(s.decodeUs / 1000).toFixed(1)} ms`;
    const rtt = s.rttMs == null ? "—" : `${s.rttMs} ms`;
    const labels = t().desktopViewer;
    return `${s.width} × ${s.height} · ${s.decoder} · RTT ${rtt} · ${labels.decode} ${decode} · ${labels.gaps} ${s.frameGaps} · ${labels.drops} ${s.inputDrops}`;
  }
  const enabled = () => state()?.enabled && !state()?.pending;
  let picture: ViewRef | undefined;
  let bounds = { width: 0, height: 0 };
  let pressed = false;

  function send(event: object) {
    if (!id() || !enabled()) return;
    try {
      ViewerBridge.streamInput(id(), JSON.stringify(event));
    } catch (error) {
      failure.set(String(error));
      stop();
    }
  }
  function release() {
    if (!captured()) return;
    captured.set(false);
    pressed = false;
    send({ kind: "release" });
  }
  function stop() {
    release();
    if (id()) ViewerBridge.closeStream(id());
    id.set(0);
    state.set(null);
  }
  function refresh() {
    if (!id()) return;
    try {
      const next = ViewerBridge.streamState(id());
      if (next.error != null) throw new Error(next.error === "missing-openh264" ? t().desktopViewer.missingCodec : next.error);
      if (!next.enabled) release();
      if (details() && next.width) diagnostics.set(describe(next));
      const last = state();
      if (!last || last.width !== next.width || last.height !== next.height ||
          last.enabled !== next.enabled || last.pending !== next.pending) {
        state.set(next);
      }
    } catch (error) {
      failure.set(String(error));
      stop();
    }
  }
  function start() {
    failure.set("");
    try {
      const { computer, display } = props;
      id.set(ViewerBridge.openStream(computer.host, computer.port, display.sourceId ?? null, display.index));
      refresh();
    } catch (error) {
      failure.set(String(error));
    }
  }
  function control() {
    release();
    try {
      ViewerBridge.streamControl(id(), !state()?.enabled);
      refresh();
    } catch (error) {
      failure.set(String(error));
      stop();
    }
  }
  function position(point: Point) {
    const frame = state();
    if (!frame?.width || !frame.height || !bounds.width || !bounds.height) return null;
    const scale = Math.min(bounds.width / frame.width, bounds.height / frame.height);
    const x = (point.x - bounds.width / 2) / (frame.width * scale) + 0.5;
    const y = (point.y - bounds.height / 2) / (frame.height * scale) + 0.5;
    if (!pressed && (x < 0 || x > 1 || y < 0 || y > 1)) return null;
    const norm = (value: number) => Math.round(Math.min(1, Math.max(0, value)) * 65535);
    return { x: norm(x), y: norm(y) };
  }
  function button(point: Point, down: boolean) {
    if (!enabled() || (!down && !pressed)) return;
    const coords = position(point);
    if (!coords) return;
    if (down) {
      picture?.focus();
      captured.set(true);
    }
    pressed = down;
    send({ kind: "button", ...coords, down });
  }
  function key(e: KeyEvent, down: boolean) {
    if (!captured()) return;
    if (e.code === "Escape" || e.cancelled) return release();
    const m = e.modifiers;
    const meta = (m.shift ? 1 : 0) | (m.alt ? 2 : 0) | (m.control ? 4096 : 0) | (m.platform ? 65536 : 0);
    send({ kind: "key", code: e.code, meta, down, repeat: e.repeat });
  }
  start();
  const timer = setInterval(refresh, 150);
  const off = win.on("focusChange", ({ focused }) => { if (!focused) release(); });
  cleanup(() => {
    clearInterval(timer);
    off();
    stop();
  });

  return (
    <View class="flex-1 bg-background" testID="remote-screen">
      <View class="flex-row flex-wrap items-center justify-between gap-2 border-b border-line bg-card px-3 py-2">
        <If when={state()?.width}>
          <Button
            testID="remote-control"
            variant={state()?.enabled ? "danger" : "primary"}
            size="compact"
            icon={state()?.enabled ? "stop" : "keyboard"}
            disabled={state()?.pending}
            label={state()?.pending ? t().desktopViewer.pending : state()?.enabled ? t().desktopViewer.stop : t().desktopViewer.request}
            onPress={control}
          />
          <If when={enabled()}>
            <Text class="text-xs text-muted-foreground">{captured() ? t().desktopViewer.release : t().desktopViewer.capture}</Text>
          </If>
          <Button testID="remote-details" icon="activity" size="compact" variant="ghost"
            label={details() ? t().desktopViewer.collapse : t().desktopViewer.details}
            onPress={() => { details.set(!details()); refresh(); }} />
        </If>
        <Button testID="remote-close" icon="x" size="compact" label={t().common.disconnect} onPress={() => { stop(); win.close(); }} />
      </View>
      <If when={details() && !!state()?.width}>
        <Text testID="remote-metrics" class="px-3 pb-2 text-xs tabular-nums text-muted-foreground">{diagnostics()}</Text>
      </If>
      <If when={!!state()?.width} else={
        <View class="flex-1 items-center justify-center gap-3 bg-background p-5">
          <FrameMark width={40} />
          <Text class="text-base font-semibold text-foreground">{failure() ? t().desktopViewer.failed : t().desktopViewer.waiting}</Text>
          <If when={failure()}>
            <Text class="text-sm text-muted-foreground">{failure()}</Text>
            <Button testID="remote-retry" variant="primary" icon="refresh" label={t().common.retry} onPress={start} />
          </If>
        </View>
      }>
        <View
          class="min-h-0 flex-1 bg-black"
          testID="remote-input"
          ref={(node) => { picture = node; }}
          focusable={!!enabled()}
          captureKeys={captured() ? "all" : "none"}
          onBlur={release}
          onLayout={({ bounds: box }) => { bounds = box.size; }}
          onPressDown={(e) => button(e.position, true)}
          onPressUp={(e) => button(e.position, false)}
          onMouseLeave={release}
          onMouseMove={(e) => {
            if (!captured()) return;
            const coords = position(e.position);
            if (coords) send({ kind: "move", ...coords, buttons: pressed ? 1 : 0 });
          }}
          onWheel={(e) => {
            if (!captured()) return;
            const factor = e.deltaMode === "lines" ? 1000 : 25;
            send({ kind: "wheel", h: Math.round(e.delta.x * factor), v: Math.round(-e.delta.y * factor) });
          }}
          onKeyDown={(e) => key(e, true)}
          onKeyUp={(e) => key(e, false)}
        >
          <RemotePicture streamId={id()} class="flex-1" />
        </View>
      </If>
    </View>
  );
}
