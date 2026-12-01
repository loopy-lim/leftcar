import * as SecureStore from "expo-secure-store";
import { isRelayAddress, relayHostId } from "./relay-address";

const RELAY_TOKEN_PREFIX = "leftcar.relay.token.";
const RELAY_PIN_PREFIX = "leftcar.relay.pin.";

function sanitizeKeyPart(value: string): string {
  return value.replace(/[^A-Za-z0-9._-]/g, "_");
}

export { isRelayAddress, relayHostId };

export function relayEndpointHostId(address: string): string {
  return relayHostId(address) ?? sanitizeKeyPart(address);
}

export async function getRelayToken(hostId: string): Promise<string | null> {
  try {
    return await SecureStore.getItemAsync(`${RELAY_TOKEN_PREFIX}${sanitizeKeyPart(hostId)}`);
  } catch {
    return null;
  }
}

export async function setRelayToken(hostId: string, token: string): Promise<void> {
  await SecureStore.setItemAsync(`${RELAY_TOKEN_PREFIX}${sanitizeKeyPart(hostId)}`, token);
}

export async function clearRelayToken(hostId: string): Promise<void> {
  await SecureStore.deleteItemAsync(`${RELAY_TOKEN_PREFIX}${sanitizeKeyPart(hostId)}`);
}

export async function getRelayPinnedHostKey(hostId: string): Promise<string | null> {
  try {
    return await SecureStore.getItemAsync(`${RELAY_PIN_PREFIX}${sanitizeKeyPart(hostId)}`);
  } catch {
    return null;
  }
}

export async function rememberRelayPinnedHostKey(hostId: string, hostKey: string): Promise<void> {
  await SecureStore.setItemAsync(`${RELAY_PIN_PREFIX}${sanitizeKeyPart(hostId)}`, hostKey);
}


export function relayOriginFromAddress(address: string): string {
  const trimmed = address.trim();
  const scheme = trimmed.toLowerCase().startsWith("wss://") ? "https" : "http";
  const withoutScheme = trimmed.replace(/^wss?:\/\//i, "");
  const slash = withoutScheme.indexOf("/");
  return `${scheme}://${slash < 0 ? withoutScheme : withoutScheme.slice(0, slash)}`;
}

export function relayAddressForHost(origin: string, hostId: string): string {
  const trimmed = origin.trim().replace(/\/$/, "");
  const scheme = trimmed.toLowerCase().startsWith("https://") ? "wss" : "ws";
  const withoutScheme = trimmed.replace(/^https?:\/\//i, "");
  return `${scheme}://${withoutScheme}/v1/relay/${hostId}`;
}
