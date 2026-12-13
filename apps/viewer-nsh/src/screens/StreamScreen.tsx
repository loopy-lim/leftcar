import {
  cleanup,
  effect,
  nativeComponent,
  signal,
  Text,
  View,
  type GestureResponderEvent,
  type InputRef,
  type KeyEvent,
  type MouseEvent,
  type WheelEvent,
} from "nsh";
import { Input, NavPage } from "nsh/base";
import { ViewerCore } from "leftcar-viewer-native";
import { t } from "../i18n";
import {
  nav,
  reconnectDisplayStream,
  requestRemoteInput,
  stopDisplayStream,
} from "../store";
import { Button } from "../ui/primitives";

const RemoteStreamSurface = nativeComponent<
  {
    instanceId: string;
    host: string;
    port: number;
    width: number;
    height: number;
    fps: number;
    rightClickMode: boolean;
    focusSeq: number;
  },
  {
    attached: { instanceId: string };
    surfaceResumed: { instanceId: string; alive: boolean };
    rightClickConsumed: Record<string, never>;
    error: { code: number; message: string };
  }
>("leftcar.streamSurface", {
  props: [
    "instanceId",
    "host",
    "port",
    "width",
    "height",
    "fps",
    "rightClickMode",
    "focusSeq",
  ],
  events: ["attached", "surfaceResumed", "rightClickConsumed", "error"],
});

const META_SHIFT = 1;
const META_ALT = 2;
const META_CTRL = 4096;
const META_META = 65536;

const KEY_CODE_MAP: Record<string, number> = {
  Escape: 111,
  Tab: 61,
  Enter: 66,
  Backspace: 67,
  Delete: 112,
  Space: 62,
  ArrowUp: 19,
  ArrowDown: 20,
  ArrowLeft: 21,
  ArrowRight: 22,
  Home: 122,
  End: 123,
  PageUp: 92,
  PageDown: 93,
  Insert: 124,
  CapsLock: 115,
  Minus: 69,
  Equal: 70,
  BracketLeft: 71,
  BracketRight: 72,
  Backslash: 73,
  Semicolon: 74,
  Quote: 75,
  Slash: 76,
  Comma: 55,
  Period: 56,
  Backquote: 68,
  F1: 131,
  F2: 132,
  F3: 133,
  F4: 134,
  F5: 135,
  F6: 136,
  F7: 137,
  F8: 138,
  F9: 139,
  F10: 140,
  F11: 141,
  F12: 142,
  MetaLeft: 117,
  MetaRight: 118,
  ControlLeft: 113,
  ControlRight: 114,
  ShiftLeft: 59,
  ShiftRight: 60,
  AltLeft: 57,
  AltRight: 58,
};

const CHAR_TO_ANDROID_KEY: Record<string, number> = {
  " ": 62,
  "-": 69,
  "_": 69,
  "=": 70,
  "+": 70,
  "[": 71,
  "{": 71,
  "]": 72,
  "}": 72,
  "\\": 73,
  "|": 73,
  ";": 74,
  ":": 74,
  "'": 75,
  "\"": 75,
  "/": 76,
  "?": 76,
  ",": 55,
  "<": 55,
  ".": 56,
  ">": 56,
  "`": 68,
  "~": 68,
};

function mapKeyNameOrCodeToAndroid(code: string, key: string): number {
  if (code && KEY_CODE_MAP[code] != null) return KEY_CODE_MAP[code];
  if (code.startsWith("Key") && code.length === 4) {
    const ch = code.charCodeAt(3);
    if (ch >= 65 && ch <= 90) return 29 + (ch - 65);
  }
  if (code.startsWith("Digit") && code.length === 6) {
    const ch = code.charCodeAt(5);
    if (ch >= 48 && ch <= 57) return 7 + (ch - 48);
  }
  if (key && KEY_CODE_MAP[key] != null) return KEY_CODE_MAP[key];
  if (key === " ") return 62;
  if (key.length === 1) {
    const upper = key.toUpperCase();
    const ch = upper.charCodeAt(0);
    if (ch >= 65 && ch <= 90) return 29 + (ch - 65);
    if (ch >= 48 && ch <= 57) return 7 + (ch - 48);
    if (CHAR_TO_ANDROID_KEY[key] != null) return CHAR_TO_ANDROID_KEY[key];
  }
  return 0;
}

function modifiersToMeta(modifiers: {
  shift?: boolean;
  control?: boolean;
  alt?: boolean;
  meta?: boolean;
}): number {
  let meta = 0;
  if (modifiers.shift) meta |= META_SHIFT;
  if (modifiers.alt) meta |= META_ALT;
  if (modifiers.control) meta |= META_CTRL;
  if (modifiers.meta) meta |= META_META;
  return meta;
}

function computeFittedRect(
  stageW: number,
  stageH: number,
  videoW: number,
  videoH: number,
) {
  if (stageW <= 0 || stageH <= 0 || videoW <= 0 || videoH <= 0) {
    return {
      width: Math.max(1, stageW),
      height: Math.max(1, stageH),
      offsetX: 0,
      offsetY: 0,
    };
  }
  const aspect = videoW / videoH;
  let width = stageW;
  let height = width / aspect;
  if (height > stageH) {
    height = stageH;
    width = height * aspect;
  }
  return {
    width: Math.max(1, Math.round(width)),
    height: Math.max(1, Math.round(height)),
    offsetX: Math.max(0, (stageW - width) / 2),
    offsetY: Math.max(0, (stageH - height) / 2),
  };
}

export function StreamScreen(props: {
  host: string;
  controlPort: number;
  sessionId: number;
  instanceId: string;
  mediaPort: number;
  sourceId: string | null;
  sourceIndex: number;
  captureBackend: string | null;
  displayName: string;
  width: number;
  height: number;
  fps: number;
}) {
  const activeSessionId = signal(props.sessionId);
  const activeInstanceId = signal(props.instanceId);
  const activeMediaPort = signal(props.mediaPort);
  const activeWidth = signal(props.width);
  const activeHeight = signal(props.height);
  const activeFps = signal(props.fps);

  const controlsOpen = signal(false);
  const keyboardOpen = signal(false);
  const liveTypingMode = signal(false);
  const rightClickMode = signal(false);
  const stickyCtrl = signal(false);
  const stickyAlt = signal(false);
  const stickyShift = signal(false);
  const stickySuper = signal(false);
  const focusSeq = signal(1);
  const textDraft = signal("");
  const surfaceError = signal<string | null>(null);
  const reconnecting = signal(false);
  const stageSize = signal({ width: 0, height: 0 });
  const stats = signal({
    alive: true,
    renderedFrames: 0,
    feedMs: 0,
    gaps: 0,
    inputStatus: -1,
  });

  let textInputRef: InputRef | null = null;
  let closed = false;
  let hasEverAttached = false;
  let deadPolls = 0;
  let pointerDown = false;
  let downX = 0.5;
  let downY = 0.5;
  let activeButton = 1;

  const clamp01 = (v: number) => Math.max(0, Math.min(1, v));

  const refocusSurface = () => {
    if (!keyboardOpen()) {
      focusSeq.update((n) => n + 1);
    }
  };

  const currentStickyMeta = () => {
    let meta = 0;
    if (stickyShift()) meta |= META_SHIFT;
    if (stickyAlt()) meta |= META_ALT;
    if (stickyCtrl()) meta |= META_CTRL;
    if (stickySuper()) meta |= META_META;
    return meta;
  };

  const clearStickyModifiers = () => {
    stickyCtrl.set(false);
    stickyAlt.set(false);
    stickyShift.set(false);
    stickySuper.set(false);
  };

  const fitted = () =>
    computeFittedRect(
      stageSize().width,
      stageSize().height,
      activeWidth(),
      activeHeight(),
    );

  const toNormalized = (x: number, y: number): [number, number] => {
    const rect = fitted();
    return [
      clamp01((x - rect.offsetX) / Math.max(1, rect.width)),
      clamp01((y - rect.offsetY) / Math.max(1, rect.height)),
    ];
  };

  const triggerReconnect = async () => {
    if (closed || reconnecting()) return;
    reconnecting.set(true);
    surfaceError.set(null);
    deadPolls = 0;
    try {
      const launched = await reconnectDisplayStream({
        host: props.host,
        controlPort: props.controlPort,
        previousSessionId: activeSessionId(),
        previousInstanceId: activeInstanceId(),
        sourceId: props.sourceId,
        sourceIndex: props.sourceIndex,
        width: activeWidth(),
        height: activeHeight(),
        fps: activeFps(),
        captureBackend: props.captureBackend,
        displayName: props.displayName,
      });
      if (closed) {
        await stopDisplayStream(
          launched.instanceId,
          props.host,
          props.controlPort,
          launched.sessionId,
        );
        return;
      }
      activeSessionId.set(launched.sessionId);
      activeMediaPort.set(launched.port);
      activeWidth.set(launched.width);
      activeHeight.set(launched.height);
      activeFps.set(launched.fps);
      activeInstanceId.set(launched.instanceId);
    } catch (err) {
      surfaceError.set(String(err));
    } finally {
      reconnecting.set(false);
    }
  };

  effect(() => {
    const timer = setInterval(() => {
      if (closed || reconnecting()) return;
      const s = ViewerCore.streamStats(activeInstanceId());
      stats.set({
        alive: s.alive,
        renderedFrames: s.renderedFrames,
        feedMs: s.feedMs,
        gaps: s.gaps,
        inputStatus: s.inputStatus,
      });
      if (s.alive) {
        deadPolls = 0;
      } else if (hasEverAttached) {
        deadPolls += 1;
        if (deadPolls >= 3) {
          void triggerReconnect();
        }
      }
    }, 500);
    cleanup(() => {
      closed = true;
      clearInterval(timer);
      ViewerCore.releaseInput(activeInstanceId());
    });
  });

  const handleClose = async () => {
    closed = true;
    await stopDisplayStream(
      activeInstanceId(),
      props.host,
      props.controlPort,
      activeSessionId(),
    );
    nav.pop();
  };

  const handleTouchStart = (e: GestureResponderEvent) => {
    const [nx, ny] = toNormalized(e.locationX, e.locationY);
    downX = nx;
    downY = ny;
    pointerDown = true;
    activeButton = rightClickMode() ? 2 : 1;
    ViewerCore.sendPointer(activeInstanceId(), 1, nx, ny, 0, 0, 0, 0);
    ViewerCore.sendPointer(
      activeInstanceId(),
      2,
      nx,
      ny,
      activeButton,
      activeButton,
      0,
      0,
    );
  };

  const handleTouchMove = (e: GestureResponderEvent) => {
    if (!pointerDown) return;
    const [nx, ny] = toNormalized(e.locationX, e.locationY);
    downX = nx;
    downY = ny;
    ViewerCore.sendPointer(activeInstanceId(), 1, nx, ny, activeButton, 0, 0, 0);
  };

  const handleTouchEnd = (e: GestureResponderEvent) => {
    if (!pointerDown) return;
    const [nx, ny] = toNormalized(e.locationX, e.locationY);
    pointerDown = false;
    ViewerCore.sendPointer(activeInstanceId(), 3, nx, ny, 0, activeButton, 0, 0);
    if (rightClickMode()) rightClickMode.set(false);
  };

  const handleMouseMove = (e: MouseEvent) => {
    const [nx, ny] = toNormalized(e.position.x, e.position.y);
    const btnMask =
      e.pressedButton === "right" ? 2 : e.pressedButton === "left" ? 1 : 0;
    ViewerCore.sendPointer(activeInstanceId(), 1, nx, ny, btnMask, 0, 0, 0);
  };

  const handleWheel = (e: WheelEvent) => {
    ViewerCore.sendPointer(
      activeInstanceId(),
      4,
      downX,
      downY,
      0,
      0,
      e.delta.x,
      e.delta.y,
    );
  };

  const handleKeyDown = (e: KeyEvent) => {
    const meta = modifiersToMeta(e.modifiers) | currentStickyMeta();
    const code = mapKeyNameOrCodeToAndroid(e.code, e.key);
    if (code > 0) {
      ViewerCore.sendKey(
        activeInstanceId(),
        code,
        0,
        meta,
        true,
        e.repeat ? 1 : 0,
      );
      if (currentStickyMeta() !== 0) clearStickyModifiers();
    } else if (e.key && e.key.length === 1 && meta === 0) {
      ViewerCore.sendText(activeInstanceId(), e.key);
    }
  };

  const handleKeyUp = (e: KeyEvent) => {
    const code = mapKeyNameOrCodeToAndroid(e.code, e.key);
    if (code > 0) {
      ViewerCore.sendKey(
        activeInstanceId(),
        code,
        0,
        modifiersToMeta(e.modifiers),
        false,
        0,
      );
    }
  };

  const sendQuickKey = (keyCode: number, explicitMeta = 0) => {
    const meta = explicitMeta | currentStickyMeta();
    ViewerCore.sendKey(activeInstanceId(), keyCode, 0, meta, true, 0);
    ViewerCore.sendKey(activeInstanceId(), keyCode, 0, meta, false, 0);
    if (currentStickyMeta() !== 0) clearStickyModifiers();
  };

  const sendDraftText = (appendEnter = false) => {
    const text = textDraft();
    const sticky = currentStickyMeta();
    if (text) {
      if (sticky !== 0 && text.length === 1) {
        const keyCode = mapKeyNameOrCodeToAndroid("", text);
        if (keyCode > 0) {
          sendQuickKey(keyCode, sticky);
          textDraft.set("");
          return;
        }
      }
      ViewerCore.sendText(activeInstanceId(), text);
      textDraft.set("");
    }
    if (appendEnter) {
      sendQuickKey(66);
    }
  };

  const handleDraftChange = (nextValue: string) => {
    const sticky = currentStickyMeta();
    if (sticky !== 0 && nextValue.length === 1) {
      const keyCode = mapKeyNameOrCodeToAndroid("", nextValue);
      if (keyCode > 0) {
        sendQuickKey(keyCode, sticky);
        textDraft.set("");
        return;
      }
    }
    if (liveTypingMode()) {
      const prev = textDraft();
      if (nextValue.length > prev.length && nextValue.startsWith(prev)) {
        const added = nextValue.slice(prev.length);
        // Send printable ASCII immediately; keep non-ASCII composing in draft until committed/submitted.
        if (/^[\x20-\x7e]+$/.test(added)) {
          ViewerCore.sendText(activeInstanceId(), added);
          textDraft.set("");
          return;
        }
      } else if (nextValue.length < prev.length) {
        const deleted = prev.length - nextValue.length;
        for (let i = 0; i < deleted; i += 1) {
          sendQuickKey(67);
        }
      }
    }
    textDraft.set(nextValue);
  };

  const toggleKeyboard = () => {
    const next = !keyboardOpen();
    keyboardOpen.set(next);
    if (next) {
      setTimeout(() => textInputRef?.focus(), 60);
    } else {
      clearStickyModifiers();
      focusSeq.update((n) => n + 1);
    }
  };

  return (
    <NavPage
      headerVisible={false}
      statusBar={{ hidden: true, foreground: "light" }}
      popOnSwipe={false}
      popOnBack={false}
      onBackPress={() => void handleClose()}
    >
      <View
        testID="stream-screen"
        class="relative flex-1 bg-black"
        focusable
        captureKeys={keyboardOpen() ? "none" : "all"}
        onKeyDown={handleKeyDown}
        onKeyUp={handleKeyUp}
      >
        <View
          testID="stream-surface-stage"
          class="flex-1 items-center justify-center bg-black"
          onLayout={(e) =>
            stageSize.set({
              width: e.bounds.size.width,
              height: e.bounds.size.height,
            })
          }
          onTouchStart={handleTouchStart}
          onTouchMove={handleTouchMove}
          onTouchEnd={handleTouchEnd}
          onMouseMove={handleMouseMove}
          onWheel={handleWheel}
        >
          <RemoteStreamSurface
            testID="remote-stream-surface"
            instanceId={activeInstanceId()}
            host={props.host}
            port={activeMediaPort()}
            width={activeWidth()}
            height={activeHeight()}
            fps={activeFps()}
            rightClickMode={rightClickMode()}
            focusSeq={focusSeq()}
            style={
              stageSize().width > 0
                ? { width: fitted().width, height: fitted().height }
                : { width: "100%", height: "100%" }
            }
            onAttached={() => {
              hasEverAttached = true;
              deadPolls = 0;
              surfaceError.set(null);
              refocusSurface();
            }}
            onSurfaceResumed={(ev) => {
              if (!ev.alive) {
                void triggerReconnect();
              } else {
                refocusSurface();
              }
            }}
            onRightClickConsumed={() => rightClickMode.set(false)}
            onError={(ev) => surfaceError.set(ev.message)}
          />
        </View>

        <If when={!controlsOpen()}>
          <View class="absolute top-3 right-3">
            <Button
              testID="stream-expand-bar"
              variant="secondary"
              size="compact"
              label={t().desktopViewer.openControls}
              class="border-white/15 bg-black/55"
              onPress={() => controlsOpen.set(true)}
            />
          </View>
        </If>

        <If when={controlsOpen()}>
          <View
            testID="stream-toolbar"
            class="absolute top-3 right-3 left-3 flex-row flex-wrap items-center justify-between gap-2 rounded-(--radius) border border-white/15 bg-black/80 px-3 py-2"
          >
            <View class="flex-row items-center gap-2">
              <Button
                testID="stream-close-btn"
                variant="danger"
                size="compact"
                icon="stop"
                label={t().common.stop}
                onPress={() => void handleClose()}
              />
              <Text class="text-xs font-semibold text-white">
                {props.displayName}
              </Text>
            </View>

            <View class="flex-row items-center gap-1.5">
              <If when={stats().inputStatus === 0}>
                <Button
                  testID="stream-request-input"
                  variant="primary"
                  size="compact"
                  icon="keyboard"
                  label={t().desktopViewer.request}
                  onPress={() =>
                    void requestRemoteInput(
                      props.host,
                      props.controlPort,
                      activeSessionId(),
                    )
                  }
                />
              </If>
              <Button
                testID="stream-right-click-toggle"
                variant={rightClickMode() ? "primary" : "secondary"}
                size="compact"
                label="R-Click"
                onPress={() => {
                  rightClickMode.update((v) => !v);
                  refocusSurface();
                }}
              />
              <Button
                testID="stream-keyboard-btn"
                variant={keyboardOpen() ? "primary" : "secondary"}
                size="compact"
                icon="keyboard"
                label="KB"
                onPress={toggleKeyboard}
              />
              <Button
                testID="stream-collapse-bar"
                variant="ghost"
                size="compact"
                label={t().desktopViewer.collapse}
                onPress={() => {
                  controlsOpen.set(false);
                  refocusSurface();
                }}
              />
            </View>
          </View>
        </If>

        <If when={reconnecting()}>
          <View class="absolute right-0 bottom-8 left-0 items-center">
            <View class="rounded-full border border-white/15 bg-black/80 px-4 py-2">
              <Text class="text-xs font-medium text-white">
                {t().viewer.udpReconnecting}
              </Text>
            </View>
          </View>
        </If>

        <If when={surfaceError() && !reconnecting()}>
          <View class="absolute right-4 bottom-8 left-4 items-center">
            <View class="flex-row items-center gap-3 rounded-(--radius) border border-destructive/40 bg-black/85 px-4 py-2.5">
              <Text class="text-xs text-destructive">{surfaceError() ?? ""}</Text>
              <Button
                testID="stream-reconnect-btn"
                variant="primary"
                size="compact"
                label={t().common.retry}
                onPress={() => void triggerReconnect()}
              />
            </View>
          </View>
        </If>

        <If when={keyboardOpen()}>
          <View
            testID="stream-keyboard-bar"
            class="absolute right-0 bottom-0 left-0 gap-2 border-t border-white/15 bg-black/90 px-3 py-2.5 pb-[env(safe-area-inset-bottom)]"
          >
            <View class="flex-row items-center gap-2">
              <Input
                ref={(el) => {
                  textInputRef = el;
                }}
                testID="stream-text-input"
                value={textDraft()}
                placeholder={
                  liveTypingMode()
                    ? "즉시 입력 모드 (영문/터미널 바로 전송)"
                    : "한글·문장 입력 후 전송 (Enter로 바로 전송)"
                }
                accessibilityLabel="Remote text input"
                autoFocus
                autoCorrect={false}
                autoCapitalize="none"
                autoComplete="off"
                returnKeyType="send"
                submitBehavior="submit"
                onChange={({ value }) => handleDraftChange(value)}
                onSubmit={() => sendDraftText(true)}
                class="h-11 flex-1 rounded-(--radius) border border-input bg-background px-3 text-sm text-foreground"
              />
              <Button
                testID="stream-typing-mode-btn"
                variant={liveTypingMode() ? "primary" : "secondary"}
                size="compact"
                label={liveTypingMode() ? "즉시" : "한글"}
                onPress={() => liveTypingMode.update((v) => !v)}
              />
              <Button
                testID="stream-send-text-btn"
                variant="primary"
                size="compact"
                label="Send"
                onPress={() => sendDraftText(false)}
              />
              <Button
                testID="stream-send-enter-btn"
                variant="secondary"
                size="compact"
                label="↵"
                onPress={() => sendDraftText(true)}
              />
            </View>
            <View class="flex-row flex-wrap items-center gap-1.5">
              <Button
                testID="mod-ctrl"
                variant={stickyCtrl() ? "primary" : "secondary"}
                size="compact"
                label="Ctrl"
                onPress={() => stickyCtrl.update((v) => !v)}
              />
              <Button
                testID="mod-alt"
                variant={stickyAlt() ? "primary" : "secondary"}
                size="compact"
                label="Alt"
                onPress={() => stickyAlt.update((v) => !v)}
              />
              <Button
                testID="mod-shift"
                variant={stickyShift() ? "primary" : "secondary"}
                size="compact"
                label="Shift"
                onPress={() => stickyShift.update((v) => !v)}
              />
              <Button
                testID="mod-super"
                variant={stickySuper() ? "primary" : "secondary"}
                size="compact"
                label="Super"
                onPress={() => stickySuper.update((v) => !v)}
              />
              <Button
                testID="key-esc"
                variant="secondary"
                size="compact"
                label="Esc"
                onPress={() => sendQuickKey(111)}
              />
              <Button
                testID="key-tab"
                variant="secondary"
                size="compact"
                label="Tab"
                onPress={() => sendQuickKey(61)}
              />
              <Button
                testID="key-lang"
                variant="secondary"
                size="compact"
                label="한/영"
                onPress={() => sendQuickKey(62, META_SHIFT)}
              />
              <Button
                testID="key-ctrl-c"
                variant="secondary"
                size="compact"
                label="C-c"
                onPress={() => sendQuickKey(31, META_CTRL)}
              />
              <Button
                testID="key-ctrl-v"
                variant="secondary"
                size="compact"
                label="C-v"
                onPress={() => sendQuickKey(50, META_CTRL)}
              />
              <Button
                testID="key-enter"
                variant="secondary"
                size="compact"
                label="Enter"
                onPress={() => sendQuickKey(66)}
              />
              <Button
                testID="key-backspace"
                variant="secondary"
                size="compact"
                label="Bksp"
                onPress={() => sendQuickKey(67)}
              />
              <Button
                testID="key-delete"
                variant="secondary"
                size="compact"
                label="Del"
                onPress={() => sendQuickKey(112)}
              />
              <Button
                testID="key-left"
                variant="secondary"
                size="compact"
                label="←"
                onPress={() => sendQuickKey(21)}
              />
              <Button
                testID="key-up"
                variant="secondary"
                size="compact"
                label="↑"
                onPress={() => sendQuickKey(19)}
              />
              <Button
                testID="key-down"
                variant="secondary"
                size="compact"
                label="↓"
                onPress={() => sendQuickKey(20)}
              />
              <Button
                testID="key-right"
                variant="secondary"
                size="compact"
                label="→"
                onPress={() => sendQuickKey(22)}
              />
            </View>
          </View>
        </If>
      </View>
    </NavPage>
  );
}
