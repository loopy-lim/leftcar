import { cleanup, computed, effect, ErrorBoundary, mount, platform, Scroll, Text, View } from "nsh";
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
  const win = currentWindow();
  const isMac = platform.os === "macos";

  if (desktopAvailable) {
    win.set({
      title: "Leftcar",
      titleBar: isMac ? { style: "hidden", height: 46 } : { style: "default" },
    });
    win.on("closePress", () => win.hide());
  }

  effect(() => {
    void initLanguage();
    void initTheme();
    void ensureHostConnected(false);
    const timer = setInterval(() => {
      void refreshHostStatus();
    }, POLL_MS);
    cleanup(() => clearInterval(timer));
  });

  const shown = computed(() => win.state()?.visible ?? true);
  const trayTooltip = computed(() =>
    isStreaming()
      ? interpolate(t().host.activeSectionTitle, { count: activeSessions().length })
      : `Leftcar · ${hostAddressLabel()}`,
  );

  effect(() => {
    if (!desktopAvailable) return;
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
      <View class="flex-1 bg-background">
        <HostHeader />

        <Scroll class="flex-1">
          <View class="mx-auto w-full max-w-[780px] gap-4 p-4">
            <If
              when={workspaceMode() === "host"}
              else={<ViewerHubPanel />}
            >
              <PendingApprovals />
              <If when={isStreaming()} else={<IdlePanel />}>
                <StreamsPanel />
              </If>
            </If>
          </View>
        </Scroll>

        <View class="flex-row items-center justify-between border-t border-line bg-background px-4 py-2">
          <Text class="text-xs tabular-nums text-muted-foreground">
            {hostAddressLabel()}
          </Text>
          <Text class="text-xs text-muted-foreground">Leftcar NSH · v0.1.16</Text>
        </View>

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
    defaultSize={{ width: 860, height: 640 }}
    minSize={{ width: 560, height: 480 }}
  >
    {HostDashboard}
  </Window>
));
