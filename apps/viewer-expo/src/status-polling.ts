export const FOREGROUND_IDLE_STATUS_POLL_MS = 10_000;

/** Active stream recovery stays prompt even when the catalog is hidden. */
export function statusPollingInterval(activeStreams: number, visible: boolean): number {
  return activeStreams > 0 ? 2_000 : visible ? FOREGROUND_IDLE_STATUS_POLL_MS : 30_000;
}
