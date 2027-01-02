import { useEffect, useLayoutEffect, useRef, useSyncExternalStore } from "react";
import {
  getTranslation,
  interpolate,
  type SupportedLanguage,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import { Button } from "../ui/primitives";
import { firewallRule, hasPicture, portRange, problem, udpProofFailed, validUdpPorts, type Stream } from "./protocol";
import { desktopCopy, dockLabel, fitIdentity } from "./labels";
import { StreamWindow } from "./stream";
import { RemoteCanvas } from "./RemoteCanvas";

type Props = { model: StreamWindow; t: TranslationSchema };

function Identity({ computer, display }: { computer: string; display: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    const ctx = document.createElement("canvas").getContext("2d");
    if (!el || !ctx) return;
    const measure = () => {
      const style = getComputedStyle(el);
      ctx.font = `${style.fontSize} ${style.fontFamily}`;
      el.textContent = fitIdentity([computer, display], el.clientWidth, (s) => ctx.measureText(s).width);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [computer, display]);
  return <span className="v-identity" ref={ref} />;
}

function Diagnostics({ model, t }: Props) {
  const { stats, format, stream, diagnostic, alwaysOnTop, fullscreen } = model.snapshot();
  const d = t.desktopViewer;
  const metrics = [
    ["FPS", stats?.fps?.toFixed(1)],
    ["RTT", stats?.rttMs != null ? `${stats.rttMs} ms` : null],
    ["AU", stats?.aus],
    [d.gaps, stats?.gaps],
    [d.drops, stats?.inputDrops],
    [d.decode, stats?.decodeMs != null ? `${stats.decodeMs.toFixed(1)} ms` : null],
    [d.upload, stats?.uploadMs != null ? `${stats.uploadMs.toFixed(1)} ms` : null],
  ];
  return (
    <section className="v-diag" aria-label={d.details}>
      <div className="v-diag-format">
        {format && (
          <strong>
            {format.width}×{format.height} @ {format.fps}fps
          </strong>
        )}
        <span>
          {d.decoder}: {stats?.decoder || stream?.decoder || "—"}
        </span>
      </div>
      <dl>
        {metrics.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>{value ?? "—"}</dd>
          </div>
        ))}
      </dl>
      {!!stats?.inputDrops && <p>{interpolate(d.lost, { n: stats.inputDrops })}</p>}
      {diagnostic && <p>{diagnostic}</p>}
      {stream?.recovery && <p>{problem(stream.recovery, d, stats?.decoder)}</p>}
      <div className="v-diag-actions">
        <button type="button" aria-pressed={fullscreen} onClick={() => model.toggleWindow("fullscreen")}>
          ↗ {d.fullscreen} (F11)
        </button>
        <label>
          <input type="checkbox" checked={alwaysOnTop} onChange={() => model.toggleWindow("alwaysOnTop")} />{" "}
          {d.onTop}
        </label>
      </div>
    </section>
  );
}

function Controls({ model, t, language }: Props & { language: SupportedLanguage }) {
  const { dock, collapsed, computer, display, stream, scaleMode, diagnostics, capture, action } =
    model.snapshot();
  const d = t.desktopViewer;
  const identity = <Identity computer={computer?.name ?? ""} display={display?.name ?? ""} />;
  if (collapsed)
    return (
      <button
        className="v-handle"
        type="button"
        aria-expanded={false}
        onClick={() => model.toggleCollapsed()}
      >
        {identity}
        <span>
          {dock === "bottom" ? "⌃" : "⌄"} {d.openControls}
        </span>
      </button>
    );
  const pending = stream?.state === "pendingControl" || action === "request";
  const controlling = stream?.state === "controlling";
  return (
    <div className="v-bar">
      {pending ? (
        <>
          <strong role="status">{d.pending}</strong>
          <span className="v-hint v-approval-hint">{d.approve}</span>
        </>
      ) : (
        <button type="button" className="v-control" disabled={!!action} onClick={() => model.control()}>
          {controlling ? `■ ${d.stop}` : `→ ${d.request}`}
        </button>
      )}
      <div className="v-scale">
        <button type="button" aria-pressed={scaleMode === "fit"} onClick={() => model.scale("fit")}>
          {d.fit}
        </button>
        <button type="button" aria-pressed={scaleMode === "native"} onClick={() => model.scale("native")}>
          1:1
        </button>
      </div>
      <button type="button" aria-label={dockLabel(dock, d)} onClick={() => model.toggleDock()}>
        <span className="v-dock-wide">{dockLabel(dock, d)}</span>
        <span className="v-dock-short">
          {dock === "bottom" ? `↑ ${desktopCopy[language].dockTop}` : `↓ ${desktopCopy[language].dockBottom}`}
        </span>
      </button>
      <button type="button" aria-expanded={diagnostics} onClick={() => model.toggleDiagnostics()}>
        ☰ {d.details}
      </button>
      <button
        type="button"
        title={d.collapse}
        aria-label={d.collapse}
        onClick={() => model.toggleCollapsed()}
      >
        − {desktopCopy[language].hide}
      </button>
      {identity}
      {controlling && <span className="v-hint">{capture ? d.release : d.capture}</span>}
      <button
        type="button"
        aria-label={t.common.disconnect}
        title={t.common.disconnect}
        onClick={() => void model.close()}
      >
        ×<span className="v-disconnect"> {t.common.disconnect}</span>
      </button>
    </div>
  );
}

function FirewallGuide({ host, stream, d }: { host?: string; stream: Stream | null; d: TranslationSchema["desktopViewer"] }) {
  if (!stream || stream.state === "connecting" || !udpProofFailed(stream.reason) || !validUdpPorts(stream.udpPorts)) return null;
  const ports = stream.udpPorts;
  const rule = firewallRule(host, ports);
  return (
    <details className="v-firewall">
      <summary>{d.firewallGuide}</summary>
      <p>{interpolate(d.firewallAdvice, { range: portRange(ports) })}</p>
      {rule && <><p>{d.firewallUfw}</p><code>{rule}</code></>}
    </details>
  );
}

function NoPicture({ model, t }: Props) {
  const { stream, computer, display, presented, stats, error, diagnostics } = model.snapshot();
  const d = t.desktopViewer;
  const waiting = !stream || stream.state === "connecting";
  const title = waiting ? d.waiting : presented ? d.ended : d.failed;
  return (
    <main className="v-recovery">
      <div>
        <h1>{title}</h1>
        <p>{[computer?.name, display?.name].filter(Boolean).join(" · ")}</p>
        {stream?.reason && <p>{problem(stream.reason, d, stats?.decoder ?? stream.decoder)}</p>}
        {error && <p role="alert">{error}</p>}
        <div className="v-recovery-actions">
          {!waiting && computer && display && (
            <Button onClick={() => void model.retry()}>→ {t.common.retry}</Button>
          )}
          <Button variant="secondary" onClick={() => void model.close()}>
            × {t.common.disconnect}
          </Button>
          {(stream?.recovery || stats || diagnostics) && (
            <Button variant="ghost" aria-expanded={diagnostics} onClick={() => model.toggleDiagnostics()}>
              ☰ {d.details}
            </Button>
          )}
        </div>
        <FirewallGuide host={computer?.host} stream={stream} d={d} />
        {diagnostics && <Diagnostics model={model} t={t} />}
      </div>
    </main>
  );
}

export function StreamView({ model, language }: { model: StreamWindow; language: SupportedLanguage }) {
  const t = getTranslation(language);
  const state = useSyncExternalStore(model.subscribe, model.snapshot, model.snapshot);
  const ref = useRef<HTMLElement>(null);
  const keyboard = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    if (state.capture) keyboard.current?.focus({ preventScroll: true });
  }, [state.capture]);
  const picture = hasPicture(state.stream?.state ?? "connecting");
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !picture) return;
    const resize = () => model.size(Math.ceil(el.getBoundingClientRect().height));
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(el);
    return () => observer.disconnect();
  }, [model, picture, state.dock, state.collapsed, state.diagnostics]);
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.code === "F11") {
        e.preventDefault();
        if (!e.repeat) model.toggleWindow("fullscreen");
      } else model.key(e, true);
    };
    const up = (e: KeyboardEvent) => model.key(e, false);
    const text = (e: CompositionEvent) => model.text(e.data);
    const hide = () => {
      if (document.hidden) model.deactivate();
    };
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("compositionend", text);
    window.addEventListener("blur", model.deactivate);
    document.addEventListener("visibilitychange", hide);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("compositionend", text);
      window.removeEventListener("blur", model.deactivate);
      document.removeEventListener("visibilitychange", hide);
      model.deactivate();
    };
  }, [model]);
  if (!picture) return <NoPicture model={model} t={t} />;
  const strip = (
    <main ref={ref} className="v-strip" data-dock={state.dock} onPointerDownCapture={model.deactivate}>
      {state.capture && (
        <input
          ref={keyboard}
          className="v-ime"
          aria-label={t.viewer.remoteInputLabel}
          tabIndex={-1}
          autoComplete="off"
          spellCheck={false}
          onBlur={model.deactivate}
          onInput={(event) => {
            if (!(event.nativeEvent as InputEvent).isComposing) event.currentTarget.value = "";
          }}
        />
      )}
      <Controls model={model} t={t} language={language} />
      {state.diagnostics && !state.collapsed && <Diagnostics model={model} t={t} />}
      {state.releaseFailure && !state.collapsed && (
        <p className="v-strip-error" role="alert">
          {desktopCopy[language].releaseFailed}: {state.releaseFailure}
        </p>
      )}
      {state.error && !state.collapsed && (
        <p className="v-strip-error" role="alert">
          {state.error}
        </p>
      )}
    </main>
  );
  if (!state.canvas) return strip;
  return (
    <div className="v-playback" data-dock={state.dock}>
      {strip}
      <RemoteCanvas model={model} scale={state.scaleMode} label={state.display?.name ?? t.desktopViewer.viewer} />
    </div>
  );
}
