import { Text } from "./ui/primitives";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  getTranslation,
  interpolate,
  type SupportedLanguage,
} from "@leftcar/ui-tokens";
import { isTerminalSession } from "./streamTermination";
import type { SessionRow } from "./sessionTypes";

function indicatorLanguage(): SupportedLanguage {
  const saved = localStorage.getItem("leftcar_lang");
  if (saved === "en") return "en";
  return "ko";
}

export default function Indicator() {
  const [connectedCount, setConnectedCount] = useState(0);
  const [language, setLanguage] = useState<SupportedLanguage>(indicatorLanguage);
  const t = getTranslation(language);

  useEffect(() => {
    const indicatorWindow = getCurrentWindow();
    let cancelled = false;
    let polling = false;
    const refresh = async () => {
      if (cancelled || polling) return;
      polling = true;
      setLanguage(indicatorLanguage());
      try {
        // 배지 스위치가 꺼져 있으면 세션 수와 무관하게 숨긴다 — 개인 기기
        // 조합의 기본값이며, 설정은 settings.json에 영속된다.
        const badgeEnabled = await invoke<boolean>("get_streaming_badge");
        if (cancelled) return;
        if (!badgeEnabled) {
          setConnectedCount(0);
          await indicatorWindow.hide();
          return;
        }
        const status = await invoke<{ sessions: SessionRow[] }>("get_status");
        if (cancelled) return;
        const active = (status.sessions ?? []).filter(
          (session) => !isTerminalSession(session),
        );
        setConnectedCount(active.length);
        if (active.length > 0) {
          await indicatorWindow.show();
        } else {
          await indicatorWindow.hide();
        }
      } catch {
        // 다음 폴링에서 다시 시도한다 — 배지 실패가 스트림을 죽이지 않는다.
      } finally {
        polling = false;
      }
    };
    void refresh();
    const timer = setInterval(() => void refresh(), 2_000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, []);

  if (connectedCount === 0) {
    // 숨김 상태(창 자체가 hide)지만 캡처에 찌꺼기가 남지 않도록 아무것도
    // 렌더링하지 않는다.
    return null;
  }

  return (
    <div className="flex h-dvh w-full select-none items-center gap-2 overflow-hidden rounded-md bg-curtain px-3 text-curtain-ink">
      <span
        aria-hidden="true"
        className="h-2 w-2 shrink-0 rounded-full bg-live"
      />
      <Text
        variant="caption"
        className="whitespace-nowrap font-semibold text-curtain-ink"
      >
        {interpolate(t.host.indicatorStreaming, { count: connectedCount })}
      </Text>
    </div>
  );
}
