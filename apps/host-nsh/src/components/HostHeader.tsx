import { platform, Text, View } from "nsh";
import { titleBar } from "nsh/desktop";
import { hostApi } from "../bridge";
import { interpolate, language, t, toggleLanguage } from "../i18n";
import {
  activeSessions,
  cycleThemeMode,
  devicesOpen,
  hostError,
  hostReady,
  isStreaming,
  loadSettings,
  pairedDevices,
  settingsOpen,
  themeMode,
  workspaceMode,
} from "../store";
import { Badge, Button } from "../ui/primitives";
import type { IconName } from "../ui/icons";

export function HostHeader() {
  const mac = platform.os === "macos";

  const statusTone = () => {
    if (hostError()) return "danger" as const;
    if (isStreaming()) return "live" as const;
    return "neutral" as const;
  };

  const statusLabel = () => {
    if (hostError()) return t().host.connectionCheckError;
    if (isStreaming()) {
      return interpolate(t().host.activeSectionTitle, {
        count: activeSessions().length,
      });
    }
    return hostReady() ? t().host.statusIdle : t().host.checkingHost;
  };

  const themeIcon = (): IconName => {
    const mode = themeMode();
    if (mode === "light") return "sun";
    if (mode === "dark") return "moon";
    return "laptop";
  };

  const handleToggleLanguage = () => {
    const next = toggleLanguage();
    void hostApi.setLanguage(next).catch(() => undefined);
  };

  return (
    <View
      desktop={mac ? { windowDrag: true } : undefined}
      style={
        mac
          ? {
              paddingLeft: Math.max(16, titleBar().left + 12),
              paddingRight: Math.max(16, titleBar().right + 12),
            }
          : undefined
      }
      class="flex-row items-center justify-between gap-3 border-b border-line bg-background px-4 py-2.5"
    >
      <View class="flex-row items-center gap-2">
        <Badge label={statusLabel()} tone={statusTone()} dot />
        <View class="flex-row items-center rounded-(--radius) border border-line bg-subtle p-0.5">
          <Button
            testID="mode-host"
            variant={workspaceMode() === "host" ? "primary" : "ghost"}
            size="compact"
            icon="monitor-up"
            label={t().host.desktopShare}
            onPress={() => workspaceMode.set("host")}
          />
          <Button
            testID="mode-viewer"
            variant={workspaceMode() === "viewer" ? "primary" : "ghost"}
            size="compact"
            icon="monitor-play"
            label={t().desktopViewer.viewer}
            onPress={() => workspaceMode.set("viewer")}
          />
        </View>
      </View>

      <View class="flex-row items-center gap-1.5">
        <Button
          testID="open-devices"
          variant="ghost"
          size="compact"
          icon="laptop"
          label={`${pairedDevices().length}`}
          accessibilityLabel={t().host.pairedDevicesSection}
          onPress={() => devicesOpen.set(true)}
        />
        <Button
          testID="toggle-language"
          variant="ghost"
          size="compact"
          label={language() === "ko" ? "EN" : "한국어"}
          accessibilityLabel={t().common.toggleLanguage}
          onPress={handleToggleLanguage}
        />
        <Button
          testID="toggle-theme"
          variant="ghost"
          size="icon"
          icon={themeIcon()}
          accessibilityLabel={t().common.theme}
          onPress={cycleThemeMode}
        />
        <Button
          testID="open-settings"
          variant="ghost"
          size="icon"
          icon="settings"
          accessibilityLabel={t().host.settingsTitle}
          onPress={() => {
            settingsOpen.set(true);
            void loadSettings();
          }}
        />
      </View>
    </View>
  );
}
