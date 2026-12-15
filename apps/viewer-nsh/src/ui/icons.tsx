import { Canvas, Path2D, token } from "nsh";

export type IconName =
  | "alert"
  | "arrow-right"
  | "camera"
  | "check"
  | "chevron-left"
  | "chevron-right"
  | "clipboard"
  | "folder"
  | "globe"
  | "keyboard"
  | "laptop"
  | "monitor"
  | "monitor-play"
  | "moon"
  | "plus"
  | "qr-code"
  | "refresh"
  | "settings"
  | "sliders"
  | "stop"
  | "sun"
  | "trash"
  | "usb"
  | "wifi"
  | "x";

export type IconTone = "destructive-foreground" | "default" | "muted" | "onPrimary" | "danger" | "live" | "warning";

const ICON_PATHS: Record<IconName, readonly string[]> = {
  alert: [
    "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z",
    "M12 9v4",
    "M12 17h.01",
  ],
  "arrow-right": ["M5 12h14", "m12 5 7 7-7 7"],
  camera: [
    "M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3Z",
    "M12 10a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z",
  ],
  check: ["M20 6 9 17l-5-5"],
  "chevron-left": ["m15 18-6-6 6-6"],
  "chevron-right": ["m9 18 6-6-6-6"],
  clipboard: ["M9 2h6v4H9z", "M5 4h2", "M17 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2"],
  folder: [
    "M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z",
  ],
  globe: [
    "M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20Z",
    "M2 12h20",
    "M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10Z",
  ],
  keyboard: ["M2 6h20v12H2z", "M6 10h.01", "M10 10h.01", "M14 10h.01", "M18 10h.01", "M8 14h8"],
  laptop: ["M4 5h16a1 1 0 0 1 1 1v10H3V6a1 1 0 0 1 1-1Z", "M2 19h20"],
  monitor: ["M3 4h18v12H3z", "M8 20h8", "M12 16v4"],
  "monitor-play": ["M3 4h18v12H3z", "M8 20h8", "M12 16v4", "m10 8 5 3-5 3V8Z"],
  moon: ["M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"],
  plus: ["M12 5v14", "M5 12h14"],
  "qr-code": [
    "M3 3h6v6H3z",
    "M15 3h6v6h-6z",
    "M3 15h6v6H3z",
    "M15 15h2v2h-2z",
    "M19 15h2v2h-2z",
    "M15 19h2v2h-2z",
    "M19 19h2v2h-2z",
  ],
  refresh: ["M21 12a9 9 0 1 1-2.64-6.36", "M21 3v6h-6"],
  settings: [
    "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z",
    "M12 2v2",
    "M12 20v2",
    "m4.93 4.93 1.41 1.41",
    "m17.66 17.66 1.41 1.41",
    "M2 12h2",
    "M20 12h2",
    "m6.34 17.66-1.41 1.41",
    "m19.07 4.93-1.41 1.41",
  ],
  sliders: ["M4 21v-7", "M4 10V3", "M12 21v-9", "M12 8V3", "M20 21v-5", "M20 12V3", "M2 14h4", "M10 8h4", "M18 16h4"],
  stop: ["M5 5h14v14H5z"],
  sun: [
    "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z",
    "M12 2v2",
    "M12 20v2",
    "m4.93 4.93 1.41 1.41",
    "m17.66 17.66 1.41 1.41",
    "M2 12h2",
    "M20 12h2",
    "m6.34 17.66-1.41 1.41",
    "m19.07 4.93-1.41 1.41",
  ],
  trash: ["M3 6h18", "M8 6V4h8v2", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"],
  usb: ["M12 2v14", "m9 5 3-3 3 3", "M12 16a2 2 0 1 0 0 4 2 2 0 0 0 0-4Z", "M7 11l5 5", "M17 9l-5 5"],
  wifi: ["M5 12.55a11 11 0 0 1 14.08 0", "M1.42 9a16 16 0 0 1 21.16 0", "M8.53 16.11a6 6 0 0 1 6.95 0", "M12 20h.01"],
  x: ["M18 6 6 18", "m6 6 12 12"],
};

function resolveTone(tone: IconTone): string {
  switch (tone) {
    case "destructive-foreground":
      return token(tone);
    case "muted":
      return token("muted-foreground");
    case "onPrimary":
      return token("primary-foreground");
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
        width: props.size ?? 18,
        height: props.size ?? 18,
      }}
      draw={(cx, { width }) => {
        cx.scale(width / 24, width / 24);
        cx.strokeStyle = resolveTone(props.tone ?? "default");
        cx.lineWidth = 1.9;
        cx.lineCap = "round";
        cx.lineJoin = "round";
        for (const d of ICON_PATHS[props.name]) {
          cx.stroke(new Path2D(d));
        }
      }}
    />
  );
}
