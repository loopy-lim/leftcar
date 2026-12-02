// Only operating-system/storage boundaries are controlled. Session, transport
// framing, catalog model, stream controller, launch and reservation code are real.
export const io = {
  preparations: [],
  controlCalls: [],
  emptyCatalog: false,
  statusView: null,
  closes: [],
  opened: [],
  replies: [],
  presentationRequests: [],
  audioRequests: [],
  deferAudio: false,
  storage: new Map(Object.entries(globalThis.__viewerStoredValues ?? {})),
  failStorageReads: new Set(globalThis.__viewerStorageReadFailures ?? []),
  failStorageWrites: new Set(),
  storageWrites: [],
  generation: new Map(),
  focusedStreams: [],
  clipboard: globalThis.__viewerClipboard ?? "",
  clipboardReads: [],
  deferClipboard: false,
  deferredCommands: new Set(),
  pendingCommands: [],
  nativeListeners: new Map(),
  discoveryStarts: 0,
  discoveryStops: 0,
  previews: [],
};
export const NativeModules = {
  StreamLauncher: {
    setAudioStream(id, enabled) {
      return new Promise((resolve, reject) => io.audioRequests.push({ id, enabled, resolve, reject }));
    },
    setOpusAudio(id, enabled) {
      if (!io.deferAudio) return Promise.resolve();
      return new Promise((resolve, reject) => io.audioRequests.push({ id, enabled, resolve, reject }));
    },
    captureStreamPreview(id, generation) {
      return new Promise(resolve => io.previews.push({ id, generation, resolve }));
    },
    async getDecoderCapabilityHint() { return { maxInstances: 4 }; },
    setBalancedPresentation(id, balanced) {
      return new Promise((resolve, reject) => io.presentationRequests.push({ id, balanced, resolve, reject }));
    },
    prepareStream(port) {
      return new Promise((resolve) => io.preparations.push({ port, resolve }));
    },
    openStream(port) {
      io.generation.set(`src-${port}`, String(io.opened.length + 1));
      return new Promise((resolve, reject) => io.opened.push({ port, resolve, reject }));
    },
    async cancelPreparedStream() {},
    async getStreamGeneration(id) {
      return io.generation.get(id) ?? "";
    },
    async focusStream(id, generation) {
      io.focusedStreams.push({ id, generation });
    },
    closeStream(id, generation) {
      return new Promise((resolve, reject) =>
        io.closes.push({ id, generation, resolve, reject }),
      );
    },
  },
};
if (globalThis.__viewerNsdEnabled) NativeModules.NsdDiscovery = {
  startDiscovery() { io.discoveryStarts++; }, stopDiscovery() { io.discoveryStops++; },
};
export const NativeEventEmitter = class {
  addListener(event, listener) {
    const listeners = io.nativeListeners.get(event) ?? new Set();
    listeners.add(listener); io.nativeListeners.set(event, listeners);
    return { remove() { listeners.delete(listener); } };
  }
};
export const Alert = { alert() {} };
export const Platform = { OS: "android" };
export const router = { replace() {}, push() {} };
export const getItemAsync = async (key) => {
  if (io.failStorageReads.has(key)) throw new Error('SecureStore read failed');
  return io.storage.get(key) ?? null;
};
export const setItemAsync = async (key, value) => {
  io.storageWrites.push({ key, value });
  if (io.failStorageWrites.has(key)) throw new Error('SecureStore write failed');
  io.storage.set(key, value);
};
export const deleteItemAsync = async () => {};
export const getStringAsync = async () => io.deferClipboard ? new Promise(resolve => io.clipboardReads.push(resolve)) : io.clipboard;
export const setStringAsync = async () => true;
export const getImageAsync = async () => null;
export const setImageAsync = async () => {};
export default { deviceName: "Isolated Viewer" };

export const getRandomValues = (bytes) => crypto.getRandomValues(bytes);

export const AppState = { currentState: "active", addEventListener() { return { remove() {} }; } };
