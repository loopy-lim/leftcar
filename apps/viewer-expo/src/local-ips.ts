import { NativeModules } from "react-native";

type StreamLauncherAddressReader = {
  getLocalIpv4Addresses?: () => Promise<string[]>;
};

/** Best-effort physical LAN IPv4 addresses for ordering host route candidates. */
export async function readLocalIpv4Addresses(): Promise<string[]> {
  const launcher = NativeModules.StreamLauncher as StreamLauncherAddressReader | undefined;
  if (!launcher?.getLocalIpv4Addresses) return [];
  try {
    const addresses = await launcher.getLocalIpv4Addresses();
    return Array.isArray(addresses)
      ? addresses.filter((address): address is string => typeof address === "string" && address.length > 0)
      : [];
  } catch {
    return [];
  }
}
