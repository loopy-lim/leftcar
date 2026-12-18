import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Alert, AppState } from "react-native";
import { statusPollingInterval } from "./status-polling";
const subscribeVisibility = (listener: () => void) => {
  const subscription = AppState.addEventListener("change", listener);
  return () => subscription.remove();
};
const isCatalogVisible = () => AppState.currentState === null || AppState.currentState === "active";
import type { StreamControlRequest } from "./launch-stream";
import { sameStreamLifetime, captureStreamSelection, isStreamOperationCancelled } from "./stream-lifetime-operation";
import {
  observeAdaptiveResolution,
  recordAdaptiveResolutionResult,
  seedAdaptiveResolutionState,
  type AdaptiveQualityState,
  type AdaptiveResolutionAction,
  type AdaptiveResolutionState,
  type AdaptiveTarget,
} from "./adaptive-resolution";
import {
  hostQueuePressureUs,
  receiverRenderedFps,
} from "./receiver-telemetry";
import { requestWithReconnect, requestForCurrentSelection } from "./catalog-helpers";
import { controlHost } from "./session";
import { streamSessionStore } from "./stream-session-store";
import { thermalState } from "./thermal-state";
import { shouldSwitchTransport } from "./transport-switch";
import {
  claimStreamRestore,
  classifyHostTermination,
  releaseStreamRestore,
  subscribeStreamTermination,
  type RestartRequest,
} from "./stream-termination";
import { reportInputEnableRequestResult, subscribeInputEnableRequested } from "./stream-input-request";
import { requestStreamInputApproval } from "./input-approval-request";
import { subscribeWindowSizeChanged } from "./stream-window-size";
import {
  getUsbState,
  resolveTransport,
  subscribeUsbState,
  type UsbAccessoryState,
} from "./usb";
import { formatErrorMessage, type StatusView } from "./control";
import { currentTranslation } from "./language-store";
import { interpolate } from "@leftcar/ui-tokens";
import type { ActiveStream, RestoredStream } from "./catalog-model-types";
import type { UdpStabilitySelection } from "./udp-stability";

export function useStreamController(
  restoreStream: (active: ActiveStream) => Promise<RestoredStream>,
  reconfigureStream?: (
    active: ActiveStream,
    target: AdaptiveTarget,
    qualityState: AdaptiveQualityState,
  ) => Promise<RestoredStream>,
) {
  // 오류 문구는 발생 시점 언어를 따른다 — 훅 t를 넣으면 언어 전환마다
  // 장기 콜백 신원이 흔들리므로 모듈 저장소에서 직접 읽는다.
  const host = controlHost();
  const store = streamSessionStore(host);
  const streams = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getSnapshot);
  // 스트림 오류는 이 훅이 소유하고 반환한다 — 부모 setter를 effect에서
  // 호출해 상태를 끌어올리는 대신, 표시 주체(카탈로그)가 반환값을 합성한다.
  const [streamError, setStreamError] = useState<string | null>(null);
  const recoveryInFlight = store.recoveryInFlight;
  const recoveryError = useSyncExternalStore(store.subscribe, store.getRecoveryError, store.getRecoveryError);
  const lastRestartAt = useRef(new Map<number, number>());
  const notifiedTerminations = useRef(new Set<number>());
  const streamsRef = store.streamsRef;
  const adaptiveStates = useRef(new Map<number, AdaptiveResolutionState>());
  const adaptiveLoss = useRef(new Map<number, number>());
  const adaptiveRecovery = useRef(new Map<number, number>());
  const adaptiveFloorCollapse = useRef(new Map<number, number>());
  const adaptiveRebinds = useRef(new Map<number, ActiveStream>());
  const adaptiveLifetimes = useRef(new Map<number, ActiveStream>());
  const reconfigureStreamRef = useRef(reconfigureStream);
  const updateStreams = store.update;
  const endUnownedRestart = useCallback(
    (session: number, request: StreamControlRequest) => {
      if (streamsRef.current.some(stream => stream.session === session)) return;
      void request("stopStream", { session }).catch((cause) => {
        setStreamError(interpolate(currentTranslation().viewer.errStopOrphaned, { detail: formatErrorMessage(cause) }));
      });
    },
    [streamsRef],
  );
  const applyRestartedStream = useCallback((active: ActiveStream, restarted: RestoredStream, cleanupRequest: StreamControlRequest) => {
    if (!streamsRef.current.some(current => sameStreamLifetime(current, active))) {
      endUnownedRestart(restarted.session, cleanupRequest);
      return;
    }
    const startedAt = Date.now();
    updateStreams(previous => previous.map(current => sameStreamLifetime(current, active) ? { ...current, ...restarted, startedAt } : current));
  }, [endUnownedRestart, streamsRef, updateStreams]);
  const queryClient = useQueryClient();
  const visible = useSyncExternalStore(subscribeVisibility, isCatalogVisible, () => true);
  const statusQuery = useQuery({
    queryKey: ["host-status", host],
    queryFn: () => requestWithReconnect<StatusView>("getStatus"),
    // 2s samples while a stream is live (Q9/J1): each tick is a full JSON +
    // ChaCha seal/open round trip over ~80 fields, a measurable thermal
    // driver in freeform/XR. The adaptive-resolution observer tolerates this
    // cadence — it counts congestion/stability windows, not seconds, and its
    // wall-clock gates are the rebind cooldown (5s, up to 5min after repeated
    // upshift failures). Downshift (~2 windows)
    // and upshift (~4 windows) therefore react in ~4s/~8s instead of
    // ~2s/~4s; the catalog screen already ran this cadence when idle.
    refetchInterval: statusPollingInterval(streams.length, visible),
    refetchIntervalInBackground: streams.length > 0,
    enabled: Boolean(host),
    staleTime: 1_000,
  });
  const statusView = statusQuery.data;
  const hasFreshStatus = statusQuery.isSuccess && statusQuery.isFetchedAfterMount;

  /**
   * 재시작 뮤테이션 옵션 — 자동 복구(nativeTermination/hostStatus)와 전송
   * 전환(transportSwitch)이 같은 restore→갱신→해제 골격을 쓰고 실패 메시지
   * 키만 다르다. 훅 호출은 컴포넌트 최상위에서 펼친다(rules-of-hooks).
   */
  const restartMutationOptions = (
    errorKey: "errRestoreFailed" | "errTransportSwitchFailed",
  ) => ({
    onMutate: () => ({ ownsSelection: captureStreamSelection(host) }),
    mutationFn: async (request: RestartRequest) => {
      const ownsSelection = captureStreamSelection(host);
      const cleanupRequest = requestForCurrentSelection(host);
      const restarted = await restoreStream(request.active);
      return { ...request, restarted, cleanupRequest, ownsSelection };
    },
    onSuccess: ({ active, restarted, cleanupRequest, ownsSelection }: RestartRequest & {
      restarted: RestoredStream; cleanupRequest: StreamControlRequest; ownsSelection: () => boolean;
    }) => {
      if (!ownsSelection()) {
        endUnownedRestart(restarted.session, cleanupRequest);
        return;
      }
      applyRestartedStream(active, restarted, cleanupRequest);
      setStreamError(null);
      void queryClient.invalidateQueries({ queryKey: ["host-status", host] });
    },
    onError: (error: unknown, request: RestartRequest, owner?: { ownsSelection: () => boolean }) => {
      if (!owner?.ownsSelection() || isStreamOperationCancelled(error) ||
          !streamsRef.current.some(stream => sameStreamLifetime(stream, request.active))) return;
      console.warn("[leftcar] stream restore failed", error instanceof Error ? error.stack : typeof error);
      // A failed bounded rebind keeps the existing logical stream visible so
      // the same Activity can retry on its current Surface; the caller owns
      // the explicit retry action and no automatic loop is created.
      setStreamError(interpolate(currentTranslation().viewer[errorKey], { detail: formatErrorMessage(error) }));
    },
    onSettled: (_data: unknown, _error: unknown, request: RestartRequest) => {
      releaseStreamRestore(recoveryInFlight, request.active.session);
    },
  });

  useEffect(() => {
    const request = requestForCurrentSelection(host);
    store.configureRecovery({
      subscribe: subscribeStreamTermination,
      restore: restoreStream,
      captureOwner: () => captureStreamSelection(host),
      formatError: formatErrorMessage,
      stop: async session => { await request("stopStream", { session }); },
    });
    // The store keeps this subscription until its last native window closes.
    // MainActivity unmount is not a stream lifetime boundary.
  }, [host, restoreStream, store]);

  useEffect(() => {
    // XR 창 크기 유지(2026-09-20): 네이티브 창이 핸들 리사이즈 최종 크기를
    // 보고하면 같은 호스트에 setWindowSize로 저장한다. 실패해도 스트림은
    // 영향받지 않는다 — 다음 창이 시스템 기본 크기로 열릴 뿐이다.
    const request = requestForCurrentSelection(host);
    const subscription = subscribeWindowSizeChanged(({ widthPx, heightPx }) => {
      void request("setWindowSize", { widthPx, heightPx }).catch((error: unknown) => {
        console.warn("[leftcar] window size report failed", error);
      });
    });
    return () => subscription.remove();
  }, [host]);

  useEffect(() => {
    // Delivery feedback belongs to the requesting native window. Only the
    // Host's existing permission packet can enable remote input after approval.
    const subscription = subscribeInputEnableRequested((event) => {
      void requestStreamInputApproval({
        host,
        event,
        getSnapshot: () => streamsRef.current,
        reportResult: reportInputEnableRequestResult,
      });
    });
    return () => subscription.remove();
  }, [host, streamsRef]);

  useEffect(() => {
    reconfigureStreamRef.current = reconfigureStream;
  }, [reconfigureStream]);

  useEffect(() => {
    const activeIds = new Set(streams.map((stream) => stream.session));
    for (const active of streams) {
      const lifetime = adaptiveLifetimes.current.get(active.session);
      if (!lifetime || !sameStreamLifetime(lifetime, active)) {
        adaptiveLifetimes.current.set(active.session, active);
        adaptiveLoss.current.delete(active.session);
        adaptiveRecovery.current.delete(active.session);
        adaptiveFloorCollapse.current.delete(active.session);
        adaptiveRebinds.current.delete(active.session);
        // Seed from what is actually running (responsive starts sit below the
        // source maximum), not from the maximum itself. Seeding only happens
        // when a session appears — never per sample, so hysteresis keeps
        // accumulating between real changes.
        adaptiveStates.current.set(
          active.session,
          seedAdaptiveResolutionState(
            active.sourceTarget,
            active.activeTarget,
            { nowMs: Date.now() },
          ),
        );
      }
    }
    for (const session of adaptiveStates.current.keys()) {
      if (!activeIds.has(session)) {
        adaptiveStates.current.delete(session);
        adaptiveLifetimes.current.delete(session);
        adaptiveLoss.current.delete(session);
        adaptiveRecovery.current.delete(session);
        adaptiveFloorCollapse.current.delete(session);
        adaptiveRebinds.current.delete(session);
      }
    }
  }, [streams]);

  const { mutate: switchTransport } = useMutation(restartMutationOptions("errTransportSwitchFailed"));
  const switchTransportRef = useRef(switchTransport);
  useEffect(() => {
    switchTransportRef.current = switchTransport;
  }, [switchTransport]);

  useEffect(() => {
    // A reopened catalog can initially see a cached status from before its
    // retained windows started. Reconcile only after a successful fresh poll.
    if (!statusView || !hasFreshStatus) return;
    const sessionsById = new Map(
      statusView.sessions.map((session) => [session.session, session]),
    );
    const now = Date.now();
    for (const active of streams) {
      const session = sessionsById.get(active.session);
      const unhealthy =
        !session || ["error", "stopped", "unknown"].includes(session.state);
      const terminalMessage = session?.error ?? "";
      const hostTermination = classifyHostTermination(terminalMessage);
      if (hostTermination) {
        // Host stop retires logical ownership immediately. A pending restore
        // cannot publish a replacement while native close ACK is delayed.
        updateStreams(previous => previous.filter(item => !sameStreamLifetime(item, active)));
        const ownsSelection = captureStreamSelection(host);
        const cleanup = active.reservation?.close() ?? Promise.resolve();
        void cleanup.catch((cause) => {
          if (ownsSelection() && !isStreamOperationCancelled(cause)) setStreamError(formatErrorMessage(cause));
        });
        lastRestartAt.current.delete(active.session);
        // 알림은 한 채널만: 네이티브 스트림 창이 살아 있으면 창이 종료 사유를
        // 이미 보여 준다(토스트/HUD). 창이 없을 때만 앱 쪽 Alert가 알린다.
        if (
          hostTermination !== "viewerClosed" &&
          active.reservation == null &&
          !notifiedTerminations.current.has(active.session)
        ) {
          notifiedTerminations.current.add(active.session);
          const copy = currentTranslation().viewer;
          Alert.alert(
            copy.streamEndedTitle,
            copy.streamEndedByHost,
          );
        }
        continue;
      }
      if (
        !unhealthy ||
        now - active.startedAt < 5_000 ||
        now - (lastRestartAt.current.get(active.session) ?? 0) < 5_000 ||
        recoveryInFlight.has(active.session)
      ) {
        continue;
      }

      lastRestartAt.current.set(active.session, now);
      store.recover(active);
    }
  }, [hasFreshStatus, host, recoveryInFlight, statusView, store, streams, updateStreams]);

  const runAdaptiveRebind = useCallback(
    async (
      active: ActiveStream,
      state: AdaptiveResolutionState,
      action: Exclude<AdaptiveResolutionAction, { kind: "keep" }>,
    ) => {
      const reconfigure = reconfigureStreamRef.current;
      if (!reconfigure || adaptiveRebinds.current.has(active.session)) return;
      // A pending restart/transport switch owns the session; an adaptive
      // reconfigure issued underneath it would race the replacement.
      if (recoveryInFlight.has(active.session)) return;
      const ownsSelection = captureStreamSelection(host);
      const isCurrent = () => ownsSelection() && streamsRef.current.some(item => sameStreamLifetime(item, active));
      if (!isCurrent()) return;
      adaptiveRebinds.current.set(active.session, active);
      const pendingQualityState: AdaptiveQualityState =
        action.kind === "downshift" ? "fallback" : "native";
      try {
        const restarted = await reconfigure(active, action.target, pendingQualityState);
        // The session may have been replaced/removed while the reconfigure
        // was in flight; only apply results to the stream that still exists.
        if (!isCurrent()) {
          return;
        }
        const acceptedTarget = {
          width: restarted.width ?? action.target.width,
          height: restarted.height ?? action.target.height,
          fps: restarted.fps ?? action.target.fps,
        };
        const result = recordAdaptiveResolutionResult(
          state,
          action,
          true,
          Date.now(),
          acceptedTarget,
        );
        adaptiveStates.current.set(active.session, result.state);
        updateStreams((previous) => previous.map((item) => {
          if (!sameStreamLifetime(item, active)) return item;
          return {
            ...item,
            ...restarted,
            width: acceptedTarget.width,
            height: acceptedTarget.height,
            fps: acceptedTarget.fps,
            activeTarget: acceptedTarget,
            qualityState: result.state.qualityState,
          };
        }));
        setStreamError(null);
      } catch (error) {
        if (!isCurrent() || isStreamOperationCancelled(error)) return;
        const result = recordAdaptiveResolutionResult(
          state,
          action,
          false,
          Date.now(),
        );
        adaptiveStates.current.set(active.session, result.state);
        setStreamError(interpolate(currentTranslation().viewer.errAdaptiveResize, { detail: formatErrorMessage(error) }));
      } finally {
        if (adaptiveRebinds.current.get(active.session) === active) adaptiveRebinds.current.delete(active.session);
      }
    },
    [host, recoveryInFlight, streamsRef, updateStreams],
  );

  useEffect(() => {
    if (!statusView || !reconfigureStreamRef.current) return;
    // Thermal 캡은 상태 폴링 리듬에서만 갱신한다 — 별도 폴링 루프는
    // R-011을 악화하므로 만들지 않는다(ADR-0006). stale이면 비동기 갱신을
    // 걸고, 이번 틱은 직전 캡으로 관측한다(2초 지연은 thermal 스케일에서 무의미).
    if (thermalState.isStale()) void thermalState.refresh();
    const thermalShortSideCap = thermalState.currentCaps().startShortSideCap;
    const sessionsById = new Map(
      statusView.sessions.map((session) => [session.session, session]),
    );
    for (const active of streamsRef.current) {
      const session = sessionsById.get(active.session);
      if (!session) continue;
      const loss =
        (session.receiverFrameGaps ?? 0) +
        (session.receiverInputDrops ?? 0) +
        (session.receiverIncompleteAus ?? 0) +
        (session.receiverStaleInputDrops ?? session.receiverStaleFrames ?? 0);
      const recovery =
        (session.recoveryKeyframes ?? 0) +
        (session.receiverPairedIdrEpisodes ?? 0) +
        (session.receiverSuppressedRecoveryRequests ?? 0);
      const floorCollapse = session.bitrateFloorCollapseCount ?? 0;
      const previousFloorCollapse = adaptiveFloorCollapse.current.get(active.session);
      const previousLoss = adaptiveLoss.current.get(active.session);
      const previousRecovery = adaptiveRecovery.current.get(active.session);
      adaptiveLoss.current.set(active.session, loss);
      adaptiveRecovery.current.set(active.session, recovery);
      adaptiveFloorCollapse.current.set(active.session, floorCollapse);
      if (previousLoss === undefined || previousRecovery === undefined || previousFloorCollapse === undefined) continue;
      const state = adaptiveStates.current.get(active.session) ??
        seedAdaptiveResolutionState(active.sourceTarget, active.activeTarget);
      // 수신기 renderedFps는 신선한 피드백에서만 관측값으로 전달한다 —
      // 없거나 오래된 값은 0으로 만들지 않고 생략한다 (구 Host 호환).
      const renderedFps = receiverRenderedFps(session);
      const observed = observeAdaptiveResolution(state, {
        nowMs: Date.now(),
        receiverLossDelta: Math.max(0, loss - previousLoss),
        encodedFps: session.encodeOutputFps ?? session.fps,
        renderedFps,
        requestedFps: active.activeTarget.fps,
        // Host 큐 압력은 인코딩 대기열, 분할 인코딩 큐, 분할 캡처 큐 중
        // 가장 오래된 값으로 본다.
        queueAgeUs: hostQueuePressureUs(session),
        latencyBudgetUs: 100_000,
        // 실시간 active-burst 필드는 아직 존재하지 않는다. 누적 카운터
        // 델타는 관측 증거(recoveryObserved)로만 전달하고, 진행 중
        // 폭발(recoveryActive)로 거짓 표기해 측정을 계속 무효화하지
        // 않는다.
        recoveryActive: false,
        recoveryObserved: recovery > previousRecovery,
        floorCollapseDelta: Math.max(0, floorCollapse - previousFloorCollapse),
        rebindInFlight: adaptiveRebinds.current.has(active.session),
        thermalCapShortSide: thermalShortSideCap,
      });
      adaptiveStates.current.set(active.session, observed.state);
      if (observed.action.kind !== "keep") {
        void runAdaptiveRebind(active, observed.state, observed.action);
      }
    }
  }, [runAdaptiveRebind, statusView, streamsRef]);

  const [usbState, setUsbState] = useState<UsbAccessoryState>({
    attached: false,
    controlPort: 0,
  });

  useEffect(() => {
    let disposed = false;
    void getUsbState().then((state) => {
      if (!disposed) setUsbState(state);
    });
    const subscription = subscribeUsbState(setUsbState);
    return () => {
      disposed = true;
      subscription.remove();
    };
  }, []);

  useEffect(() => {
    const target = resolveTransport(usbState, "auto");
    const timer = setTimeout(() => {
      for (const active of streamsRef.current) {
        if (
          target === active.mediaTransport ||
          !shouldSwitchTransport(
            active.mediaTransport,
            target,
            active.encoderExperiment,
          )
        ) {
          continue;
        }
        if (!claimStreamRestore(recoveryInFlight, active.session)) {
          continue;
        }
        switchTransportRef.current({ active, trigger: "transportSwitch" });
      }
    }, 1_000);
    return () => clearTimeout(timer);
  }, [recoveryInFlight, usbState, streamsRef]);

  const addStream = useCallback((stream: ActiveStream) => {
    updateStreams((previous) => [...previous, stream]);
  }, [updateStreams]);
  const removeStream = useCallback((session: number) => {
    updateStreams((previous) => previous.filter((stream) => stream.session !== session));
  }, [updateStreams]);
  const updateLocalCursor = useCallback((localCursor: boolean) => {
    updateStreams((previous) => previous.map((stream) => ({ ...stream, localCursor })));
  }, [updateStreams]);
  const updateLocalAudio = useCallback((localAudio: boolean) => {
    updateStreams((previous) => previous.map((stream) => ({ ...stream, localAudio })));
  }, [updateStreams]);
  /** In-place state patch for one session (e.g. a user-driven resolution change). */
  const patchStream = useCallback((session: number, patch: (active: ActiveStream) => ActiveStream) => {
    updateStreams((previous) => previous.map((stream) => (stream.session === session ? patch(stream) : stream)));
  }, [updateStreams]);
  /**
   * Re-seed adaptive state after an explicit target change (manual resize or
   * restore). Called only on real changes — never per sample — so window
   * hysteresis is not silently reset while the user is not touching anything.
   */
  const syncAdaptiveTarget = useCallback(
    (session: number, sourceTarget: AdaptiveTarget, activeTarget: AdaptiveTarget) => {
      adaptiveStates.current.set(
        session,
        seedAdaptiveResolutionState(sourceTarget, activeTarget, { nowMs: Date.now() }),
      );
    },
    [],
  );
  const applyUdpStability = useCallback(
    async (udpStability: UdpStabilitySelection, scope?: {
      activeStreams: readonly ActiveStream[];
      isCurrent: () => boolean;
    }) => {
      const activeStreams = [...(scope?.activeStreams ?? streamsRef.current)];
      const reconnectAt = async (index: number): Promise<void> => {
        const active = activeStreams[index];
        if (!active) return;
        if (scope && !scope.isCurrent()) return;
        if (!streamsRef.current.some(current => sameStreamLifetime(current, active))) return reconnectAt(index + 1);
        const configured = { ...active, udpStability };
        if (!claimStreamRestore(recoveryInFlight, active.session)) {
          if (scope) throw new Error(currentTranslation().viewer.udpReconnecting);
          return reconnectAt(index + 1);
        }
        try {
          const ownsSelection = captureStreamSelection(host);
          const cleanupRequest = requestForCurrentSelection(host);
          const restarted = await restoreStream(configured);
          if (!ownsSelection() || (scope && !scope.isCurrent())) {
            endUnownedRestart(restarted.session, cleanupRequest);
            return;
          }
          applyRestartedStream(active, restarted, cleanupRequest);
          void queryClient.invalidateQueries({ queryKey: ["host-status", host] });
        } catch (cause) {
          if (!scope) setStreamError(interpolate(currentTranslation().viewer.errUdpApply, { detail: formatErrorMessage(cause) }));
          throw cause;
        } finally {
          releaseStreamRestore(recoveryInFlight, active.session);
        }
        return reconnectAt(index + 1);
      };
      await reconnectAt(0);
      if (!scope) setStreamError(null);
    },
    [applyRestartedStream, endUnownedRestart, host, queryClient, recoveryInFlight, restoreStream, streamsRef],
  );

  return {
    streamError: recoveryError ?? streamError,
    addStream,
    applyUdpStability,
    patchStream,
    removeStream,
    streams,
    syncAdaptiveTarget,
    updateLocalCursor,
    updateLocalAudio,
  };
}
