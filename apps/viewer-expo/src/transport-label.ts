import type { ResolvedTransport } from "./usb";

export function transportBadgeLabel(transport: ResolvedTransport | string, network: string): string {
  switch (transport.trim().toLowerCase()) {
    case "usb": return "USB";
    case "adbtcp": return "ADB";
    case "udp": return `${network} (UDP)`;
    case "tcp": return `${network} (TCP)`;
    default: return "—";
  }
}
