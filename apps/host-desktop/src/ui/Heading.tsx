import type { ComponentProps, ReactNode } from "react";
import { Text } from "react-native-web";
import { body } from "./nativeStyles";

export function Heading({ level, children, style }: {
  level: 2 | 3;
  children: ReactNode;
  style?: ComponentProps<typeof Text>["style"];
}) {
  return (
    <Text {...{ role: "heading" }} aria-level={level} style={[body, { fontWeight: "600" }, style]}>
      {children}
    </Text>
  );
}
