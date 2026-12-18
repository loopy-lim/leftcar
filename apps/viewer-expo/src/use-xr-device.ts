import { useEffect, useState } from "react";
import { NativeModules } from "react-native";
import type { StreamLauncher } from "./launch-stream";

const launcher = NativeModules.StreamLauncher as StreamLauncher | undefined;
let xrDeviceQuery: Promise<boolean> | null = null;

function queryXrDevice(): Promise<boolean> {
  xrDeviceQuery ??= launcher?.isXrDevice?.().catch(() => false) ?? Promise.resolve(false);
  return xrDeviceQuery;
}

/** XR 스트림 창에는 컨트롤이 없으므로 단축키는 카달로그 도구가 대신 연다. */
export function useXrDevice(): boolean {
  const [xrDevice, setXrDevice] = useState(false);
  useEffect(() => {
    let active = true;
    void queryXrDevice().then((value) => {
      if (active) setXrDevice(value);
    });
    return () => {
      active = false;
    };
  }, []);
  return xrDevice;
}
