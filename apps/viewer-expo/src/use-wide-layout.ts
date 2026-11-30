import { useWindowDimensions } from "react-native";

const WIDE_LAYOUT_BREAKPOINT = 840;

export function useIsWideLayout(): boolean {
  const { width } = useWindowDimensions();
  return width >= WIDE_LAYOUT_BREAKPOINT;
}
