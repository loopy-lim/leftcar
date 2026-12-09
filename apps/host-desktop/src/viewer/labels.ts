import type { Copy, Dock } from "./protocol";

export function fitIdentity(names: [string, string], available: number, measure: (s: string) => number) {
  const [computer, display] = names;
  const full = names.filter(Boolean).join(" · ");
  if (measure(full) <= available) return full;
  const shorten = (name: string, width: number) => {
    if (measure(name) <= width) return name;
    let part = "";
    for (const char of name) {
      if (measure(part + char + "…") > width) break;
      part += char;
    }
    return part ? part + "…" : "";
  };
  const budget = available - measure(" · ");
  const left = shorten(computer, budget - measure(display));
  if (left && display) return `${left} · ${display}`;
  return shorten(display || computer, available);
}

export const desktopCopy = {
  ko: {
    first: "상대 컴퓨터에서 Leftcar를 열고 ‘내 화면 공유’를 누르세요.",
    check: "다시 확인",
    hide: "접기",
    dockTop: "위로",
    dockBottom: "아래로",
    releaseFailed: "제어 끄기 실패",
  },
  en: {
    first: "Open Leftcar on the other computer and choose Share my screen.",
    check: "Check again",
    hide: "Hide",
    dockTop: "Dock top",
    dockBottom: "Dock bottom",
    releaseFailed: "Could not turn off control",
  },
};

export function dockLabel(dock: Dock, copy: Copy) {
  return dock === "bottom" ? `↑ ${copy.dockTop}` : `↓ ${copy.dockBottom}`;
}
