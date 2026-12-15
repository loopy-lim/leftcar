import { Canvas, Path2D, token } from "nsh";

export type IconName =
  | "activity"
  | "alert"
  | "check"
  | "chevron-down"
  | "chevron-left"
  | "chevron-right"
  | "chevron-up"
  | "copy"
  | "eye-off"
  | "folder"
  | "globe"
  | "keyboard"
  | "laptop"
  | "monitor"
  | "monitor-play"
  | "monitor-up"
  | "moon"
  | "plus"
  | "qr-code"
  | "refresh"
  | "settings"
  | "shield"
  | "sliders"
  | "stop"
  | "sun"
  | "trash"
  | "usb"
  | "wifi"
  | "x";

export type IconTone = "default" | "muted" | "onPrimary" | "onDanger" | "danger" | "live" | "warning";

const ICON_PATHS: Record<IconName, readonly string[]> = {
  activity: ["M22 12h-4l-3 9L9 3l-3 9H2"],
  alert: ["M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z", "M12 9v4", "M12 17h.01"],
  check: ["M20 6 9 17l-5-5"],
  "chevron-down": ["m6 9 6 6 6-6"],
  "chevron-left": ["m15 18-6-6 6-6"],
  "chevron-right": ["m9 18 6-6-6-6"],
  "chevron-up": ["m18 15-6-6-6 6"],
  copy: ["M8 8h12v12H8z", "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"],
  "eye-off": ["M9.88 9.88a3 3 0 1 0 4.24 4.24", "M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68", "M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61", "M2 2l20 20"],
  folder: ["M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"],
  globe: ["M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z", "M2 12h20", "M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10Z"],
  keyboard: ["M2 6h20v12H2z", "M6 10h.01", "M10 10h.01", "M14 10h.01", "M18 10h.01", "M8 14h8"],
  laptop: ["M4 5h16a1 1 0 0 1 1 1v10H3V6a1 1 0 0 1 1-1Z", "M2 19h20"],
  monitor: ["M3 4h18v12H3z", "M8 20h8", "M12 16v4"],
  "monitor-play": ["M3 4h18v12H3z", "M8 20h8", "M12 16v4", "m10 8 5 3-5 3V8Z"],
  "monitor-up": ["M3 4h18v12H3z", "M8 20h8", "M12 16v4", "m9 10 3-3 3 3", "M12 13V7"],
  moon: ["M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"],
  plus: ["M12 5v14", "M5 12h14"],
  "qr-code": ["M3 3h6v6H3z", "M15 3h6v6h-6z", "M3 15h6v6H3z", "M15 15h2v2h-2z", "M19 15h2v2h-2z", "M15 19h2v2h-2z", "M19 19h2v2h-2z"],
  refresh: ["M21 12a9 9 0 1 1-2.64-6.36", "M21 3v6h-6"],
  settings: ["M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z", "M12 2v2", "M12 20v2", "m4.93 4.93 1.41 1.41", "m17.66 17.66 1.41 1.41", "M2 12h2", "M20 12h2", "m6.34 17.66-1.41 1.41", "m19.07 4.93-1.41 1.41"],
  shield: ["M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z"],
  sliders: ["M4 21v-7", "M4 10V3", "M12 21v-9", "M12 8V3", "M20 21v-5", "M20 12V3", "M2 14h4", "M10 8h4", "M18 16h4"],
  stop: ["M5 5h14v14H5z"],
  sun: ["M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z", "M12 2v2", "M12 20v2", "m4.93 4.93 1.41 1.41", "m17.66 17.66 1.41 1.41", "M2 12h2", "M20 12h2", "m6.34 17.66-1.41 1.41", "m19.07 4.93-1.41 1.41"],
  trash: ["M3 6h18", "M8 6V4h8v2", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"],
  usb: ["M12 2v14", "m9 5 3-3 3 3", "M12 16a2 2 0 1 0 0 4 2 2 0 0 0 0-4Z", "M7 11l5 5", "M17 9l-5 5"],
  wifi: ["M5 12.55a11 11 0 0 1 14.08 0", "M1.42 9a16 16 0 0 1 21.16 0", "M8.53 16.11a6 6 0 0 1 6.95 0", "M12 20h.01"],
  x: ["M18 6 6 18", "m6 6 12 12"],
};

function resolveToneColor(tone: IconTone): string {
  switch (tone) {
    case "muted":
      return token("muted-foreground");
    case "onPrimary":
      return token("primary-foreground");
    case "onDanger":
      return token("destructive-foreground");
    case "danger":
      return token("destructive");
    case "live":
      return token("live");
    case "warning":
      return token("warning");
    default:
      return token("foreground");
  }
}

export function Icon(props: { name: IconName; size?: number; tone?: IconTone }) {
  return (
    <Canvas
      style={{
        pointerEvents: "none",
        width: props.size ?? 16,
        height: props.size ?? 16,
      }}
      draw={(cx, { width }) => {
        cx.scale(width / 24, width / 24);
        cx.strokeStyle = resolveToneColor(props.tone ?? "default");
        cx.lineWidth = 1.9;
        cx.lineCap = "round";
        cx.lineJoin = "round";
        const paths = ICON_PATHS[props.name];
        for (const d of paths) {
          cx.stroke(new Path2D(d));
        }
      }}
    />
  );
}

export function FrameMark(props: { width: number }) {
  return (
    <Canvas
      style={{ width: props.width, height: props.width * 0.7, pointerEvents: "none" }}
      draw={(cx, { width }) => {
        cx.scale(width / 100, width / 100);
        cx.lineWidth = 7;
        cx.strokeStyle = token("mark-line");
        cx.beginPath();
        cx.roundRect(6, 5, 58, 42, 7);
        cx.stroke();
        cx.fillStyle = token("mark-ink");
        cx.beginPath();
        cx.roundRect(38, 27, 56, 42, 7);
        cx.fill();
      }}
    />
  );
}

export function trayIconDataUrl(): string {
  const svg =
    '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 8H2v13h14v-4"/><rect x="8" y="3" width="14" height="12" rx="2"/><rect x="11" y="6" width="8" height="6" fill="currentColor" stroke="none"/><path d="M12 16v4"/></svg>';
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}
