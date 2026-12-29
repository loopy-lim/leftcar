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
