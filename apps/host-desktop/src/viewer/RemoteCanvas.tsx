import { useEffect, useRef } from "react";
import type { StreamWindow } from "./stream";
import type { Scale } from "./protocol";
import { frameLoop } from "./frameLoop";

function position(event: MouseEvent, canvas: HTMLCanvasElement) {
  const rect = canvas.getBoundingClientRect();
  return [(event.clientX - rect.left) / rect.width, (event.clientY - rect.top) / rect.height];
}

export function RemoteCanvas({ model, scale, label }: { model: StreamWindow; scale: Scale; label: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    const viewport = canvas?.parentElement;
    const ctx = canvas?.getContext("2d", { alpha: false });
    if (!canvas || !viewport || !ctx) return;
    let stopped = false;
    let paintedUs: number | null = null;
    const resize = () => {
      const ratio = scale === "native" ? 1 / window.devicePixelRatio :
        Math.min(viewport.clientWidth / canvas.width, viewport.clientHeight / canvas.height);
      canvas.style.width = `${canvas.width * ratio}px`;
      canvas.style.height = `${canvas.height * ratio}px`;
    };
    const observer = new ResizeObserver(resize);
    observer.observe(viewport);
    const draw = async () => {
      const size = [viewport.clientWidth, viewport.clientHeight].map(n => Math.round(n * window.devicePixelRatio));
      const packet = await model.frame(size, paintedUs);
      if (stopped) return;
      paintedUs = null;
      if (packet.byteLength) {
        const start = performance.now();
        const header = new DataView(packet);
        const width = header.getUint32(0, true);
        const height = header.getUint32(4, true);
        if (canvas.width !== width || canvas.height !== height) {
          canvas.width = width;
          canvas.height = height;
          resize();
        }
        ctx.putImageData(new ImageData(new Uint8ClampedArray(packet, 8), width, height), 0, 0);
        paintedUs = Math.round((performance.now() - start) * 1000);
      }
    };
    const pointer = (event: PointerEvent) => {
      if (event.type === "pointerdown") {
        event.preventDefault();
        canvas.setPointerCapture(event.pointerId);
      }
      const mask = [1, 4, 2, 8, 16][event.button];
      model.pointer(position(event, canvas), mask ? [mask, event.type === "pointerdown"] : undefined);
    };
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 10 : 1000;
      model.pointer(position(event, canvas), undefined, [-event.deltaX, -event.deltaY].map(n => Math.round(n * unit)));
    };
    const menu = (event: MouseEvent) => event.preventDefault();
    canvas.addEventListener("contextmenu", menu);
    canvas.addEventListener("pointerdown", pointer);
    canvas.addEventListener("pointerup", pointer);
    canvas.addEventListener("pointermove", pointer);
    canvas.addEventListener("pointercancel", model.deactivate);
    canvas.addEventListener("wheel", wheel, { passive: false });
    const stop = frameLoop(draw, error => {
      model.deactivate();
      model.receive({ kind: "stream", state: "failed", reason: String(error) });
    });
    return () => {
      stopped = true;
      stop();
      observer.disconnect();
      canvas.removeEventListener("contextmenu", menu);
      canvas.removeEventListener("pointerdown", pointer);
      canvas.removeEventListener("pointerup", pointer);
      canvas.removeEventListener("pointermove", pointer);
      canvas.removeEventListener("pointercancel", model.deactivate);
      canvas.removeEventListener("wheel", wheel);
    };
  }, [model, scale]);
  return <div className="v-surface"><canvas ref={ref} aria-label={label} /></div>;
}
