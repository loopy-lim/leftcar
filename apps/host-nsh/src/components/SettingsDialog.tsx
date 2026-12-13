import { Scroll, Text, View } from "nsh";
import { t } from "../i18n";
import {
  clipboardShare,
  fileShare,
  hostPlatform,
  kmConsent,
  loadSettings,
  privacyCurtain,
  removeQueuedFile,
  settingsBusy,
  settingsError,
  settingsOpen,
  shareQueue,
  streamingBadge,
  toggleVirtualDisplay,
  updateKmDirection,
  updateSetting,
  virtualDisplay,
  wanAccess,
} from "../store";
import { AppDialog, Button, Card, Notice, Toggle } from "../ui/primitives";

function SettingRow(props: {
  title: string;
  desc: string;
  checked: boolean;
  disabled?: boolean;
  testID?: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <View class="flex-row items-start justify-between gap-3 py-3">
      <View class="min-w-0 flex-1 gap-0.5">
        <Text class="text-sm font-medium text-foreground">{props.title}</Text>
        <Text class="text-xs leading-5 text-muted-foreground">{props.desc}</Text>
      </View>
      <Toggle
        testID={props.testID}
        checked={props.checked}
        disabled={props.disabled}
        accessibilityLabel={props.title}
        onChange={props.onChange}
      />
    </View>
  );
}

export function SettingsDialog() {
  return (
    <AppDialog
      testID="settings-dialog"
      open={settingsOpen()}
      onOpenChange={settingsOpen.set}
      title={t().host.settingsTitle}
      closeLabel={t().host.settingsModalClose}
      widthClass="w-[540px]"
      footer={
        <Button
          testID="settings-done"
          variant="primary"
          label={t().common.close}
          onPress={() => settingsOpen.set(false)}
        />
      }
    >
      <Scroll class="max-h-[460px]">
        <View class="gap-4">
          <If when={settingsError()}>
            {(msg) => (
              <Notice
                tone="error"
                title={t().host.settingsSaveError}
                body={msg()}
                action={
                  <Button
                    variant="secondary"
                    size="compact"
                    icon="refresh"
                    label={t().common.retry}
                    onPress={() => void loadSettings()}
                  />
                }
              />
            )}
          </If>

          <View class="gap-1.5">
            <Text class="text-xs font-semibold text-muted-foreground">
              {t().host.privacySection}
            </Text>
            <Card class="py-1">
              <SettingRow
                testID="setting-clipboard"
                title={t().host.clipboardShareLabel}
                desc={t().host.clipboardShareDesc}
                checked={clipboardShare()}
                disabled={settingsBusy()}
                onChange={(v) => void updateSetting("clipboard", v)}
              />
              <View class="h-px bg-line" />
              <SettingRow
                testID="setting-curtain"
                title={t().host.privacyCurtainLabel}
                desc={t().host.privacyCurtainDesc}
                checked={privacyCurtain()}
                disabled={settingsBusy() || hostPlatform() !== "macos"}
                onChange={(v) => void updateSetting("curtain", v)}
              />
              <View class="h-px bg-line" />
              <SettingRow
                testID="setting-badge"
                title={t().host.streamingBadgeLabel}
                desc={t().host.streamingBadgeDesc}
                checked={streamingBadge()}
                disabled={settingsBusy()}
                onChange={(v) => void updateSetting("badge", v)}
              />
              <View class="h-px bg-line" />
              <SettingRow
                testID="setting-wan"
                title={t().host.wanAccessLabel}
                desc={t().host.wanAccessDesc}
                checked={wanAccess()}
                disabled={settingsBusy()}
                onChange={(v) => void updateSetting("wan", v)}
              />
            </Card>
          </View>

          <View class="gap-1.5">
            <Text class="text-xs font-semibold text-muted-foreground">
              {t().km.title}
            </Text>
            <Card class="py-1">
              <SettingRow
                testID="setting-km-mac-android"
                title={t().km.macToAndroid}
                desc={t().km.bothRequired}
                checked={kmConsent().macToAndroid}
                disabled={settingsBusy()}
                onChange={(v) => void updateKmDirection("macToAndroid", v)}
              />
              <View class="h-px bg-line" />
              <SettingRow
                testID="setting-km-android-mac"
                title={t().km.androidToMac}
                desc={t().km.description}
                checked={kmConsent().androidToMac}
                disabled={settingsBusy()}
                onChange={(v) => void updateKmDirection("androidToMac", v)}
              />
            </Card>
          </View>

          <View class="gap-1.5">
            <Text class="text-xs font-semibold text-muted-foreground">
              {t().host.extDisplaySection}
            </Text>
            <Card class="flex-row items-center justify-between gap-3">
              <View class="min-w-0 flex-1 gap-0.5">
                <Text class="text-sm font-medium text-foreground">
                  {virtualDisplay()?.active
                    ? `${virtualDisplay()!.width ?? 1920} × ${virtualDisplay()!.height ?? 1080}`
                    : t().host.extDisplaySection}
                </Text>
                <Text class="text-xs text-muted-foreground">
                  {virtualDisplay()?.supported
                    ? t().host.extDisplayHint
                    : t().host.extDisplayUnavailable}
                </Text>
              </View>
              <Button
                testID="toggle-virtual-display"
                variant={virtualDisplay()?.active ? "danger" : "secondary"}
                size="compact"
                label={
                  virtualDisplay()?.active
                    ? t().host.extDisplayRemove
                    : t().host.extDisplayCreate
                }
                disabled={settingsBusy() || !virtualDisplay()?.supported}
                onPress={() => void toggleVirtualDisplay()}
              />
            </Card>
          </View>

          <View class="gap-1.5">
            <Text class="text-xs font-semibold text-muted-foreground">
              {t().host.fileShareSection}
            </Text>
            <Card class="gap-3">
              <SettingRow
                testID="setting-file-share"
                title={fileShare() ? t().host.fileShareToggleOn : t().host.fileShareToggleOff}
                desc={t().host.fileShareHint}
                checked={fileShare()}
                disabled={settingsBusy()}
                onChange={(v) => void updateSetting("file", v)}
              />
              <If when={shareQueue().length > 0}>
                <View class="gap-2 border-t border-line pt-2">
                  <Each of={shareQueue()} key={(entry) => entry.id}>
                    {(entry) => (
                      <View class="flex-row items-center justify-between gap-2">
                        <Text class="flex-1 text-xs text-foreground">
                          {entry().name}
                        </Text>
                        <Text class="text-xs tabular-nums text-muted-foreground">
                          {`${Math.max(1, Math.round(entry().sizeBytes / 1024))} KB`}
                        </Text>
                        <Button
                          variant="ghost"
                          size="icon"
                          icon="trash"
                          accessibilityLabel={t().host.fileShareRemoveAria}
                          onPress={() => void removeQueuedFile(entry().id)}
                        />
                      </View>
                    )}
                  </Each>
                </View>
              </If>
            </Card>
          </View>
        </View>
      </Scroll>
    </AppDialog>
  );
}
