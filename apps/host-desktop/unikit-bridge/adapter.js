module.exports = (invoke, bridge) => {
  const callAsync = (name, args) => {
    if (typeof bridge?.invokeAsync === 'function') {
      return bridge.invokeAsync(name, args);
    }
    return Promise.resolve().then(() => invoke(name, args));
  };

  return {
    async panelRequest(command, payload = '') {
      const response = await callAsync('leftcarPanelRequest', {command, payload});
      return response.result;
    },
    async hostSnapshot() {
      const response = await callAsync('leftcarHostSnapshot', {});
      return response.payload;
    },
    async renderQrMatrix(payload) {
      return callAsync('leftcarRenderQrMatrix', {payload});
    },
    async listViewerComputers() {
      const response = await callAsync('leftcarViewerListComputers', {});
      return response.computers;
    },
    async saveViewerComputer(name, host, port) {
      const response = await callAsync('leftcarViewerSaveComputer', {name, host, port});
      return response.computers;
    },
    async forgetViewerComputer(host, port) {
      const response = await callAsync('leftcarViewerForgetComputer', {host, port});
      return response.computers;
    },
    async probeComputer(host, port) {
      return callAsync('leftcarProbeComputer', {host, port});
    },
    async discoverViewerComputers() {
      const response = await callAsync('leftcarViewerDiscover', {});
      return response.payload;
    },
    async pairViewerComputer(host, port, code, deviceName) {
      const response = await callAsync('leftcarViewerPair', {
        host,
        port,
        code,
        device_name: deviceName,
      });
      return response.payload;
    },
    async viewerPairState() {
      return invoke('leftcarViewerPairState', {}).payload;
    },
    async cancelViewerPair() {
      return Boolean(invoke('leftcarViewerCancelPair', {}).ok);
    },
    async loadViewerCatalog(host, port) {
      const response = await callAsync('leftcarViewerCatalog', {host, port});
      return response.payload;
    },
    async openViewerStream(host, port, sourceId, sourceIndex, width, height, fps, surfaceName) {
      const response = await callAsync('leftcarViewerOpenStream', {
        host,
        port,
        source_id: sourceId ?? '',
        source_index: sourceIndex,
        width,
        height,
        fps,
        surface_name: surfaceName ?? 'leftcar-viewer',
      });
      return response.payload;
    },
    async closeViewerStream() {
      return Boolean(invoke('leftcarViewerCloseStream', {}).ok);
    },
    async viewerStreamState() {
      return invoke('leftcarViewerStreamState', {}).payload;
    },
    async setViewerControl(enabled) {
      return Boolean(invoke('leftcarViewerSetControl', {enabled: Boolean(enabled)}).ok);
    },
    async trayUpdate(snapshot) {
      return callAsync('leftcarTrayUpdate', snapshot);
    },
    trayTakeActions() {
      return invoke('leftcarTrayTakeActions', {});
    },
    quit() {
      return Boolean(invoke('leftcarQuit', {}).ok);
    },
    async sendViewerInput(input) {
      return Boolean(
        invoke('leftcarViewerSendInput', {
          kind: input.kind,
          x: input.x ?? 0,
          y: input.y ?? 0,
          button: input.button ?? 0,
          down: Boolean(input.down),
          scroll_h: input.scrollH ?? 0,
          scroll_v: input.scrollV ?? 0,
          key_code: input.keyCode ?? 0,
          meta_state: input.metaState ?? 0,
          text: input.text ?? '',
        }).ok,
      );
    },
  };
};
