import { useWindowDimensions } from "react-native";

/**
 * 폰/태블릿 레이아웃 분기 — 840dp 이상(태블릿 가로 등)은 와이드 레이아웃.
 * 회전에도 즉시 반응한다.
 */
export const WIDE_LAYOUT_BREAKPOINT = 840;

export function useIsWideLayout(): boolean {
  const { width } = useWindowDimensions();
  return width >= WIDE_LAYOUT_BREAKPOINT;
}
