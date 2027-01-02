import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  useWindowDimensions,
  View,
} from "react-native";
import {
  getTranslation,
  type SupportedLanguage,
  type ThemeMode,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import { formatHostAddress } from "../hostState";
import type { SessionRow } from "../sessionTypes";
import {
  createTerminationNotice,
  isTerminalSession,
  type TerminationNotice,
} from "../streamTermination";
import type { TrayAction } from "./bridge";
import {
  createHostDesktopBridge,
  type HostDashboardSnapshot,
  type HostDesktopBridge,
  type HostSourceView,
  type SavedComputerView,
} from "./bridge";
import { HostOverviewSection } from "./HostOverviewSection";
import { type ActivePairingOffer, PairingSection } from "./PairingSection";
import { ActionButton, Badge, BrandMark, FitText, InlineNotice } from "./primitives";
import { SettingsSection } from "./SettingsSection";
import { desktopMetrics, desktopPalette, type DesktopPalette } from "./theme";
import { ViewerHubSection } from "./ViewerHubSection";
import { type ActiveViewerSession, ViewerStreamView } from "./ViewerStreamView";

type DesktopTab = "host" | "pairing" | "viewer" | "settings";

interface NavItem {
  id: DesktopTab;
  label: string;
  count?: number;
}

const EMPTY_SNAPSHOT: HostDashboardSnapshot = {
  runtime: { connected: false, port: 0, detail: "" },
  sessions: [],
  inputRequests: [],
  pendingPairings: [],
  pairedState: { revision: -1, devices: [] },
  sources: [],
  controlPort: null,
  lanIp: null,
  screenPermission: null,
  inputPermission: null,
  fileShareEnabled: null,
  shareQueue: [],
  partialErrors: [],
};

function NavTabButton({
  item,
  selected,
  wide,
  palette,
  onSelect,
}: {
  item: NavItem;
  selected: boolean;
  wide: boolean;
  palette: DesktopPalette;
  onSelect: () => void;
}) {
  const accessibleLabel = item.count ? `${item.label}, ${item.count}` : item.label;
  return (
    <Pressable
      accessibilityRole="tab"
      accessibilityState={{ selected }}
      accessibilityLabel={accessibleLabel}
      onPress={onSelect}
      style={({ pressed }) => [
        wide ? styles.navItemWide : styles.navItemCompact,
        {
          backgroundColor: selected ? palette.liveSubtle : pressed ? palette.hover : "transparent",
          borderColor: selected ? palette.liveBorder : "transparent",
        },
      ]}
    >
      <FitText
        style={[
          styles.navLabel,
          { color: selected ? palette.live : palette.text, fontWeight: selected ? "700" : "500" },
        ]}
      >
        {item.label}
      </FitText>
      {item.count ? <Badge label={String(item.count)} tone="live" palette={palette} /> : null}
    </Pressable>
  );
}

function ThemeLangControls({
  language,
  themeMode,
  t,
  palette,
  onToggleLanguage,
  onToggleTheme,
}: {
  language: SupportedLanguage;
  themeMode: ThemeMode;
  t: TranslationSchema;
  palette: DesktopPalette;
  onToggleLanguage: () => void;
  onToggleTheme: () => void;
}) {
  const themeLabel =
    themeMode === "dark"
      ? language === "ko"
        ? "라이트"
        : "Light"
      : language === "ko"
        ? "다크"
        : "Dark";

  return (
    <View style={styles.footerControls}>
      <ActionButton
        label={language === "ko" ? "EN" : "KO"}
        onPress={onToggleLanguage}
        palette={palette}
        variant="ghost"
        compact
        accessibilityLabel={t.common.toggleLanguage}
      />
      <ActionButton
        label={themeLabel}
        onPress={onToggleTheme}
        palette={palette}
        variant="ghost"
        compact
      />
    </View>
  );
}

function ActiveStreamUrgentNotice({
  activeCount,
  session,
  stopping,
  language,
  t,
  palette,
  onOpenHost,
  onForceStop,
}: {
  activeCount: number;
  session: SessionRow;
  stopping: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onOpenHost: () => void;
  onForceStop: () => void;
}) {
  const [confirmingStop, setConfirmingStop] = useState(false);

  return (
    <InlineNotice
      tone="live"
      palette={palette}
      title={t.host.statusStreaming.replace("{count}", String(activeCount))}
      detail={session.sourceName}
      actions={
        confirmingStop ? (
          <View style={styles.footerControls}>
            <ActionButton
              label={t.host.btnKeepStreaming}
              onPress={() => setConfirmingStop(false)}
              disabled={stopping}
              palette={palette}
              compact
            />
            <ActionButton
              label={t.host.btnConfirmStop}
              glyph="stop"
              accessibilityLabel={`${t.host.btnConfirmStop}: ${session.sourceName}`}
              onPress={() => {
                setConfirmingStop(false);
                onForceStop();
              }}
              disabled={stopping}
              palette={palette}
              variant="danger"
              compact
            />
          </View>
        ) : (
          <View style={styles.footerControls}>
            <ActionButton
              label={language === "ko" ? "공유 화면 보기" : "View sharing"}
              onPress={onOpenHost}
              palette={palette}
              compact
            />
            <ActionButton
              label={t.host.stopShare}
              glyph="stop"
              accessibilityLabel={`${t.host.stopShare}: ${session.sourceName}`}
              onPress={() => setConfirmingStop(true)}
              disabled={stopping}
              palette={palette}
              variant="danger"
              compact
            />
          </View>
        )
      }
    />
  );
}

function UrgentStatusBanner({
  tab,
  inViewerStream,
  snapshot,
  activeSessions,
  busySessionId,
  actionError,
  language,
  t,
  palette,
  onOpenTab,
  onForceStop,
}: {
  tab: DesktopTab;
  inViewerStream: boolean;
  snapshot: HostDashboardSnapshot;
  activeSessions: SessionRow[];
  busySessionId: number | null;
  actionError: string | null;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onOpenTab: (target: DesktopTab) => void;
  onForceStop: (session: SessionRow) => void;
}) {
  const showPending = snapshot.pendingPairings.length > 0 && (inViewerStream || tab !== "pairing");
  const firstActive = inViewerStream || tab !== "host" ? activeSessions[0] : undefined;
  const showNonHostError = Boolean(actionError) && (inViewerStream || tab !== "host");

  if (!showPending && !firstActive && !showNonHostError) return null;

  return (
    <View style={styles.urgentStack}>
      {showPending ? (
        <InlineNotice
          tone="warning"
          palette={palette}
          title={`${t.host.pairApprovalCardTitle} (${snapshot.pendingPairings.length})`}
          detail={snapshot.pendingPairings[0]?.device_name}
          actionLabel={language === "ko" ? "승인 화면 열기" : "Review request"}
          actionGlyph="shield"
          onAction={() => onOpenTab("pairing")}
        />
      ) : null}
      {firstActive ? (
        <ActiveStreamUrgentNotice
          activeCount={activeSessions.length}
          session={firstActive}
          stopping={busySessionId === firstActive.session}
          language={language}
          t={t}
          palette={palette}
          onOpenHost={() => onOpenTab("host")}
          onForceStop={() => onForceStop(firstActive)}
        />
      ) : null}
      {showNonHostError && actionError ? (
        <InlineNotice tone="danger" palette={palette} title={actionError} />
      ) : null}
    </View>
  );
}

function DesktopSidebar({
  tab,
  navItems,
  footerAddress,
  copiedAddress,
  language,
  themeMode,
  t,
  palette,
  onSelectTab,
  onCopyAddress,
  onToggleLanguage,
  onToggleTheme,
}: {
  tab: DesktopTab;
  navItems: NavItem[];
  footerAddress: string;
  copiedAddress: boolean;
  language: SupportedLanguage;
  themeMode: ThemeMode;
  t: TranslationSchema;
  palette: DesktopPalette;
  onSelectTab: (tab: DesktopTab) => void;
  onCopyAddress: () => void;
  onToggleLanguage: () => void;
  onToggleTheme: () => void;
}) {
  const copyLabel = copiedAddress
    ? language === "ko"
      ? "복사됨"
      : "Copied"
    : t.host.copyAddress;

  return (
    <View
      style={[
        styles.sidebar,
        { backgroundColor: palette.surface, borderRightColor: palette.line },
      ]}
    >
      <View style={styles.sidebarTop}>
        <BrandMark palette={palette} />
        <View accessibilityRole="tablist" style={styles.navList}>
          {navItems.map((item) => (
            <NavTabButton
              key={item.id}
              item={item}
              selected={tab === item.id}
              wide
              palette={palette}
              onSelect={() => onSelectTab(item.id)}
            />
          ))}
        </View>
      </View>
      <View style={[styles.sidebarFooter, { borderTopColor: palette.line }]}>
        {footerAddress ? (
          <View style={styles.addressCopyRow}>
            <Text
              style={[styles.footerAddress, { color: palette.muted }]}
              numberOfLines={1}
              selectable
            >
              {footerAddress}
            </Text>
            <ActionButton
              glyph={copiedAddress ? "check" : "copy"}
              accessibilityLabel={copyLabel}
              onPress={onCopyAddress}
              palette={palette}
              variant="ghost"
              compact
            />
          </View>
        ) : null}
        <ThemeLangControls
          language={language}
          themeMode={themeMode}
          t={t}
          palette={palette}
          onToggleLanguage={onToggleLanguage}
          onToggleTheme={onToggleTheme}
        />
      </View>
    </View>
  );
}

function DesktopTopBar({
  tab,
  navItems,
  language,
  themeMode,
  t,
  palette,
  onSelectTab,
  onToggleLanguage,
  onToggleTheme,
}: {
  tab: DesktopTab;
  navItems: NavItem[];
  language: SupportedLanguage;
  themeMode: ThemeMode;
  t: TranslationSchema;
  palette: DesktopPalette;
  onSelectTab: (tab: DesktopTab) => void;
  onToggleLanguage: () => void;
  onToggleTheme: () => void;
}) {
  return (
    <View
      style={[
        styles.topBar,
        { backgroundColor: palette.surface, borderBottomColor: palette.line },
      ]}
    >
      <View style={styles.topBarRow}>
        <BrandMark palette={palette} />
        <ThemeLangControls
          language={language}
          themeMode={themeMode}
          t={t}
          palette={palette}
          onToggleLanguage={onToggleLanguage}
          onToggleTheme={onToggleTheme}
        />
      </View>
      <View accessibilityRole="tablist" style={styles.topNavRow}>
        {navItems.map((item) => (
          <NavTabButton
            key={item.id}
            item={item}
            selected={tab === item.id}
            wide={false}
            palette={palette}
            onSelect={() => onSelectTab(item.id)}
          />
        ))}
      </View>
    </View>
  );
}

function useDesktopAppModel(
  bridge: HostDesktopBridge,
  initialLanguage: SupportedLanguage,
  initialTheme: ThemeMode,
) {
  const [tab, setTab] = useState<DesktopTab>("host");
  const [language, setLanguage] = useState<SupportedLanguage>(initialLanguage);
  const [themeMode, setThemeMode] = useState<ThemeMode>(initialTheme);
  const [snapshot, setSnapshot] = useState<HostDashboardSnapshot>(EMPTY_SNAPSHOT);
  const [actionError, setActionError] = useState<string | null>(null);
  const [busySessionId, setBusySessionId] = useState<number | null>(null);
  const [fileShareBusy, setFileShareBusy] = useState(false);
  const [rejectedShareFiles, setRejectedShareFiles] = useState<
    Array<{ name: string; reason: string }>
  >([]);
  const [copiedAddress, setCopiedAddress] = useState(false);
  const [terminationNotice, setTerminationNotice] = useState<TerminationNotice | null>(null);
  const [activeViewerStream, setActiveViewerStream] = useState<ActiveViewerSession | null>(null);
  const [activeOffer, setActiveOffer] = useState<ActivePairingOffer | null>(null);
  const [startingPairing, setStartingPairing] = useState(false);
  const activeOfferRef = useRef<ActivePairingOffer | null>(null);
  const languageRef = useRef<SupportedLanguage>(initialLanguage);
  const trayDispatchRef = useRef<(action: TrayAction) => void>(() => undefined);
  const seenTerminations = useRef(new Set<string>());
  const mountedRef = useRef(false);
  const navigationRef = useRef(0);
  const refreshRevisionRef = useRef(0);

  const updateActiveOffer = useCallback((next: ActivePairingOffer | null) => {
    activeOfferRef.current = next;
    setActiveOffer(next);
  }, []);

  const publishTray = useCallback(
    (snapshot: HostDashboardSnapshot) => {
      const ko = languageRef.current === "ko";
      const active = snapshot.sessions.filter((item) => !isTerminalSession(item)).length;
      const pending = snapshot.pendingPairings.length;
      const detail = !snapshot.runtime.connected
        ? ko
          ? "호스트 서비스 오프라인"
          : "Host service offline"
        : active > 0
          ? ko
            ? `공유 중 · 화면 ${active}개`
            : `Sharing ${active} screen${active > 1 ? "s" : ""}`
          : pending > 0
            ? ko
              ? `연결 요청 ${pending}건 승인 대기`
              : `Awaiting approval for ${pending} request${pending > 1 ? "s" : ""}`
            : ko
              ? "백그라운드 실행 중"
              : "Running in background";
      return bridge
        .updateTray({
          title: "Leftcar Host",
          detail,
          sharing: active > 0,
          showLabel: ko ? "화면 공유 관리" : "Manage screen sharing",
          pairingLabel: ko ? "연결 코드 만들기…" : "Generate Pairing Code…",
          stopLabel: ko ? "모든 공유 중지" : "Stop all sharing",
          quitLabel: ko ? "Leftcar Host 종료" : "Quit Leftcar Host",
        })
        .catch(() => undefined);
    },
    [bridge],
  );

  const refresh = useCallback(async () => {
    const revision = ++refreshRevisionRef.current;
    try {
      const next = await bridge.loadHostSnapshot();
      if (!mountedRef.current || revision !== refreshRevisionRef.current) return;
      setSnapshot(next);
      void publishTray(next);
      for (const item of next.sessions.filter(isTerminalSession)) {
        const notice = createTerminationNotice(item, new Date(), languageRef.current);
        if (!seenTerminations.current.has(notice.key)) {
          seenTerminations.current.add(notice.key);
          setTerminationNotice(notice);
        }
      }
    } catch (cause) {
      if (!mountedRef.current || revision !== refreshRevisionRef.current) return;
      const offline: HostDashboardSnapshot = {
        ...EMPTY_SNAPSHOT,
        runtime: {
          connected: false,
          port: 0,
          detail: String(cause instanceof Error ? cause.message : cause),
        },
      };
      setSnapshot(offline);
      void publishTray(offline);
    }
  }, [bridge, publishTray]);

  useEffect(() => {
    mountedRef.current = true;
    void publishTray(EMPTY_SNAPSHOT);
    const poll = () => {
      if (mountedRef.current) void refresh();
    };
    const initial = setTimeout(poll, 0);
    const interval = setInterval(poll, 2_000);
    return () => {
      mountedRef.current = false;
      refreshRevisionRef.current += 1;
      clearTimeout(initial);
      clearInterval(interval);
    };
  }, [publishTray, refresh]);

  useEffect(() => {
    return () => {
      if (activeOfferRef.current) {
        void bridge.cancelPairing(activeOfferRef.current.offer.offer_id).catch(() => undefined);
      }
    };
  }, [bridge]);

  useEffect(() => {
    if (!copiedAddress) return;
    const timer = setTimeout(() => setCopiedAddress(false), 1_800);
    return () => clearTimeout(timer);
  }, [copiedAddress]);

  const toggleLanguage = () => {
    const next: SupportedLanguage = language === "ko" ? "en" : "ko";
    languageRef.current = next;
    setLanguage(next);
    if (snapshot.runtime.connected) {
      void bridge.setLanguage(next).catch(() => undefined);
    }
    void publishTray(snapshot);
  };

  const toggleTheme = () => {
    setThemeMode((prev) => (prev === "dark" ? "light" : "dark"));
  };

  const requestInputPermission = () => {
    setActionError(null);
    void bridge
      .requestInputPermission()
      .then(() => refresh())
      .catch((cause: unknown) => {
        if (mountedRef.current) {
          setActionError(String(cause instanceof Error ? cause.message : cause));
        }
      });
  };

  const runSessionAction = (sessionId: number, work: () => Promise<void>) => {
    setBusySessionId(sessionId);
    setActionError(null);
    void work()
      .then(() => refresh())
      .catch((cause: unknown) => {
        if (mountedRef.current) {
          setActionError(String(cause instanceof Error ? cause.message : cause));
        }
      })
      .finally(() => {
        if (mountedRef.current) setBusySessionId(null);
      });
  };

  const runFileShareAction = (work: () => Promise<void>) => {
    setFileShareBusy(true);
    setActionError(null);
    void work()
      .then(() => refresh())
      .catch((cause: unknown) => {
        if (mountedRef.current) {
          setActionError(String(cause instanceof Error ? cause.message : cause));
        }
      })
      .finally(() => {
        if (mountedRef.current) setFileShareBusy(false);
      });
  };

  const openViewerStream = async (computer: SavedComputerView, display: HostSourceView) => {
    const surfaceName = "leftcar-viewer";
    const navigation = navigationRef.current;
    const initialState = await bridge.openViewerStream({
      host: computer.host,
      port: computer.port,
      sourceId: display.sourceId,
      sourceIndex: display.index,
      width: display.width,
      height: display.height,
      fps: 60,
      surfaceName,
    });
    if (mountedRef.current && navigationRef.current === navigation) {
      setActiveViewerStream({ computer, display, surfaceName, initialState });
    } else {
      void bridge.closeViewerStream().catch(() => undefined);
    }
  };

  const closeViewerStream = () => {
    navigationRef.current += 1;
    setActiveViewerStream(null);
  };

  const openTab = (target: DesktopTab) => {
    navigationRef.current += 1;
    if (activeViewerStream) setActiveViewerStream(null);
    setTab(target);
  };

  const copyAddress = (address: string) => {
    if (address && bridge.copyText(address)) setCopiedAddress(true);
  };

  const startPairingOffer = useCallback(async () => {
    setStartingPairing(true);
    try {
      const next = await bridge.beginPairing();
      const qr = next.qr_payload
        ? await bridge.renderQrMatrix(next.qr_payload).catch(() => null)
        : null;
      if (!mountedRef.current) {
        void bridge.cancelPairing(next.offer_id).catch(() => undefined);
        return;
      }
      updateActiveOffer({
        offer: next,
        expiresAt: Date.now() + Math.max(1, next.expires_in_secs) * 1_000,
        qr,
      });
    } finally {
      if (mountedRef.current) setStartingPairing(false);
    }
  }, [bridge, updateActiveOffer]);

  const openPairingAndCreateCode = () => {
    setTab("pairing");
    const offerExpired =
      !activeOfferRef.current || activeOfferRef.current.expiresAt <= Date.now();
    if (snapshot.runtime.connected && offerExpired && !startingPairing) {
      void startPairingOffer().catch((cause: unknown) => {
        if (mountedRef.current) {
          setActionError(String(cause instanceof Error ? cause.message : cause));
        }
      });
    }
  };

  const handleTrayAction = (action: TrayAction) => {
    if (action === "quit") {
      bridge.quit();
      return;
    }
    if (action === "activate") {
      bridge.showWindow();
      return;
    }
    if (action === "show") {
      bridge.showWindow();
      openTab("host");
      return;
    }
    if (action === "pairing") {
      bridge.showWindow();
      openTab("pairing");
      openPairingAndCreateCode();
      return;
    }
    const stops = snapshot.sessions
      .filter((item) => !isTerminalSession(item))
      .map((item) =>
        bridge.forceStopSession(item.session).catch((cause: unknown) => {
          if (mountedRef.current) {
            setActionError(String(cause instanceof Error ? cause.message : cause));
          }
        }),
      );
    void Promise.all(stops).then(() => refresh());
  };

  useEffect(() => {
    trayDispatchRef.current = handleTrayAction;
  });

  useEffect(() => {
    const timer = setInterval(() => {
      let actions: TrayAction[] = [];
      try {
        actions = bridge.takeTrayActions();
      } catch {
        actions = [];
      }
      for (const action of actions) trayDispatchRef.current(action);
    }, 250);
    return () => clearInterval(timer);
  }, [bridge]);

  return {
    tab,
    setTab,
    language,
    themeMode,
    snapshot,
    actionError,
    busySessionId,
    fileShareBusy,
    rejectedShareFiles,
    copiedAddress,
    terminationNotice,
    activeViewerStream,
    activeOffer,
    startingPairing,
    updateActiveOffer,
    startPairingOffer,
    openPairingAndCreateCode,
    dismissTermination: () => setTerminationNotice(null),
    dismissRejectedFiles: () => setRejectedShareFiles([]),
    setRejectedShareFiles,
    refresh,
    toggleLanguage,
    toggleTheme,
    requestInputPermission,
    runSessionAction,
    runFileShareAction,
    openViewerStream,
    closeViewerStream,
    openTab,
    copyAddress,
  };
}

export function UnikitDesktopApp({
  bridge: injectedBridge,
  initialLanguage = "ko",
  initialTheme = "light",
}: {
  bridge?: HostDesktopBridge;
  initialLanguage?: SupportedLanguage;
  initialTheme?: ThemeMode;
}) {
  const bridge = useMemo(() => injectedBridge ?? createHostDesktopBridge(), [injectedBridge]);
  const model = useDesktopAppModel(bridge, initialLanguage, initialTheme);
  const { width } = useWindowDimensions();
  const isWide = width >= desktopMetrics.wideBreakpoint;
  const palette = useMemo(() => desktopPalette(model.themeMode), [model.themeMode]);
  const t = useMemo(() => getTranslation(model.language), [model.language]);

  const activeSessions = model.snapshot.sessions.filter((item) => !isTerminalSession(item));
  const navItems: NavItem[] = [
    { id: "host", label: t.host.desktopShare, count: activeSessions.length || undefined },
    {
      id: "pairing",
      label: t.host.btnManageDevices,
      count: model.snapshot.pendingPairings.length || undefined,
    },
    { id: "viewer", label: t.host.desktopConnect },
    { id: "settings", label: t.host.settingsTitle },
  ];
  const footerAddress =
    model.snapshot.runtime.connected && model.snapshot.controlPort !== null
      ? formatHostAddress(model.snapshot.lanIp, model.snapshot.controlPort)
      : "";

  const handleForceStop = (session: SessionRow) =>
    model.runSessionAction(session.session, () => bridge.forceStopSession(session.session));

  if (model.activeViewerStream) {
    return (
      <View style={[styles.streamShell, { backgroundColor: palette.canvas }]}>
        <UrgentStatusBanner
          tab={model.tab}
          inViewerStream
          snapshot={model.snapshot}
          activeSessions={activeSessions}
          busySessionId={model.busySessionId}
          actionError={model.actionError}
          language={model.language}
          t={t}
          palette={palette}
          onOpenTab={model.openTab}
          onForceStop={handleForceStop}
        />
        <ViewerStreamView
          bridge={bridge}
          session={model.activeViewerStream}
          language={model.language}
          t={t}
          palette={palette}
          onClose={model.closeViewerStream}
        />
      </View>
    );
  }

  const workspace = (
    <ScrollView
      key={model.tab}
      style={styles.workspace}
      contentContainerStyle={[styles.workspaceContent, isWide && styles.workspaceContentWide]}
    >
      <UrgentStatusBanner
        tab={model.tab}
        inViewerStream={false}
        snapshot={model.snapshot}
        activeSessions={activeSessions}
        busySessionId={model.busySessionId}
        actionError={model.actionError}
        language={model.language}
        t={t}
        palette={palette}
        onOpenTab={model.openTab}
        onForceStop={handleForceStop}
      />
      {model.tab === "host" ? (
        <HostOverviewSection
          snapshot={model.snapshot}
          language={model.language}
          t={t}
          palette={palette}
          terminationNotice={model.terminationNotice}
          actionError={model.actionError}
          busySessionId={model.busySessionId}
          fileShareBusy={model.fileShareBusy}
          rejectedShareFiles={model.rejectedShareFiles}
          onDismissTermination={model.dismissTermination}
          onDismissRejectedFiles={model.dismissRejectedFiles}
          onRefresh={() => {
            void model.refresh();
          }}
          onOpenPairing={model.openPairingAndCreateCode}
          onToggleInput={(session) =>
            model.runSessionAction(session.session, () =>
              bridge.setSessionInput(session.session, !session.inputEnabled),
            )
          }
          onSetSessionQuality={(session, quality) =>
            model.runSessionAction(session.session, () =>
              bridge.setSessionQuality(session.session, quality),
            )
          }
          onForceStop={handleForceStop}
          onRequestInputPermission={model.requestInputPermission}
          onToggleFileShare={(enabled) =>
            model.runFileShareAction(async () => {
              if (!enabled) model.dismissRejectedFiles();
              await bridge.setFileShare(enabled);
            })
          }
          onAddShareFiles={() =>
            model.runFileShareAction(async () => {
              const outcome = await bridge.addShareFiles();
              model.setRejectedShareFiles(outcome.rejected ?? []);
            })
          }
          onRemoveShareFile={(queueId) =>
            model.runFileShareAction(() => bridge.removeShareFile(queueId))
          }
        />
      ) : null}
      {model.tab === "pairing" ? (
        <PairingSection
          bridge={bridge}
          connected={model.snapshot.runtime.connected}
          lanIp={model.snapshot.lanIp}
          controlPort={model.snapshot.controlPort}
          pendingPairings={model.snapshot.pendingPairings}
          devices={model.snapshot.pairedState.devices}
          sources={model.snapshot.sources}
          activeOffer={model.activeOffer}
          startingPairing={model.startingPairing}
          language={model.language}
          t={t}
          palette={palette}
          onStartPairing={model.startPairingOffer}
          onActiveOfferChange={model.updateActiveOffer}
          onRefresh={() => {
            void model.refresh();
          }}
        />
      ) : null}
      {model.tab === "viewer" ? (
        <ViewerHubSection
          bridge={bridge}
          language={model.language}
          t={t}
          palette={palette}
          onOpenStream={model.openViewerStream}
        />
      ) : null}
      {model.tab === "settings" ? (
        <SettingsSection
          bridge={bridge}
          connected={model.snapshot.runtime.connected}
          language={model.language}
          themeMode={model.themeMode}
          t={t}
          palette={palette}
          onRefresh={() => {
            void model.refresh();
          }}
          onToggleLanguage={model.toggleLanguage}
          onToggleTheme={model.toggleTheme}
        />
      ) : null}
    </ScrollView>
  );

  if (isWide) {
    return (
      <View style={[styles.shellWide, { backgroundColor: palette.canvas }]}>
        <DesktopSidebar
          tab={model.tab}
          navItems={navItems}
          footerAddress={footerAddress}
          copiedAddress={model.copiedAddress}
          language={model.language}
          themeMode={model.themeMode}
          t={t}
          palette={palette}
          onSelectTab={model.setTab}
          onCopyAddress={() => model.copyAddress(footerAddress)}
          onToggleLanguage={model.toggleLanguage}
          onToggleTheme={model.toggleTheme}
        />
        {workspace}
      </View>
    );
  }

  return (
    <View style={[styles.shellCompact, { backgroundColor: palette.canvas }]}>
      <DesktopTopBar
        tab={model.tab}
        navItems={navItems}
        language={model.language}
        themeMode={model.themeMode}
        t={t}
        palette={palette}
        onSelectTab={model.setTab}
        onToggleLanguage={model.toggleLanguage}
        onToggleTheme={model.toggleTheme}
      />
      {workspace}
    </View>
  );
}

const styles = StyleSheet.create({
  streamShell: { flex: 1 },
  shellWide: { flex: 1, flexDirection: "row" },
  shellCompact: { flex: 1 },
  sidebar: {
    width: desktopMetrics.sidebarWidth,
    borderRightWidth: 1,
    padding: 16,
    justifyContent: "space-between",
    gap: 16,
  },
  sidebarTop: { gap: 20 },
  navList: { gap: 6 },
  navItemWide: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    minHeight: desktopMetrics.buttonMinHeight,
    paddingHorizontal: 12,
    borderRadius: desktopMetrics.controlRadius,
    borderWidth: 1,
    gap: 8,
  },
  navItemCompact: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    minHeight: desktopMetrics.buttonMinHeight,
    paddingHorizontal: 12,
    borderRadius: desktopMetrics.controlRadius,
    borderWidth: 1,
    gap: 6,
  },
  navLabel: { fontSize: 14, lineHeight: 20 },
  sidebarFooter: { borderTopWidth: 1, paddingTop: 12, gap: 10 },
  addressCopyRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 6,
  },
  footerAddress: { flex: 1, fontSize: 12, fontVariant: ["tabular-nums"] },
  footerControls: { flexDirection: "row", alignItems: "center", gap: 8 },
  topBar: {
    borderBottomWidth: 1,
    paddingHorizontal: 14,
    paddingVertical: 10,
    gap: 10,
  },
  topBarRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
  },
  topNavRow: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  workspace: { flex: 1 },
  workspaceContent: { padding: 16, gap: 16 },
  workspaceContentWide: { padding: 24, maxWidth: 880, width: "100%", alignSelf: "center" },
  urgentStack: { gap: 10 },
});
