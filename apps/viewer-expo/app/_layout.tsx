import "../global.css";
import { useEffect } from "react";
import { Stack } from "expo-router";
import { StatusBar } from "expo-status-bar";
import { Platform } from "react-native";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { UnikitThemeProvider, useUnikitTheme } from "@unikit-bridge/ui";
import { useAppTheme, typography } from "../src/theme";
import { LanguageProvider, useAppLanguage } from "../src/i18n";
import { initializeUnikit } from "../src/unikit";
import { diagnosticsRecorder } from "../src/diagnostics-recorder";

initializeUnikit();

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: false,
    },
  },
});

function NavigationStack() {
  const { colors, isDark } = useAppTheme();
  const { t } = useAppLanguage();

  // 포그라운드/백그라운드 전환을 진단 세션 레코드로 남긴다.
  useEffect(() => diagnosticsRecorder.startLifecycle(), []);

  return (
    <>
      <StatusBar style={isDark ? "light" : "dark"} />
      <Stack
        screenOptions={{
          headerStyle: {
            backgroundColor: colors.bgCanvas,
          },
          headerTintColor: colors.textPrimary,
          headerTitleStyle: {
            fontWeight: typography.fontWeight.semibold,
            fontSize: typography.fontSize.base,
          },
          headerShadowVisible: false,
          animation: Platform.OS === "android" ? "fade" : "default",
          contentStyle: {
            backgroundColor: colors.bgCanvas,
          },
        }}
      >
        <Stack.Screen
          name="index"
          options={{
            headerShown: false,
          }}
        />
        <Stack.Screen
          name="account"
          options={{ title: t.viewer.remoteHelpTitle, headerBackTitle: t.common.back }}
        />
        <Stack.Screen
          name="host"
          options={{
            title: t.viewer.navHost,
            headerBackTitle: t.common.back,
          }}
        />
        <Stack.Screen
          name="catalog"
          options={{
            title: t.viewer.navCatalog,
            headerBackTitle: t.common.back,
          }}
        />
        <Stack.Screen name="input-sharing" options={{ title: t.km.title, headerBackTitle: t.common.back }} />
        <Stack.Screen
          name="pairing"
          options={{
            title: t.viewer.navPairing,
            headerBackTitle: t.common.back,
          }}
        />
        <Stack.Screen
          name="unikit-proof"
          options={{
            title: "UniKit Bridge",
            headerBackTitle: t.common.back,
          }}
        />
      </Stack>
    </>
  );
}
function UnikitThemeSync({ mode }: { mode: "light" | "dark" }) {
  const { setColorScheme } = useUnikitTheme();

  useEffect(() => {
    setColorScheme(mode);
  }, [mode, setColorScheme]);

  return null;
}

export default function RootLayout() {
  const { mode } = useAppTheme();

  return (
    <QueryClientProvider client={queryClient}>
      <UnikitThemeProvider defaultColorScheme={mode}>
        <UnikitThemeSync mode={mode} />
        <LanguageProvider>
          <NavigationStack />
        </LanguageProvider>
      </UnikitThemeProvider>
    </QueryClientProvider>
  );
}
