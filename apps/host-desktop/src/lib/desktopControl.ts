import { invoke } from "@tauri-apps/api/core";
import { configure, createTauriEngine } from "@unikit-bridge/rustra/tauri";
import { checkDiscoveredHost, normalizePairingCode } from "../../../../packages/control-generated/host/commands";
import { GENERATED_CONTRACT_HASH } from "../../../../packages/control-generated/host/contract";

configure(createTauriEngine({
  contractHash: GENERATED_CONTRACT_HASH,
  invoke: (command, args) => invoke(command, args as Record<string, unknown>),
}));

export async function pairingDigits(code: string) {
  const { digits } = await normalizePairingCode({ code });
  if (!digits) throw new Error("Invalid pairing code");
  return digits;
}

export async function nearbyComputer({ host, port }: { host: string; port: number }) {
  return (await checkDiscoveredHost({ host, port })).nearby;
}
