import { Storage } from "nsh";
import { fetchCatalogRaw, pairByCode } from "./control-client";
import { mapGuestFailure, type GuestConnector, type GuestStore } from "./guest-model";
import { parseDisplayList } from "./source";

export const guestStore: GuestStore = {
  read: (key) => Storage.getItem(key),
  write: (key, value) => Storage.setItem(key, value),
};

export function createLiveConnector(address: string): GuestConnector {
  return {
    pair: async (code, deviceId, deviceName, pinnedHostKey) => {
      try {
        const outcome = await pairByCode(address, code, deviceId, deviceName, pinnedHostKey);
        return outcome.status === "pending" ? { status: "pending" } : { status: "token", token: outcome.answer.token, hostKey: outcome.answer.hostKey };
      } catch (cause) {
        throw mapGuestFailure(cause);
      }
    },
    catalog: async (token, pinnedHostKey) => {
      try {
        return parseDisplayList(await fetchCatalogRaw(address, token, pinnedHostKey));
      } catch (cause) {
        if (cause instanceof Error && cause.name === "InvalidCatalogAnswer") throw cause;
        throw mapGuestFailure(cause);
      }
    },
  };
}
