import { useCallback, useEffect, useRef, useState } from "react";
import {
  Image,
  type GestureResponderEvent,
  type LayoutChangeEvent,
  StyleSheet,
  Text,
  TextInput,
  View,
} from "react-native";
import type { SupportedLanguage, TranslationSchema } from "@leftcar/ui-tokens";
import {
  mapStagePointToRemote,
  type HostDesktopBridge,
  type HostSourceView,
  type SavedComputerView,
  type ViewerStreamState,
} from "./bridge";
import { ActionButton, Badge, FitText, InlineNotice } from "./primitives";
import { desktopMetrics, type DesktopPalette } from "./theme";

export interface ActiveViewerSession {
  computer: SavedComputerView;
  display: HostSourceView;
  surfaceName: string;
  initialState: ViewerStreamState;
}

function streamBadgeText(
  stream: ViewerStreamState,
  language: SupportedLanguage,
  t: TranslationSchema,
): string {
  if (!stream.active) return language === "ko" ? "종료됨" : "Disconnected";
  if (stream.error) return language === "ko" ? "실패" : "Failed";
  if (stream.framesRendered > 0) return t.host.liveBadge;
  return language === "ko" ? "연결 중" : "Connecting";
}

function toolbarLabels(
  inputEnabled: boolean,
  awaitingControl: boolean,
  keyboardOpen: boolean,
  fullscreen: boolean,
  alwaysOnTop: boolean,
  language: SupportedLanguage,
) {
  const ko = language === "ko";
  return {
    control: inputEnabled
      ? ko
        ? "조작 중"
        : "Control active"
      : awaitingControl
        ? ko
          ? "조작 승인 대기 중"
          : "Awaiting approval"
        : ko
          ? "조작 요청"
          : "Request control",
    keyboard: keyboardOpen ? (ko ? "입력 닫기" : "Hide input") : ko ? "키보드 · 스크롤" : "Keys & scroll",
    fullscreen: fullscreen ? (ko ? "창 모드" : "Windowed") : ko ? "전체 화면" : "Fullscreen",
    pin: alwaysOnTop ? (ko ? "고정 해제" : "Unpin") : ko ? "항상 위" : "Pin",
  };
}

function RemoteInputBar({
  language,
  palette,
  onSendText,
  onRightClick,
  onScroll,
  onReleaseAll,
}: {
  language: SupportedLanguage;
  palette: DesktopPalette;
  onSendText: (text: string) => void;
  onRightClick: () => void;
  onScroll: (v: number) => void;
  onReleaseAll: () => void;
}) {
  const [text, setText] = useState("");
  const ko = language === "ko";
  const handleSubmit = () => {
    if (!text) return;
    onSendText(text);
    setText("");
  };

  return (
    <View
      style={[
        styles.inputBar,
        { backgroundColor: palette.surface, borderBottomColor: palette.line },
      ]}
    >
      <TextInput
        accessibilityLabel={ko ? "원격 컴퓨터에 텍스트 보내기" : "Send text to remote computer"}
        value={text}
        onChangeText={setText}
        onSubmitEditing={handleSubmit}
        placeholder={ko ? "원격으로 보낼 텍스트 입력…" : "Type text to send remotely…"}
        placeholderTextColor={palette.muted}
        style={[
          styles.textInput,
          { color: palette.text, borderColor: palette.border, backgroundColor: palette.canvas },
        ]}
      />
      <ActionButton
        label={ko ? "전송" : "Send"}
        onPress={handleSubmit}
        disabled={!text}
        palette={palette}
        compact
      />
      <ActionButton
        label={ko ? "우클릭" : "Right click"}
        onPress={onRightClick}
        palette={palette}
        compact
      />
      <ActionButton
        label={ko ? "위로 스크롤" : "Scroll up"}
        onPress={() => onScroll(120)}
        palette={palette}
        compact
      />
      <ActionButton
        label={ko ? "아래로 스크롤" : "Scroll down"}
        onPress={() => onScroll(-120)}
        palette={palette}
        compact
      />
      <ActionButton
        label={ko ? "입력 해제" : "Release keys"}
        onPress={onReleaseAll}
        palette={palette}
        variant="ghost"
        compact
      />
    </View>
  );
}

function ViewerStreamToolbar({
  title,
  stream,
  awaitingControl,
  keyboardOpen,
  fullscreen,
  alwaysOnTop,
  busyControl,
  language,
  t,
  palette,
  onToggleControl,
  onToggleKeyboard,
  onToggleFullscreen,
  onToggleAlwaysOnTop,
  onClose,
}: {
  title: string;
  stream: ViewerStreamState;
  awaitingControl: boolean;
  keyboardOpen: boolean;
  fullscreen: boolean;
  alwaysOnTop: boolean;
  busyControl: boolean;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onToggleControl: () => void;
  onToggleKeyboard: () => void;
  onToggleFullscreen: () => void;
  onToggleAlwaysOnTop: () => void;
  onClose: () => void;
}) {
  const labels = toolbarLabels(
    stream.inputEnabled,
    awaitingControl,
    keyboardOpen,
    fullscreen,
    alwaysOnTop,
    language,
  );
  const rttSuffix = stream.rttMs != null ? ` · ${stream.rttMs}ms` : "";

  return (
    <View
      style={[
        styles.toolbar,
        { backgroundColor: palette.surface, borderBottomColor: palette.line },
      ]}
    >
      <View style={styles.identity}>
        <Text style={[styles.title, { color: palette.text }]} numberOfLines={1}>
          {title}
        </Text>
        <View style={styles.metaRow}>
          <Badge
            label={streamBadgeText(stream, language, t)}
            tone={stream.active && !stream.error ? "live" : "danger"}
            palette={palette}
          />
          <FitText style={[styles.metrics, { color: palette.muted }]}>
            {`${stream.width}×${stream.height}${rttSuffix}`}
          </FitText>
        </View>
      </View>
      <View style={styles.controls}>
        <ActionButton
          label={labels.control}
          glyph="control"
          onPress={onToggleControl}
          disabled={busyControl || awaitingControl || !stream.active || Boolean(stream.error)}
          palette={palette}
          variant={stream.inputEnabled ? "primary" : "secondary"}
          compact
        />
        {stream.inputEnabled ? (
          <ActionButton
            label={labels.keyboard}
            onPress={onToggleKeyboard}
            palette={palette}
            variant="ghost"
            compact
          />
        ) : null}
        <ActionButton
          label={labels.fullscreen}
          onPress={onToggleFullscreen}
          palette={palette}
          variant="ghost"
          compact
        />
        <ActionButton
          label={labels.pin}
          onPress={onToggleAlwaysOnTop}
          palette={palette}
          variant="ghost"
          compact
        />
        <ActionButton
          label={t.common.close}
          glyph="close"
          onPress={onClose}
          palette={palette}
          variant="danger"
          compact
        />
      </View>
    </View>
  );
}

function failureNotice(
  stream: ViewerStreamState,
  actionFailure: string | null,
  language: SupportedLanguage,
): { title: string; detail: string } | null {
  const ko = language === "ko";
  const reason =
    actionFailure ?? stream.terminatedReason ?? stream.error ?? stream.commandError;
  const pictureFailed =
    !stream.active || stream.terminatedReason !== null || stream.error !== null;
  if (!reason && !pictureFailed) return null;
  return {
    detail:
      reason ??
      (ko ? "원격 화면 스트림이 종료되었습니다." : "The remote display stream ended."),
    title: !pictureFailed
      ? ko
        ? "요청을 처리하지 못했습니다"
        : "Request failed"
      : stream.framesRendered === 0
        ? ko
          ? "원격 화면을 열 수 없습니다"
          : "Could not open the remote display"
        : ko
          ? "원격 화면 연결이 중단되었습니다"
          : "Remote display interrupted",
  };
}

export function ViewerStreamView({
  bridge,
  session,
  language,
  t,
  palette,
  onClose,
}: {
  bridge: HostDesktopBridge;
  session: ActiveViewerSession;
  language: SupportedLanguage;
  t: TranslationSchema;
  palette: DesktopPalette;
  onClose: () => void;
}) {
  const [stream, setStream] = useState<ViewerStreamState>(session.initialState);
  const [keyboardOpen, setKeyboardOpen] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [busyControl, setBusyControl] = useState(false);
  const [pendingControl, setPendingControl] = useState(false);
  const [actionFailure, setActionFailure] = useState<string | null>(null);
  const [reconnecting, setReconnecting] = useState(false);
  const stageLayoutRef = useRef({ width: 0, height: 0 });
  const lastRemotePointRef = useRef({ x: 32768, y: 32768 });
  const mountedRef = useRef(false);

  const applyStreamState = useCallback((next: ViewerStreamState) => {
    if (next.inputEnabled || !next.active || next.error || next.commandError) {
      setPendingControl(false);
    }
    setStream(next);
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    bridge.setWindowTitle(`Leftcar — ${session.computer.name} · ${session.display.name}`);
    const timer = setInterval(() => {
      void bridge
        .viewerStreamState()
        .then((next) => {
          if (mountedRef.current) applyStreamState(next);
        })
        .catch(() => undefined);
    }, 500);
    return () => {
      mountedRef.current = false;
      clearInterval(timer);
      bridge.setWindowFullscreen(false);
      bridge.setWindowAlwaysOnTop(false);
      bridge.setWindowTitle("Leftcar");
      void bridge.sendViewerInput({ kind: "release_all" }).catch(() => undefined);
      void bridge.closeViewerStream().catch(() => undefined);
    };
  }, [applyStreamState, bridge, session.computer.name, session.display.name]);

  const handleToggleControl = useCallback(() => {
    setBusyControl(true);
    setActionFailure(null);
    const nextEnabled = !stream.inputEnabled;
    if (!nextEnabled) {
      setKeyboardOpen(false);
      void bridge.sendViewerInput({ kind: "release_all" }).catch(() => undefined);
    }
    void bridge
      .setViewerControl(nextEnabled)
      .then(() => {
        if (mountedRef.current) setPendingControl(nextEnabled);
      })
      .then(() => bridge.viewerStreamState())
      .then((next) => {
        if (mountedRef.current) applyStreamState(next);
      })
      .catch((cause: unknown) => {
        if (mountedRef.current) {
          setPendingControl(false);
          setActionFailure(String(cause instanceof Error ? cause.message : cause));
        }
      })
      .finally(() => {
        if (mountedRef.current) setBusyControl(false);
      });
  }, [applyStreamState, bridge, stream.inputEnabled]);

  const handleReconnect = useCallback(() => {
    if (reconnecting) return;
    setReconnecting(true);
    setActionFailure(null);
    setPendingControl(false);
    void bridge
      .openViewerStream({
        host: session.computer.host,
        port: session.computer.port,
        sourceId: session.display.sourceId,
        sourceIndex: session.display.index,
        width: session.display.width,
        height: session.display.height,
        fps: 60,
        surfaceName: session.surfaceName,
      })
      .then((next) => {
        if (mountedRef.current) applyStreamState(next);
      })
      .catch((cause: unknown) => {
        if (mountedRef.current) {
          setActionFailure(String(cause instanceof Error ? cause.message : cause));
        }
      })
      .finally(() => {
        if (mountedRef.current) setReconnecting(false);
      });
  }, [applyStreamState, bridge, reconnecting, session]);

  const forwardPointer = (
    event: GestureResponderEvent,
    kind: "move" | "button",
    down?: boolean,
  ) => {
    if (!stream.inputEnabled || !stream.active) return;
    const { width, height } = stageLayoutRef.current;
    const mapped = mapStagePointToRemote(
      event.nativeEvent.locationX,
      event.nativeEvent.locationY,
      width,
      height,
      stream.width,
      stream.height,
    );
    if (!mapped) return;
    lastRemotePointRef.current = mapped;
    void bridge
      .sendViewerInput({ kind, x: mapped.x, y: mapped.y, button: 1, down: Boolean(down) })
      .catch(() => undefined);
  };

  const handleReleaseAll = () => {
    void bridge.sendViewerInput({ kind: "release_all" }).catch(() => undefined);
  };

  const handleRightClick = () => {
    const { x, y } = lastRemotePointRef.current;
    void bridge
      .sendViewerInput({ kind: "button", x, y, button: 2, down: true })
      .then(() => bridge.sendViewerInput({ kind: "button", x, y, button: 2, down: false }))
      .catch(() => undefined);
  };

  const handleStageLayout = (event: LayoutChangeEvent) => {
    const { width, height } = event.nativeEvent.layout;
    stageLayoutRef.current = { width, height };
  };

  const failure = failureNotice(stream, actionFailure, language);
  const reconnectLabel = reconnecting
    ? t.desktopViewer.loading
    : language === "ko"
      ? "다시 연결"
      : "Reconnect";

  return (
    <View style={[styles.root, { backgroundColor: palette.canvas }]}>
      <ViewerStreamToolbar
        title={`${session.computer.name} · ${session.display.name}`}
        stream={stream}
        awaitingControl={pendingControl}
        keyboardOpen={keyboardOpen}
        fullscreen={fullscreen}
        alwaysOnTop={alwaysOnTop}
        busyControl={busyControl}
        language={language}
        t={t}
        palette={palette}
        onToggleControl={handleToggleControl}
        onToggleKeyboard={() => setKeyboardOpen((prev) => !prev)}
        onToggleFullscreen={() => {
          const next = !fullscreen;
          setFullscreen(next);
          bridge.setWindowFullscreen(next);
        }}
        onToggleAlwaysOnTop={() => {
          const next = !alwaysOnTop;
          setAlwaysOnTop(next);
          bridge.setWindowAlwaysOnTop(next);
        }}
        onClose={onClose}
      />

      {stream.inputEnabled && keyboardOpen ? (
        <RemoteInputBar
          language={language}
          palette={palette}
          onSendText={(text) => {
            void bridge.sendViewerInput({ kind: "text", text }).catch(() => undefined);
          }}
          onRightClick={handleRightClick}
          onScroll={(v) => {
            void bridge.sendViewerInput({ kind: "scroll", scrollH: 0, scrollV: v }).catch(() => undefined);
          }}
          onReleaseAll={handleReleaseAll}
        />
      ) : null}

      {failure ? (
        <View style={styles.noticeWrap}>
          <InlineNotice
            tone="danger"
            palette={palette}
            title={failure.title}
            detail={failure.detail}
            actionLabel={reconnectLabel}
            actionGlyph="refresh"
            actionDisabled={reconnecting}
            onAction={handleReconnect}
          />
        </View>
      ) : null}

      <View
        style={styles.stage}
        onLayout={handleStageLayout}
        onStartShouldSetResponder={() => stream.inputEnabled}
        onMoveShouldSetResponder={() => stream.inputEnabled}
        onResponderGrant={(event) => forwardPointer(event, "button", true)}
        onResponderMove={(event) => forwardPointer(event, "move", true)}
        onResponderRelease={(event) => forwardPointer(event, "button", false)}
        onResponderTerminate={handleReleaseAll}
      >
        <View pointerEvents="none" style={StyleSheet.absoluteFill}>
          <Image
            source={{ uri: `unikit-surface://${stream.surfaceName}` }}
            resizeMode="contain"
            accessibilityLabel={`${session.computer.name} ${session.display.name}`}
            style={styles.surfaceImage}
          />
        </View>
        {stream.active && stream.framesRendered === 0 && !failure ? (
          <View pointerEvents="none" style={styles.waitingOverlay}>
            <FitText style={styles.waitingText}>
              {language === "ko"
                ? "원격 화면의 첫 프레임을 기다리는 중…"
                : "Waiting for the first remote display frame…"}
            </FitText>
          </View>
        ) : null}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1 },
  toolbar: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
    paddingHorizontal: 14,
    paddingVertical: 10,
    borderBottomWidth: 1,
    flexWrap: "wrap",
  },
  inputBar: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderBottomWidth: 1,
    flexWrap: "wrap",
  },
  textInput: {
    flex: 1,
    minWidth: 180,
    minHeight: desktopMetrics.compactMinHeight,
    borderWidth: 1,
    borderRadius: desktopMetrics.controlRadius,
    paddingHorizontal: 10,
    paddingVertical: 6,
    fontSize: 13,
  },
  identity: { flex: 1, minWidth: 180, gap: 4 },
  title: { fontSize: 15, fontWeight: "700", lineHeight: 20 },
  metaRow: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  metrics: { fontSize: 12, fontVariant: ["tabular-nums"] },
  controls: { flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" },
  noticeWrap: { padding: 12 },
  stage: {
    flex: 1,
    backgroundColor: "#0B0D12",
    justifyContent: "center",
    alignItems: "center",
    overflow: "hidden",
  },
  surfaceImage: { width: "100%", height: "100%" },
  waitingOverlay: {
    position: "absolute",
    paddingHorizontal: 16,
    paddingVertical: 10,
    borderRadius: 8,
    backgroundColor: "rgba(17, 19, 24, 0.82)",
  },
  waitingText: { color: "#F4F4F5", fontSize: 13, fontWeight: "600" },
});
