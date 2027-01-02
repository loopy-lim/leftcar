export interface SourceGrantView {
  credentialId: string;
  stateRevision: number;
  sourceIds: string[];
  revision: number;
  reviewRequired: boolean;
  /** 이 기기의 상시 원격 입력 승인. 화면 승인과 별개 결정이다. */
  input: boolean;
  persistenceError?: string | null;
}

export interface PairedDevice {
  source_grants: SourceGrantView;
  device_id: string;
  name: string;
  paired_at: string;
  /** 인증된 제어 연결이 살아 있는지 — 뷰어 배지와 같은 사실이다. */
  connected: boolean;
}
export interface PairedDeviceState {
  revision: number;
  devices: PairedDevice[];
}
export interface RevokeOutcome {
  removedDevices: { deviceId: string; credentialId: string }[];
  stateRevision: number;
  persistenceErrors: string[];
}

let state: PairedDeviceState & { administrativeError: string | null } = {
  revision: -1,
  devices: [],
  administrativeError: null,
};
const uncertain = new Map<string, { epoch: number; error: string }>();
let failureEpoch = 0;
let administrativeRevision = -1;
const removalRevisionByCredential = new Map<string, number>();
const listeners = new Set<() => void>();
function publish(next: typeof state): void {
  state = next;
  for (const listener of listeners) listener();
}

export function getPairedDeviceState(): typeof state {
  return state;
}

export function subscribePairedDeviceState(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

export function sourceGrantUncertaintyEpoch(credentialId: string): number {
  return uncertain.get(credentialId)?.epoch ?? 0;
}

function retainUncertainty(grants: SourceGrantView): SourceGrantView {
  const failure = uncertain.get(grants.credentialId);
  return failure ? { ...grants, reviewRequired: true, persistenceError: failure.error } : grants;
}

function pruneAcknowledgedRemovals(snapshot: PairedDeviceState): void {
  const membership = new Set(snapshot.devices.map(device => device.source_grants.credentialId));
  for (const [credential, revision] of removalRevisionByCredential) {
    if (snapshot.revision >= revision && !membership.has(credential)) {
      removalRevisionByCredential.delete(credential);
    }
  }
}

function hasNewerGrantConfirmation(device: PairedDevice, snapshot: PairedDeviceState): boolean {
  return device.source_grants.stateRevision > snapshot.revision;
}

export function receivePairedDeviceState(snapshot: PairedDeviceState): void {
  if (snapshot.revision < state.revision) return;
  const previousById = new Map(state.devices.map(device => [device.device_id, device]));
  const devices = snapshot.devices
    .filter(device => !removalRevisionByCredential.has(device.source_grants.credentialId))
    .map(device => {
      const previous = previousById.get(device.device_id);
      previousById.delete(device.device_id);
      if (previous && hasNewerGrantConfirmation(previous, snapshot)) {
        return previous;
      }
      const sameCredential = previous?.source_grants.credentialId === device.source_grants.credentialId;
      const grants = sameCredential && previous.source_grants.revision > device.source_grants.revision
        ? previous.source_grants
        : device.source_grants;
      return { ...device, source_grants: retainUncertainty(grants) };
    });
  for (const previous of previousById.values()) {
    if (hasNewerGrantConfirmation(previous, snapshot)) devices.push(previous);
  }
  const current = new Set(devices.map(device => device.source_grants.credentialId));
  for (const credential of uncertain.keys()) {
    if (!current.has(credential)) uncertain.delete(credential);
  }
  pruneAcknowledgedRemovals(snapshot);
  publish({ ...state, ...snapshot, devices });
}
export function confirmSourceGrants(
  deviceId: string,
  grants: SourceGrantView,
  startedAtEpoch?: number,
): void {
  const current = state.devices.find(device => device.device_id === deviceId);
  if (!current || current.source_grants.credentialId !== grants.credentialId ||
      current.source_grants.revision > grants.revision) {
    return;
  }
  const latestFailureEpoch = uncertain.get(grants.credentialId)?.epoch;
  if (latestFailureEpoch === startedAtEpoch) {
    uncertain.delete(grants.credentialId);
  }
  const confirmed = retainUncertainty({
    ...grants,
    stateRevision: Math.max(grants.stateRevision, current.source_grants.stateRevision),
  });
  publish({
    ...state,
    devices: state.devices.map(device => device === current
      ? { ...device, source_grants: confirmed }
      : device),
  });
}
export function markSourceGrantsUncertain(deviceId: string, credentialId: string, error: string): void {
  const current = state.devices.find(device =>
    device.device_id === deviceId && device.source_grants.credentialId === credentialId);
  if (!current) return;
  uncertain.set(credentialId, { epoch: ++failureEpoch, error });
  publish({
    ...state,
    devices: state.devices.map(device => device === current
      ? { ...device, source_grants: retainUncertainty(device.source_grants) }
      : device),
  });
}
export function receiveRevokeOutcome(outcome: RevokeOutcome): void {
  const newerThanLastSnapshot = outcome.stateRevision > state.revision;
  if (newerThanLastSnapshot) {
    for (const removed of outcome.removedDevices) {
      removalRevisionByCredential.set(removed.credentialId, Math.max(
        outcome.stateRevision,
        removalRevisionByCredential.get(removed.credentialId) ?? -1,
      ));
      uncertain.delete(removed.credentialId);
    }
  }
  const devices = state.devices.filter(device => !removalRevisionByCredential.has(device.source_grants.credentialId));
  const error = outcome.persistenceErrors.join("\n");
  const administrativeError = error || (outcome.stateRevision >= administrativeRevision ? null : state.administrativeError);
  administrativeRevision = Math.max(administrativeRevision, outcome.stateRevision);
  publish({ ...state, devices, administrativeError });
}
