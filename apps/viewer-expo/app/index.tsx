import { InputSharingEntry } from "../src/components/InputSharingEntry";
import { useCallback, useRef, useState } from "react";
import { AppState, ScrollView, View } from "react-native";
import { router, useFocusEffect } from "expo-router";
import {
  beginHostSelection,
  captureRequestContext,
  connectHostWithFallback,
  controlClient,
  controlTarget,
  disconnectHost,
  isHostSelectionCurrent,
  isRequestContextCurrent,
  reconnectHost,
  type SessionRequestContext,
} from "../src/session";
import {
  markUserDisconnected,
  noteAutoReconnectAttempt,
  shouldAutoReconnectFromGate,
  shouldReconnectRetainedContext,
} from "../src/auto-reconnect";
import { handleUnauthorized } from "../src/connect-flow";
import {
  formatErrorMessage,
  isUnauthorizedError,
  type CatalogView,
} from "../src/control";
import {
  getRecentHosts,
  mergeAdvertisedRoutes,
  resolveConnectCandidates,
  saveRecentHost,
  type RecentHostItem,
} from "../src/recent-hosts";
import { useAppLanguage } from "../src/i18n";
import { useConnectionLost } from "../src/use-connection-lost";
import { readLocalIpv4Addresses } from "../src/local-ips";
import { thermalState } from "../src/thermal-state";
import { FOREGROUND_IDLE_STATUS_POLL_MS } from "../src/status-polling";
import { HomeComputers } from "../src/components/HomeComputers";
import { formatHostEndpoint, type HostEndpoint } from "../src/pairing";
import { SafeArea, Action, Label, Notice } from "../src/ui/primitives";
import { cn } from "@leftcar/ui-tokens";
import { useIsWideLayout } from "../src/use-wide-layout";

function openCatalog() {
  router.push("/catalog");
}

function openHostPicker() {
  router.push("/host");
}

function openPairing() {
  router.push("/pairing");
}

export default function Hub() {
  const { t, language, toggleLanguage } = useAppLanguage();
  const wide = useIsWideLayout();

  const [selected, setSelected] = useState<HostEndpoint | null>(null);
  const [saved, setSaved] = useState<RecentHostItem[]>();
  const [autoConnecting, setAutoConnecting] = useState<boolean>(false);
  const [verifying, setVerifying] = useState(false);
  const [openingSavedHost, setOpeningSavedHost] = useState(false);
  const openingOwner = useRef<AbortSignal | null>(null);
  const [connectionError, setConnectionError] = useState<string | null>(null);
  const focusController = useRef<AbortController | null>(null);
  const [focusSignal, setFocusSignal] = useState<AbortSignal | undefined>();

  const checkConnection = useCallback(() => {
    setSelected(controlClient() ? controlTarget() : null);
  }, []);

  const attemptAutoReconnect = useCallback(
    async (target: RecentHostItem | null) => {
      const signal = focusController.current?.signal;
      if (!signal || signal.aborted) return;
      const now = Date.now();
      if (
        target === null ||
        !shouldAutoReconnectFromGate(!!controlClient(), true, now)
      ) {
        return;
      }
      noteAutoReconnectAttempt(now);
      setAutoConnecting(true);
      let context: SessionRequestContext | null = null;
      let completed = false;
      const cancel = () => {
        if (context && !completed) disconnectHost(context);
      };
      signal.addEventListener("abort", cancel, { once: true });
      try {
        const retained = captureRequestContext();
        const useRetained =
          retained !== null &&
          isRequestContextCurrent(retained) &&
          shouldReconnectRetainedContext(retained, target);
        if (useRetained && retained) {
          context = retained;
          await reconnectHost(retained, signal);
        } else {
          const selection = beginHostSelection();
          const viewerIps = await readLocalIpv4Addresses();
          if (signal.aborted || !isHostSelectionCurrent(selection)) return;
          await connectHostWithFallback(
            resolveConnectCandidates(target, viewerIps),
            target.port,
            { selection, signal },
          );
          if (!isHostSelectionCurrent(selection)) return;
        }
        context = captureRequestContext();
        if (signal.aborted || !context || !isRequestContextCurrent(context))
          return;
        let catalog: CatalogView;
        try {
          catalog = await context.client.request<CatalogView>("getCatalog");
        } catch (e) {
          if (isUnauthorizedError(e)) {
            await handleUnauthorized({
              context,
              signal,
              markStale: true,
              beforeNavigate: checkConnection,
            });
            return;
          }
          throw e;
        }
        if (signal.aborted || !isRequestContextCurrent(context)) return;
        void mergeAdvertisedRoutes(
          controlTarget() ?? { host: target.host, port: target.port },
          catalog,
        ).catch(() => undefined);
        void saveRecentHost(
          controlTarget()?.host ?? target.host,
          target.port,
          target.name,
        );
        completed = true;
        checkConnection();
      } catch (cause) {
        if (!signal.aborted) setConnectionError(formatErrorMessage(cause));
        if (context && disconnectHost(context)) checkConnection();
      } finally {
        signal.removeEventListener("abort", cancel);
        if (signal.aborted && context && !completed) disconnectHost(context);
        if (!signal.aborted) setAutoConnecting(false);
      }
    },
    [checkConnection],
  );

  const beginSavedHostOpen = useCallback((signal: AbortSignal) => {
    if (signal.aborted || focusController.current?.signal !== signal || openingOwner.current === signal) return false;
    openingOwner.current = signal;
    setOpeningSavedHost(true);
    return true;
  }, []);

  const finishSavedHostOpen = useCallback((signal: AbortSignal) => {
    if (openingOwner.current !== signal) return;
    openingOwner.current = null;
    if (signal.aborted) return;
    setOpeningSavedHost(false);
    checkConnection();
  }, [checkConnection]);

  const handleDisconnect = useCallback(() => {
    markUserDisconnected();
    disconnectHost();
    checkConnection();
  }, [checkConnection]);

  useFocusEffect(
    useCallback(() => {
      const controller = new AbortController();
      focusController.current = controller;
      setFocusSignal(controller.signal);
      setAutoConnecting(false);
      setVerifying(false);
      setOpeningSavedHost(false);
      setConnectionError(null);
      checkConnection();
      // Thermal 최신 스냅숏 예열(ADR-0006) — 실패는 조용히 완화 미적용.
      void thermalState.refresh();
      let pendingProbe: SessionRequestContext | null = null;
      const refreshConnection = async (mode: "focus" | "resume" | "idle") => {
        const context = captureRequestContext();
        if (!context || !controlClient()) {
          if (mode === "idle") return;
          const items = await getRecentHosts();
          if (controller.signal.aborted) return;
          setSaved(items);
          if (!controlClient()) void attemptAutoReconnect(items[0] ?? null);
          return;
        }
        if (pendingProbe === context) return;
        pendingProbe = context;
        if (mode === "focus") setVerifying(true);
        try {
          await context.client.request(mode === "idle" ? "getStatus" : "getCatalog");
        } catch (error) {
          if (controller.signal.aborted || !isRequestContextCurrent(context)) return;
          if (isUnauthorizedError(error)) {
            try {
              await handleUnauthorized({
                context,
                signal: controller.signal,
                beforeNavigate: checkConnection,
                markStale: mode === "idle",
                navigate: mode === "idle" ? undefined : { endpoint: formatHostEndpoint(context.target.host, context.target.port) },
              });
            } catch (cause) {
              if (!controller.signal.aborted && isRequestContextCurrent(context)) {
                setConnectionError(formatErrorMessage(cause));
              }
            }
          } else if (disconnectHost(context)) {
            checkConnection();
          }
        } finally {
          if (pendingProbe === context) {
            pendingProbe = null;
            if (!controller.signal.aborted) setVerifying(false);
          }
        }
      };
      if (controlClient()) {
        void getRecentHosts().then((items) => {
          if (!controller.signal.aborted) setSaved(items);
        });
      }
      void refreshConnection("focus");
      const appState = AppState.addEventListener("change", (state) => {
        if (state === "active") void refreshConnection("resume");
      });
      const timer = setInterval(() => {
        if (AppState.currentState === "active") void refreshConnection("idle");
      }, FOREGROUND_IDLE_STATUS_POLL_MS);
      return () => {
        clearInterval(timer);
        appState.remove();
        focusController.current?.abort();
        focusController.current = null;
        controller.abort();
      };
    }, [attemptAutoReconnect, checkConnection]),
  );

  useConnectionLost(
    useCallback(
      (target: RecentHostItem | null) => {
        if (!controlClient()) void attemptAutoReconnect(target);
      },
      [attemptAutoReconnect],
    ),
    checkConnection,
  );

  const cancelReconnect = () => {
    focusController.current?.abort();
    const controller = new AbortController();
    focusController.current = controller;
    setFocusSignal(controller.signal);
    markUserDisconnected();
    setAutoConnecting(false);
    checkConnection();
  };

  return (
    <SafeArea
      className="flex-1 bg-canvas"
      edges={["top", "left", "right", "bottom"]}
    >
      <ScrollView
        className="flex-1"
        contentContainerClassName={cn(
          "mx-auto w-full gap-3 px-4 pb-5 pt-3",
          wide ? "max-w-4xl" : "max-w-2xl",
        )}
      >
        <View className="w-full flex-row flex-wrap items-center justify-between gap-x-3 border-b border-outline pb-2">
          <Label variant="title">Leftcar</Label>
          <Action
            variant="ghost"
            size="compact"
            onPress={toggleLanguage}
            accessibilityLabel={t.common.toggleLanguage}
            label={language === "ko" ? "EN" : "한국어"}
          />
        </View>
        <HomeComputers
          saved={saved}
          selected={autoConnecting ? null : selected}
          checking={autoConnecting || verifying || openingSavedHost}
          autoConnecting={autoConnecting}
          signal={focusSignal}
          t={t}
          onBeginSavedHostOpen={beginSavedHostOpen}
          onFinishSavedHostOpen={finishSavedHostOpen}
          onError={setConnectionError}
          onAdd={openPairing}
          onFind={openHostPicker}
          onOpen={openCatalog}
          onDisconnect={handleDisconnect}
          onCancel={cancelReconnect}
        />
        {!selected && <InputSharingEntry connected={false} t={t} />}
        {connectionError ? (
          <Notice tone="error">
            <Label variant="body">{connectionError}</Label>
            <Action
              variant="secondary"
              onPress={openHostPicker}
              label={t.common.retry}
            />
          </Notice>
        ) : null}
      </ScrollView>
    </SafeArea>
  );
}
