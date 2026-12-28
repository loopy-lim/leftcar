import { useCallback, useEffect, useRef, useState } from "react";
import {
  ActivityIndicator,
  Alert,
  Keyboard,
  NativeEventEmitter,
  NativeModules,
  ScrollView,
  View,
} from "react-native";
import { router, useFocusEffect } from "expo-router";
import { ArrowRight, ChevronDown, ChevronUp, CircleHelp, Globe, Laptop, QrCode, Trash2, X } from "lucide-react-native";
import {
  beginHostSelection,
  isHostSelectionCurrent,
  isRequestContextCurrent,
  type HostSelection,
  type SessionRequestContext,
  captureRequestContext,
  connectHostWithFallback,
  controlHost,
  controlTarget,
  disconnectHost,
} from "../src/session";
import {
  formatErrorMessage,
  isUnauthorizedError,
  type CatalogView,
} from "../src/control";
import { ControlRequestError } from "../src/control-error";
import { checkDiscoveredHost } from "../generated/commands";
import { LocalizedError } from "../src/localized-error";
import { readLocalIpv4Addresses } from "../src/local-ips";
import { DEFAULT_CONTROL_PORT } from "../src/defaults";
import { handleUnauthorized } from "../src/connect-flow";
import {
  clearStoredCredential,
  clearToken,
  formatHostEndpoint,
  getStoredToken,
  isTrustedHost,
  parseHostEndpoint,
} from "../src/pairing";
import {
  clearRecentHosts,
  getRecentHosts,
  mergeAdvertisedRoutes,
  removeRecentHost,
  resolveConnectCandidates,
  saveRecentHostStrict,
  type RecentHostItem,
} from "../src/recent-hosts";
import {
  DISCOVERY_HINT_DELAY_MS,
  shouldShowDiscoveryHint,
} from "../src/discovery-hint";
import { useAppLanguage } from "../src/i18n";
import { cn, interpolate } from "@leftcar/ui-tokens";
import { useIsWideLayout } from "../src/use-wide-layout";
import {
  SafeArea,
  Action,
  Field,
  Label,
  Notice,
  Surface,
  VisualIcon,
} from "../src/ui/primitives";

interface HostConnectionAction {
  controller: AbortController;
  context: SessionRequestContext | null;
  completed: boolean;
}

type NsdNative = {
  startDiscovery(): void;
  stopDiscovery(): void;
};

const nsd = NativeModules.NsdDiscovery as NsdNative | undefined;

interface FoundHost {
  name: string;
  host: string;
  port: number;
}

function formatRelativeTime(timestamp: number, language: "ko" | "en"): string {
  const diffSecs = Math.max(0, Math.floor((Date.now() - timestamp) / 1000));
  if (diffSecs < 60) {
    return language === "ko" ? "방금 전" : "Just now";
  }
  const diffMins = Math.floor(diffSecs / 60);
  if (diffMins < 60) {
    return language === "ko" ? `${diffMins}분 전` : `${diffMins}m ago`;
  }
  const diffHours = Math.floor(diffMins / 60);
  if (diffHours < 24) {
    return language === "ko" ? `${diffHours}시간 전` : `${diffHours}h ago`;
  }
  const diffDays = Math.floor(diffHours / 24);
  return language === "ko" ? `${diffDays}일 전` : `${diffDays}d ago`;
}

function isTransientConnectFailure(error: unknown): boolean {
  if (error instanceof Error && error.name === "AbortError") return false;
  if (error instanceof LocalizedError) return false;
  if (error instanceof ControlRequestError) {
    return error.kind === "transport" || error.kind === "timeout";
  }
  return true;
}

async function connectCandidatesWithRetry(
  candidates: readonly string[],
  port: number,
  selection: HostSelection,
  signal: AbortSignal,
  isCurrent: () => boolean,
): Promise<string | null> {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    if (!isCurrent()) return null;
    try {
      return await connectHostWithFallback(candidates, port, {
        selection,
        signal,
      });
    } catch (error) {
      if (!isCurrent() || (error instanceof Error && error.name === "AbortError")) {
        return null;
      }
      if (!isTransientConnectFailure(error) || attempt === 2) throw error;
      await new Promise((resolve) => setTimeout(resolve, 300 * (attempt + 1)));
    }
  }
  return null;
}

function useHostModel() {
  const { t, language } = useAppLanguage();

  const [ip, setIp] = useState("");
  const [connectingTarget, setConnectingTarget] = useState<string | null>(null);
  const busy = connectingTarget !== null;
  const [error, setError] = useState<string | null>(null);
  const [found, setFound] = useState<Record<string, FoundHost>>({});
  const [hasStoredToken, setHasStoredToken] = useState(false);
  const [recentHosts, setRecentHosts] = useState<RecentHostItem[]>([]);
  const [showTroubleshoot, setShowTroubleshoot] = useState(false);
  const [discoverySettled, setDiscoverySettled] = useState(false);
  const [discoveryError, setDiscoveryError] = useState(false);
  const discoveryTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const [manualOpen, setManualOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);

  const connectionAction = useRef<HostConnectionAction | null>(null);
  useFocusEffect(
    useCallback(() => {
      setConnectingTarget(null);
      return () => {
        const action = connectionAction.current;
        connectionAction.current = null;
        action?.controller.abort();
        if (action?.context && !action.completed)
          disconnectHost(action.context);
      };
    }, []),
  );

  useEffect(() => {
    discoveryTimer.current = setTimeout(
      () => setDiscoverySettled(true),
      DISCOVERY_HINT_DELAY_MS,
    );
    return () => {
      if (discoveryTimer.current) clearTimeout(discoveryTimer.current);
    };
  }, []);

  useEffect(() => {
    // 검증된 세션은 stable identity 자격 증명을 우선 본다. USB/레거시처럼
    // identity가 없을 때만 엔드포인트 저장소를 조회한다.
    const context = captureRequestContext();
    const target = controlTarget();
    let active = true;
    if (context?.credential) setHasStoredToken(true);
    else if (target)
      void getStoredToken(target)
        .then((token) => {
          if (active) setHasStoredToken(!!token);
        })
        .catch((cause) => {
          if (active) setError(formatErrorMessage(cause));
        });
    void getRecentHosts()
      .then((hosts) => {
        if (active) setRecentHosts(hosts);
      })
      .catch((cause) => {
        if (active) setError(formatErrorMessage(cause));
      });
    return () => {
      active = false;
    };
  }, []);

  // 파괴적 동작은 실행 전에 한 번 확인한다 — 뒤늦은 "삭제했습니다" 알림은
  // 되돌릴 수 없다. 지우기는 확인 다이얼로그의 [지우기]에서만 일어난다.
  const handleClearToken = useCallback(() => {
    const origin = captureRequestContext();
    const originalTarget = controlTarget();
    Alert.alert(t.viewer.clearTokenAlertTitle, t.viewer.clearTokenAlertDesc, [
      { text: t.common.cancel, style: "cancel" },
      {
        text: t.viewer.deleteHost,
        style: "destructive",
        onPress: () => {
          const context = origin;
          const target = originalTarget;
          if (context && !isRequestContextCurrent(context)) return;
          const clear = context?.credential
            ? clearStoredCredential(context.credential)
            : target
              ? clearToken(target)
              : Promise.resolve();
          void clear
            .then(() => {
              disconnectHost(context ?? undefined);
              setHasStoredToken(false);
            })
            .catch((cause) => {
              if (!context || isRequestContextCurrent(context)) {
                setError(formatErrorMessage(cause));
              }
            });
        },
      },
    ]);
  }, [t]);

  const handleRemoveRecentHost = useCallback(
    async (hostItem: RecentHostItem) => {
      if (deleting) return;
      setDeleting(true);
      try {
        setRecentHosts(await removeRecentHost(hostItem.host, hostItem.port));
      } catch (cause) {
        setError(formatErrorMessage(cause));
      } finally {
        setDeleting(false);
      }
    },
    [deleting],
  );
  const handleClearAllRecent = useCallback(() => {
    if (deleting) return;
    Alert.alert(
      t.viewer.clearRecentAlertTitle,
      t.viewer.clearRecentAlertDesc,
      [
        { text: t.common.cancel, style: "cancel" },
        {
          text: t.viewer.deleteHost,
          style: "destructive",
          onPress: () => {
            setDeleting(true);
            void clearRecentHosts()
              .then(() => {
                setRecentHosts([]);
              })
              .catch((cause) => {
                setError(formatErrorMessage(cause));
              })
              .finally(() => {
                setDeleting(false);
              });
          },
        },
      ],
    );
  }, [deleting, t]);

  useFocusEffect(
    useCallback(() => {
      if (!nsd) return;
      const emitter = new NativeEventEmitter(nsd as never);
      const pending = new Map<string, FoundHost>();
      const remove = (name: string) => {
        pending.delete(name);
        setFound((prev) => {
          const next = { ...prev };
          delete next[name];
          return next;
        });
      };
      const sub1 = emitter.addListener("leftcar:host-found", async (raw) => {
        const h = raw as FoundHost;
        pending.set(h.name, h);
        try {
          const { nearby } = await checkDiscoveredHost({ host: h.host, port: h.port });
          if (pending.get(h.name) !== h) return;
          if (!nearby) return remove(h.name);
          pending.delete(h.name);
          setFound((prev) => ({ ...prev, [h.name]: h }));
        } catch {
          if (pending.get(h.name) !== h) return;
          remove(h.name);
          setDiscoveryError(true);
        }
      });
      const sub2 = emitter.addListener("leftcar:host-lost", (name) => remove(String(name)));
      const failed = emitter.addListener("leftcar:discovery-failed", () =>
        setDiscoveryError(true),
      );
      setDiscoveryError(false);
      nsd.startDiscovery();
      return () => {
        pending.clear();
        nsd.stopDiscovery();
        sub1.remove();
        sub2.remove();
        failed.remove();
      };
    }, []),
  );

  useEffect(() => {
    setError(null);
  }, [ip]);

  const doConnect = useCallback(
    async (
      target: string,
      port = DEFAULT_CONTROL_PORT,
      aliases?: readonly string[],
    ) => {
      connectionAction.current?.controller.abort();
      const action: HostConnectionAction = {
        controller: new AbortController(),
        context: null,
        completed: false,
      };
      connectionAction.current = action;
      const selection = beginHostSelection();
      const cancelSelection = () => action.controller.abort();
      selection.signal.addEventListener("abort", cancelSelection, {
        once: true,
      });
      const isCurrent = () =>
        connectionAction.current === action &&
        !action.controller.signal.aborted &&
        isHostSelectionCurrent(selection);
      setConnectingTarget(formatHostEndpoint(target, port));
      setError(null);
      try {
        if (!isTrustedHost(target)) throw new Error(t.viewer.trustedHostError);
        const candidates = aliases?.length
          ? resolveConnectCandidates(
              { host: target, aliases: [...aliases] },
              await readLocalIpv4Addresses(),
            )
          : [target];
        const connectedHost = await connectCandidatesWithRetry(
          candidates,
          port,
          selection,
          action.controller.signal,
          isCurrent,
        );
        if (!connectedHost || !isCurrent()) return;
        const context = captureRequestContext();
        if (!context || !isRequestContextCurrent(context)) return;
        action.context = context;
        let catalog: CatalogView;
        try {
          catalog = await context.client.request<CatalogView>("getCatalog");
        } catch (e) {
          if (!isCurrent() || !isRequestContextCurrent(context)) return;
          if (isUnauthorizedError(e)) {
            await handleUnauthorized({
              context,
              signal: action.controller.signal,
              beforeNavigate: () => setHasStoredToken(false),
              navigate: { endpoint: formatHostEndpoint(connectedHost, port) },
            });
            return;
          }
          throw e;
        }
        if (!isCurrent() || !isRequestContextCurrent(context)) return;
        const matched = Object.values(found).find(
          (h) => h.host === connectedHost || h.host === target,
        );
        void mergeAdvertisedRoutes(
          { host: connectedHost, port },
          catalog,
        ).catch(() => undefined);
        // Recent-host persistence is best effort, but its late UI publication and
        // navigation still belong to this exact action and authenticated context.
        const recent = await saveRecentHostStrict(
          connectedHost,
          port,
          matched?.name,
          undefined,
          action.controller.signal,
        ).catch(() => null);
        if (!isCurrent() || !isRequestContextCurrent(context)) return;
        if (recent) setRecentHosts(recent);
        setHasStoredToken(true);
        action.completed = true;
        router.push("/catalog");
      } catch (e) {
        if (isCurrent()) setError(formatErrorMessage(e));
      } finally {
        selection.signal.removeEventListener("abort", cancelSelection);
        if (action.context && !action.completed) disconnectHost(action.context);
        if (connectionAction.current === action) {
          connectionAction.current = null;
          setConnectingTarget(null);
        }
      }
    },
    [found, t],
  );

  const hosts = [...new Map(Object.values(found).map(h => [formatHostEndpoint(h.host, h.port), h])).values()];

  const showDiscoveryHint = shouldShowDiscoveryHint({
    hostCount: hosts.length,
    elapsedMs: discoverySettled ? DISCOVERY_HINT_DELAY_MS : 0,
  });

  const connectManual = useCallback(() => {
    const cleaned = ip.trim().replace(/^https?:\/\//i, "").replace(/\/+$/, "");
    const endpoint = parseHostEndpoint(cleaned);
    if (!endpoint) {
      setError(t.viewer.invalidHostError);
      return;
    }
    Keyboard.dismiss();
    void doConnect(endpoint.host, endpoint.port);
  }, [doConnect, ip, t]);

  const retryDiscovery = () => {
    setDiscoveryError(false);
    setDiscoverySettled(false);
    nsd?.stopDiscovery();
    nsd?.startDiscovery();
    if (discoveryTimer.current) clearTimeout(discoveryTimer.current);
    discoveryTimer.current = setTimeout(
      () => setDiscoverySettled(true),
      DISCOVERY_HINT_DELAY_MS,
    );
  };
  const cancelConnection = () => {
    const action = connectionAction.current;
    connectionAction.current = null;
    action?.controller.abort();
    if (action?.context && !action.completed) disconnectHost(action.context);
    setConnectingTarget(null);
  };
  const discoveredKeys = new Set(hosts.map((h) => formatHostEndpoint(h.host, h.port)));
  const recentKeys = new Set(recentHosts.map((h) => formatHostEndpoint(h.host, h.port)));
  const nearbyHosts = hosts.filter((h) => !recentKeys.has(formatHostEndpoint(h.host, h.port)));
  return {
    t,
    language,
    hosts,
    nearbyHosts,
    recentHosts,
    busy,
    connectingTarget,
    error,
    discoveryError,
    showDiscoveryHint,
    discoverySettled,
    manualOpen,
    ip,
    deleting,
    showTroubleshoot,
    hasStoredToken,
    discoveredKeys,
    doConnect,
    cancelConnection,
    retryDiscovery,
    handleClearAllRecent,
    handleRemoveRecentHost,
    setManualOpen,
    setIp,
    connectManual,
    setShowTroubleshoot,
    handleClearToken,
  };
}
type HostModel = ReturnType<typeof useHostModel>;

function HostRow({
  item,
  model,
  showAddress = true,
}: {
  item: FoundHost | RecentHostItem;
  model: HostModel;
  showAddress?: boolean;
}) {
  const {
    t,
    language,
    connectingTarget,
    busy,
    deleting,
    doConnect,
    handleRemoveRecentHost,
    discoveredKeys,
  } = model;
  const endpoint = formatHostEndpoint(item.host, item.port);
  const recent = "lastConnected" in item ? item : null;
  return (
    <View className="min-h-16 flex-row flex-wrap items-center gap-2 px-3 py-2.5">
      <View className="min-w-32 flex-1 flex-row items-center gap-3">
        <VisualIcon icon={Laptop} />
        <View className="min-w-0 flex-1 gap-0.5">
          <Label variant="title" numberOfLines={2}>{item.name || endpoint}</Label>
          {item.name && showAddress && <Label variant="code" tone="muted" selectable>{endpoint}</Label>}
          {recent && (
            <Label variant="caption" tone="muted">
              {discoveredKeys.has(endpoint) ? t.viewer.discoveredNow : interpolate(t.viewer.lastConnected, {
                time: formatRelativeTime(recent.lastConnected, language),
              })}
            </Label>
          )}
        </View>
      </View>
      <View className="flex-row items-center gap-1">
        <Action
          icon={ArrowRight}
          variant="secondary"
          size="compact"
          label={t.common.connect}
          accessibilityLabel={`${t.common.connect}: ${item.name || item.host}, ${endpoint}`}
          busy={connectingTarget === endpoint}
          disabled={busy}
          onPress={() => void doConnect(item.host, item.port, recent?.aliases)}
        />
        {recent && (
          <Action
            variant="ghost"
            size="icon"
            icon={X}
            label={t.viewer.deleteHost}
            disabled={deleting || busy}
            accessibilityLabel={`${t.viewer.deleteHost}: ${item.name ? `${item.name}, ` : ""}${endpoint}`}
            onPress={() => void handleRemoveRecentHost(recent)}
          />
        )}
      </View>
    </View>
  );
}

function DiscoverySection({ model }: { model: HostModel }) {
  const {
    t,
    discoveryError,
    hosts,
    nearbyHosts,
    retryDiscovery,
  } = model;
  if (discoveryError || !nsd)
    return (
      <Surface className="gap-3">
        <Label variant="title">{t.viewer.searchTitle}</Label>
        <Notice>
          <Label>
            {discoveryError
              ? t.viewer.discoveryFailed
              : t.viewer.discoveryUnavailable}
          </Label>
          {nsd ? (
            <Action
              variant="secondary"
              onPress={retryDiscovery}
              label={t.common.retry}
            />
          ) : null}
        </Notice>
      </Surface>
    );
  if (hosts.length && !nearbyHosts.length) return null;
  return (
    <Surface className="gap-2">
      <Label variant="title">{t.viewer.searchTitle}</Label>
      {nearbyHosts.length ? (
        <View className="rounded-lg bg-surface">
          {nearbyHosts.map((item) => (
            <HostRow key={formatHostEndpoint(item.host, item.port)} item={item} model={model} />
          ))}
        </View>
      ) : <DiscoveryEmpty model={model} />}
    </Surface>
  );
}

function DiscoveryEmpty({ model }: { model: HostModel }) {
  const { t, discoverySettled, showDiscoveryHint, retryDiscovery } = model;
  return (
    <View className="items-start gap-2 rounded-lg bg-subtle p-4">
      <View className="flex-row items-center gap-2">
        {!discoverySettled && <ActivityIndicator />}
        <Label accessibilityLiveRegion="polite">
          {showDiscoveryHint ? t.viewer.discoveryEmpty : t.viewer.searching}
        </Label>
      </View>
      <Label tone="muted">
        {showDiscoveryHint ? t.viewer.connectHintBody : t.viewer.emptyHostsDesc}
      </Label>
      {showDiscoveryHint && (
        <Action variant="ghost" size="compact" className="self-start" onPress={retryDiscovery} label={t.common.refresh} />
      )}
    </View>
  );
}

function RecentSection({ model }: { model: HostModel }) {
  const { t, recentHosts, deleting, handleClearAllRecent } = model;
  if (!recentHosts.length) return null;
  return (
    <Surface className="gap-2">
      <View className="flex-row flex-wrap items-center justify-between gap-2">
        <Label variant="title" className="min-w-32 flex-1">
          {t.viewer.recentHostsTitle}
        </Label>
        <Action
          variant="ghost"
          size="icon"
          icon={Trash2}
          busy={deleting}
          onPress={() => void handleClearAllRecent()}
          label={t.viewer.clearRecentHosts}
        />
      </View>
      <View className="rounded-lg bg-surface">
        {recentHosts.map((item) => (
          <HostRow
            key={formatHostEndpoint(item.host, item.port)}
            item={item}
            model={model}
            showAddress={recentHosts.some((other) => other !== item && other.name === item.name)}
          />
        ))}
      </View>
    </Surface>
  );
}
function ManualSection({ model }: { model: HostModel }) {
  const { t, ip, busy, manualOpen, setManualOpen, setIp, connectManual } =
    model;
  return (
    <Surface className="gap-2">
      <Action
        variant="secondary"
        icon={QrCode}
        onPress={() => router.push("/pairing")}
        label={t.viewer.btnQrConnect}
      />
      <Action
        variant="ghost"
        className="self-start"
        icon={manualOpen ? ChevronUp : ChevronDown}
        accessibilityState={{ expanded: manualOpen }}
        onPress={() => setManualOpen(!manualOpen)}
        label={t.viewer.manualTitle}
      />
      {manualOpen ? (
        <View className="gap-3">
          <Label tone="muted">{t.viewer.manualDesc}</Label>
          <View className="flex-row items-center gap-2">
            <Field
              className="flex-1"
              value={ip}
              onChangeText={setIp}
              accessibilityLabel={t.viewer.manualTitle}
              placeholder={t.viewer.manualPlaceholder}
              keyboardType="url"
              autoCapitalize="none"
              autoCorrect={false}
              editable={!busy}
              onSubmitEditing={connectManual}
              returnKeyType="go"
            />
            {ip ? (
              <Action
                variant="ghost"
                size="icon"
                icon={X}
                label={t.common.cancel}
                onPress={() => setIp("")}
              />
            ) : null}
          </View>
          <Action
            onPress={connectManual}
            busy={busy}
            disabled={!ip.trim()}
            label={t.viewer.btnConnectAction}
          />
        </View>
      ) : null}
    </Surface>
  );
}
function ConnectionHelp({ model }: { model: HostModel }) {
  const { t, showTroubleshoot, setShowTroubleshoot } = model;
  return (
    <Surface className="gap-3">
      <Action
        variant="ghost"
        className="self-start"
        icon={CircleHelp}
        accessibilityState={{ expanded: showTroubleshoot }}
        onPress={() => setShowTroubleshoot(!showTroubleshoot)}
        label={t.viewer.troubleshootTitle}
      />
      {showTroubleshoot ? (
        <View className="gap-4">
          {[
            [t.viewer.troubleshootWifi, t.viewer.troubleshootWifiDesc],
            [t.viewer.troubleshootAp, t.viewer.troubleshootApDesc],
            [t.viewer.troubleshootManual, t.viewer.troubleshootManualDesc],
            [
              t.viewer.troubleshootHiddenWindow,
              t.viewer.troubleshootHiddenWindowDesc,
            ],
          ].map(([title, description]) => (
            <View key={title} className="gap-1">
              <Label>{title}</Label>
              <Label variant="caption" tone="muted">
                {description}
              </Label>
            </View>
          ))}
        </View>
      ) : null}
    </Surface>
  );
}
export default function Host() {
  const model = useHostModel();
  const { t } = model;
  const currentHost = controlHost();
  const wide = useIsWideLayout();
  return (
    <SafeArea className="flex-1 bg-canvas" edges={["left", "right", "bottom"]}>
      <ScrollView
        className="flex-1"
        contentContainerClassName={cn("mx-auto w-full max-w-4xl gap-4 pb-6 pt-4", wide ? "px-6" : "px-4")}
        keyboardShouldPersistTaps="handled"
      >
        {model.busy ? (
          <Notice>
            <View className="flex-row items-center gap-3">
              <ActivityIndicator />
              <Label className="flex-1" accessibilityLiveRegion="polite">
                {t.viewer.connectingToHost}
              </Label>
            </View>
            <Action
              variant="secondary"
              onPress={model.cancelConnection}
              label={t.common.cancel}
            />
          </Notice>
        ) : null}
        {model.error ? (
          <Notice tone="error">
            <Label>{model.error}</Label>
            <Action
              variant="secondary"
              onPress={() => model.setShowTroubleshoot(true)}
              label={t.viewer.troubleshootTitle}
            />
          </Notice>
        ) : null}
        <View className={cn("gap-5", wide && "flex-row items-start gap-8")}>
          <View className={cn("min-w-0 gap-4", wide && "flex-1")}>
            <RecentSection model={model} />
            <DiscoverySection model={model} />
          </View>
          <View className={cn("min-w-0 gap-2", wide && "w-72 shrink-0")}>
            <ManualSection model={model} />
            <ConnectionHelp model={model} />
            <Action icon={Globe} variant="ghost" size="compact" className="self-start" onPress={() => router.push("/account")} label={t.viewer.remoteHelpTitle} />
            {model.hasStoredToken && (
              <Surface className="gap-1 border-t border-line pt-3">
                <Label variant="caption" tone="muted">{t.viewer.rememberTitle}</Label>
                {currentHost && <Label variant="code" tone="muted" selectable>{currentHost}</Label>}
                <Action
                  variant="ghost"
                  className="self-start"
                  onPress={model.handleClearToken}
                  label={t.viewer.btnClearToken}
                />
              </Surface>
            )}
          </View>
        </View>
      </ScrollView>
    </SafeArea>
  );
}
