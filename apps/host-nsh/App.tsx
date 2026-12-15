import { cleanup, computed, effect, ErrorBoundary, mount, platform, Scroll, signal, untracked, View } from "nsh";
import { currentWindow, isAvailable as desktopAvailable, Tray, Window } from "nsh/desktop";
import { HostHeader } from "./src/components/HostHeader";
import { IdlePanel } from "./src/components/IdlePanel";
import { PairedDevicesDialog } from "./src/components/PairedDevicesDialog";
import { PairingDialog } from "./src/components/PairingDialog";
import { PendingApprovals } from "./src/components/PendingApprovals";
import { SettingsDialog } from "./src/components/SettingsDialog";
import { StreamsPanel } from "./src/components/StreamsPanel";
import { ViewerHubPanel } from "./src/components/ViewerHubPanel";
import { initLanguage, interpolate, t } from "./src/i18n";
import {
  activeSessions,
  ensureHostConnected,
  hostAddressLabel,
  initTheme,
  isStreaming,
  openPairingDialog,
  refreshHostStatus,
  settingsOpen,
  workspaceMode,
} from "./src/store";
import { trayIconDataUrl } from "./src/ui/icons";
import { Button, Notice } from "./src/ui/primitives";

const POLL_MS = 2000;

function HostDashboard() {
  const win = desktopAvailable ? currentWindow() : null;
  const isMac = platform.os === "macos";
  const wide = signal(false);

  if (win) {
    win.set({
      title: "Leftcar",
      titleBar: isMac ? { style: "hidden", height: 46 } : { style: "default" },
    });
    win.on("closePress", () => win.hide());
  }

  effect(() => {
    void initLanguage();
    void initTheme();
    void untracked(() => ensureHostConnected(false));
    const timer = setInterval(() => {
      void refreshHostStatus();
    }, POLL_MS);
    cleanup(() => clearInterval(timer));
  });

  const shown = computed(() => win?.state()?.visible ?? true);
  const trayTooltip = computed(() =>
    isStreaming()
      ? interpolate(t().host.activeSectionTitle, { count: activeSessions().length })
      : `Leftcar · ${hostAddressLabel()}`,
  );

  effect(() => {
    if (!win) return;
    Tray.set({
      icon: trayIconDataUrl(),
      tooltip: trayTooltip(),
      onClick: () => win.focus(),
      menu: [
        {
          label: shown() ? t().common.close : t().common.open,
          onSelect: () => (shown() ? win.hide() : win.focus()),
        },
        {
          label: t().host.desktopShare,
          onSelect: () => {
            win.focus();
            workspaceMode.set("host");
            void openPairingDialog();
          },
        },
        {
          label: t().host.settingsTitle,
          onSelect: () => {
            win.focus();
            settingsOpen.set(true);
          },
        },
        { type: "separator" },
        { role: "quit" },
      ],
    });
  });
  cleanup(() => {
    if (desktopAvailable) Tray.set(null);
  });

  return (
    <ErrorBoundary
      fallback={(error, reset) => (
        <View class="flex-1 items-center justify-center bg-background p-6">
          <Notice
            tone="error"
            title={t().host.connectionCheckError}
            body={String(error)}
            action={<Button variant="primary" label={t().common.retry} onPress={reset} />}
          />
        </View>
      )}
    >
      <View class={wide() ? "flex-1 flex-row bg-card" : "flex-1 bg-background"} onLayout={({ bounds }) => wide.set(bounds.size.width >= 800)}>
        <HostHeader wide={wide()} />
        <Scroll class="flex-1">
          <View class={wide() ? "mx-auto w-full max-w-[960px] gap-5 p-6" : "w-full gap-3 p-4"}>
            <PendingApprovals />
            <If when={isStreaming()}>
              <StreamsPanel />
            </If>
            <If when={workspaceMode() === "viewer"} else={
              <If when={!isStreaming()}><IdlePanel wide={wide()} /></If>
            }>
              <ViewerHubPanel wide={wide()} />
            </If>
          </View>
        </Scroll>

        <PairingDialog />
        <SettingsDialog />
        <PairedDevicesDialog />
      </View>
    </ErrorBoundary>
  );
}

mount(() => (
  <Window
    id="main"
    title="Leftcar"
    defaultSize={{ width: 960, height: 680 }}
    minSize={{ width: 560, height: 480 }}
  >
    {HostDashboard}
  </Window>
));
