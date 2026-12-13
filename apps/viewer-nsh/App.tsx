import { cleanup, effect, ErrorBoundary, mount, View } from "nsh";
import { NavStack } from "nsh/base";
import { Window } from "nsh/desktop";
import { androidHostBridge } from "./src/hostBridge";
import { initLanguage, t } from "./src/i18n";
import { CatalogScreen } from "./src/screens/CatalogScreen";
import { HelpScreen } from "./src/screens/HelpScreen";
import { HomeScreen } from "./src/screens/HomeScreen";
import { HostPickerScreen } from "./src/screens/HostPickerScreen";
import { InputSharingScreen } from "./src/screens/InputSharingScreen";
import { PairingScreen } from "./src/screens/PairingScreen";
import { StreamScreen } from "./src/screens/StreamScreen";
import {
  activeStreams,
  discoveredHosts,
  initViewerState,
  nav,
  usbState,
} from "./src/store";
import { Button, Notice } from "./src/ui/primitives";

function ViewerApp() {
  effect(() => {
    void initLanguage();
    void initViewerState();

    const stopFound = androidHostBridge.onHostFound((found) => {
      discoveredHosts.update((prev) => {
        const filtered = prev.filter(
          (item) => !(item.host === found.host && item.port === found.port),
        );
        return [found, ...filtered];
      });
    });

    const stopUsb = androidHostBridge.onUsbStateChange((state) => {
      usbState.set(state);
    });

    const stopEnded = androidHostBridge.onStreamEnded(({ sourceKey }) => {
      activeStreams.update((prev) => prev.filter((s) => s.sourceKey !== sourceKey));
    });

    cleanup(() => {
      stopFound();
      stopUsb();
      stopEnded();
    });
  });

  return (
    <ErrorBoundary
      fallback={(error, reset) => (
        <View class="flex-1 items-center justify-center bg-background p-6">
          <Notice
            tone="error"
            title={t().viewer.errGeneric}
            body={String(error)}
            action={<Button variant="primary" label={t().common.retry} onPress={reset} />}
          />
        </View>
      )}
    >
      <NavStack state={nav} class="flex-1 bg-background">
        {(route) => {
          switch (route.name) {
            case "home":
              return <HomeScreen />;
            case "host":
              return <HostPickerScreen />;
            case "pairing":
              return <PairingScreen endpoint={route.endpoint} />;
            case "catalog":
              return (
                <CatalogScreen
                  host={route.host}
                  port={route.port}
                  hostName={route.hostName}
                />
              );
            case "stream":
              return (
                <StreamScreen
                  host={route.host}
                  controlPort={route.controlPort}
                  sessionId={route.sessionId}
                  instanceId={route.instanceId}
                  mediaPort={route.mediaPort}
                  sourceId={route.sourceId}
                  sourceIndex={route.sourceIndex}
                  captureBackend={route.captureBackend}
                  displayName={route.displayName}
                  width={route.width}
                  height={route.height}
                  fps={route.fps}
                />
              );
            case "input-sharing":
              return <InputSharingScreen />;
            case "help":
              return <HelpScreen />;
          }
        }}
      </NavStack>
    </ErrorBoundary>
  );
}

mount(() => (
  <Window
    id="main"
    title="Leftcar Viewer"
    defaultSize={{ width: 420, height: 820 }}
  >
    {ViewerApp}
  </Window>
));
