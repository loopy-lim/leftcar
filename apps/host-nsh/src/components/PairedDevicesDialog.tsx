import { Scroll, Text, View } from "nsh";
import { AlertDialog } from "nsh/base";
import { interpolate, t } from "../i18n";
import {
  devicesOpen,
  pairedDevices,
  revokeAllDevices,
  revokeDevice,
} from "../store";
import type { PairedDeviceView } from "../types";
import { AppDialog, Button, Card } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function PairedDevicesDialog() {
  const confirmRevoke = async (device: PairedDeviceView) => {
    const res = await AlertDialog.show({
      title: t().host.revokeConfirmTitle,
      description: interpolate(t().host.revokeConfirmDesc, {
        name: device.deviceName,
      }),
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "revoke", label: t().host.revoke, role: "destructive" },
      ],
    });
    if (res.action === "revoke") {
      await revokeDevice(device.deviceId);
    }
  };

  const confirmRevokeAll = async () => {
    const res = await AlertDialog.show({
      title: t().host.revokeConfirmTitle,
      description: t().host.revokeConfirmAllDesc,
      actions: [
        { id: "cancel", label: t().common.cancel, role: "cancel" },
        { id: "revoke", label: t().host.revokeAll, role: "destructive" },
      ],
    });
    if (res.action === "revoke") {
      await revokeAllDevices();
    }
  };

  return (
    <AppDialog
      testID="devices-dialog"
      open={devicesOpen()}
      onOpenChange={devicesOpen.set}
      title={t().host.pairedDevicesSection}
      closeLabel={t().common.close}
      widthClass="w-[480px]"
      footer={
        <>
          <If when={pairedDevices().length > 0}>
            <Button
              testID="revoke-all-devices"
              variant="danger"
              label={t().host.revokeAll}
              onPress={() => void confirmRevokeAll()}
            />
          </If>
          <Button
            variant="primary"
            label={t().common.close}
            onPress={() => devicesOpen.set(false)}
          />
        </>
      }
    >
      <If
        when={pairedDevices().length > 0}
        else={
          <View class="items-center gap-2 py-8">
            <Icon name="laptop" size={24} tone="muted" />
            <Text class="text-sm text-muted-foreground">
              {t().host.noPairedDevices}
            </Text>
          </View>
        }
      >
        <Scroll class="max-h-[360px]">
          <Card class="py-1">
            <Each of={pairedDevices()} key={(dev) => dev.deviceId}>
              {(dev) => (
                <View class="flex-row items-center justify-between gap-3 border-b border-line py-3">
                  <View class="min-w-0 flex-1 gap-0.5">
                    <Text class="text-sm font-medium text-foreground">
                      {dev().deviceName}
                    </Text>
                    <Text class="text-xs text-muted-foreground">
                      {dev().grantedSources?.length
                        ? interpolate(t().host.deviceGrantsScreens, {
                            count: dev().grantedSources!.length,
                          })
                        : t().host.deviceGrantsPending}
                    </Text>
                  </View>
                  <Button
                    testID={`revoke-${dev().deviceId}`}
                    variant="ghost"
                    size="compact"
                    icon="trash"
                    label={t().host.revoke}
                    onPress={() => void confirmRevoke(dev())}
                  />
                </View>
              )}
            </Each>
          </Card>
        </Scroll>
      </If>
    </AppDialog>
  );
}
