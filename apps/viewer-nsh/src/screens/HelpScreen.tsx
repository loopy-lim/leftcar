import { Scroll, Text, View } from "nsh";
import { NavPage } from "nsh/base";
import { t } from "../i18n";
import { nav } from "../store";
import { Button, Card } from "../ui/primitives";
import { Icon } from "../ui/icons";

export function HelpScreen() {
  const header = (
    <View class="flex-row items-center justify-between gap-2 border-b border-line bg-background px-4 pb-2.5 pt-[env(safe-area-inset-top)]">
      <Button
        testID="help-back"
        variant="ghost"
        size="compact"
        icon="chevron-left"
        label={t().common.back}
        onPress={() => nav.pop()}
      />
      <Text role="header" class="text-base font-semibold text-foreground">
        {t().viewer.remoteHelpTitle}
      </Text>
      <View class="w-16" />
    </View>
  );

  return (
    <NavPage
      title={t().viewer.remoteHelpTitle}
      headerClass="bg-background text-foreground tint-foreground"
      header={header}
    >
      <Scroll class="flex-1 bg-background">
        <View class="mx-auto w-full max-w-[560px] gap-4 p-4 pb-[env(safe-area-inset-bottom)]">
          <Card class="items-start gap-3">
            <Icon name="globe" size={22} />
            <Text class="text-lg font-semibold text-foreground">
              {t().viewer.remoteHelpTitle}
            </Text>
            <Text class="text-sm leading-6 text-muted-foreground">
              {t().viewer.remoteHelpBody}
            </Text>
            <Button
              testID="help-open-pairing"
              variant="primary"
              icon="qr-code"
              label={t().viewer.btnQrConnect}
              onPress={() => nav.replace({ name: "pairing" })}
            />
          </Card>

          <Card variant="subtle" class="gap-3">
            <Text class="text-xs leading-5 text-muted-foreground">
              {t().viewer.remoteHelpPairing}
            </Text>
            <View class="h-px bg-line" />
            <Text class="text-xs leading-5 text-muted-foreground">
              {t().viewer.remoteHelpNetwork}
            </Text>
          </Card>
        </View>
      </Scroll>
    </NavPage>
  );
}
