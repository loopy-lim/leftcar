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
import { FrameMark } from "../ui/icons";

function WorkspaceTools() {
  return (
    <View class="flex-row items-center gap-1">
      <Button
        testID="toggle-language"
        variant="ghost"
        size="compact"
        label={language() === "ko" ? "EN" : "한국어"}
        accessibilityLabel={t().common.toggleLanguage}
        onPress={() => void hostApi.setLanguage(toggleLanguage()).catch(() => undefined)}
      />
      <Button
        testID="toggle-theme"
        variant="ghost"
        size="icon"
        icon={themeMode() === "light" ? "sun" : themeMode() === "dark" ? "moon" : "laptop"}
        accessibilityLabel={t().common.theme}
        onPress={cycleThemeMode}
      />
      <Button
        testID="open-settings"
        variant="ghost"
        size="icon"
        icon="sliders"
        accessibilityLabel={t().host.settingsTitle}
        onPress={() => {
          settingsOpen.set(true);
          void loadSettings();
        }}
      />
    </View>
  );
}

export function HostHeader(props: { wide: boolean }) {
  const mac = platform.os === "macos";
  const statusLabel = () => {
    if (isStreaming()) {
      return interpolate(t().host.activeSectionTitle, { count: activeSessions().length });
    }
    if (hostError()) return t().desktopViewer.failed;
    return hostReady() ? t().host.statusIdle : t().host.checkingHost;
  };

  return (
    <View class={props.wide ? "w-[208px] gap-4 border-r border-border bg-background px-3 pb-3" : "border-b border-line bg-card"}>
      <If when={mac && props.wide}><View desktop={{ windowDrag: true }} class="h-8" /></If>
      <View
        desktop={mac ? { windowDrag: true } : undefined}
        style={mac && !props.wide ? {
          paddingLeft: Math.max(20, titleBar().left + 12),
          paddingRight: Math.max(20, titleBar().right + 12),
        } : undefined}
        class={props.wide ? "flex-row items-center px-2 pt-5 pb-2" : "flex-row items-center justify-between gap-2 px-5 py-2.5"}
      >
        <View class="flex-row items-center gap-2.5">
          <View class="h-7 w-7 items-center justify-center rounded-(--radius) bg-mark">
            <FrameMark width={22} />
          </View>
          <Text class="text-base font-semibold text-foreground">Leftcar</Text>
        </View>
        <If when={!props.wide}><WorkspaceTools /></If>
      </View>
      <View class={props.wide ? "flex-1 gap-1" : "flex-row flex-wrap items-center justify-between gap-2 px-5 pb-3"}>
        <View class={props.wide ? "gap-1" : "flex-row items-center gap-1 rounded-(--radius) bg-subtle p-0.5"}>
          <Button
            testID="mode-host"
            variant={workspaceMode() === "host" ? (props.wide ? "selected" : "secondary") : "ghost"}
            class={props.wide ? "justify-start" : ""}
            size="compact"
            icon="monitor-up"
            label={t().host.desktopShare}
            onPress={() => workspaceMode.set("host")}
          />
          <Button
            testID="mode-viewer"
            variant={workspaceMode() === "viewer" ? (props.wide ? "selected" : "secondary") : "ghost"}
            class={props.wide ? "justify-start" : ""}
            size="compact"
            icon="monitor-play"
            label={t().desktopViewer.viewer}
            onPress={() => workspaceMode.set("viewer")}
          />
        </View>
        <View class={props.wide ? "flex-1 flex-col-reverse items-start justify-between" : "flex-row items-center gap-2"}>
          <If when={props.wide || isStreaming() || workspaceMode() === "host"}>
            <Badge label={statusLabel()} tone={isStreaming() ? "live" : hostError() ? "danger" : "neutral"} dot />
          </If>
          <Button
            testID="open-devices"
            class={props.wide ? "w-full justify-start" : ""}
            variant="ghost"
            size="compact"
            icon="shield"
            label={`${t().host.pairedDevicesSection} · ${pairedDevices().length}`}
            onPress={() => devicesOpen.set(true)}
          />
        </View>
      </View>
      <If when={props.wide}>
        <View class="border-t border-border pt-3"><WorkspaceTools /></View>
      </If>
    </View>
  );
}
