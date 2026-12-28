import { useCallback, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, MonitorUp, Square, X } from "lucide-react";
import {
  interpolate,
  type SupportedLanguage,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import type { HostSnapshotView } from "../hostState";
import type { TerminationNotice } from "../streamTermination";
import type { HostErrorView } from "../hooks/useHostStatus";
import { actionLabelVariants } from "@leftcar/ui-tokens";
import { Button, Notice, Text } from "../ui/primitives";

type SettingsPane = "screencapture" | "accessibility" | "remote_desktop";

/** Opens a System Settings pane and reports a failure next to the control that asked. */
export function useSettingsPane(t: TranslationSchema) {
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<SettingsPane | null>(null);
  const lastPane = useRef<SettingsPane>("screencapture");
  const open = useCallback(async (pane: SettingsPane) => {
    lastPane.current = pane;
    setOpening(pane);
    setError(null);
    try {
      await invoke("open_system_settings", { pane });
    } catch (cause) {
      setError(
        `${t.host.connectionCheckError} ${String(cause instanceof Error ? cause.message : cause)}`,
      );
    } finally {
      setOpening(null);
    }
  }, [t]);
  const retry = () => void open(lastPane.current);
  return { error, opening, open, retry };
}

export function TerminationBanner({
  notice,
  language,
  t,
  onDismiss,
  children,
}: {
  notice: TerminationNotice;
  language: SupportedLanguage;
  t: TranslationSchema;
  onDismiss: () => void;
  /** Recovery for the cause of the ending, kept beside the explanation. */
  children?: ReactNode;
}) {
  return (
    <Notice
      tone={notice.tone === "danger" ? "error" : "info"}
      aria-label={notice.title}
      className="flex items-start gap-3"
    >
      <span className="shrink-0 pt-1" aria-hidden="true">
        {notice.tone === "danger" ? (
          <AlertTriangle size={16} />
        ) : (
          <Square size={14} fill="currentColor" />
        )}
      </span>
      <div className="min-w-0 flex-1 space-y-2">
        <div className="space-y-1">
          <div className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <Text className="font-semibold">{notice.title}</Text>
            <time
              className="text-caption text-muted-foreground tabular-nums"
              dateTime={notice.observedAt.toISOString()}
            >
              {notice.observedAt.toLocaleTimeString(
                language === "ko" ? "ko-KR" : "en-US",
              )}
            </time>
          </div>
          <Text variant="caption" tone="muted" className="block break-words">
            {notice.sourceName} ·{" "}
            {interpolate(t.host.connectedDevice, { addr: notice.viewerAddr })}
          </Text>
          <p className="text-caption text-muted-foreground">{notice.detail}</p>
        </div>
        {children}
      </div>
      <Button
        variant="ghost"
        size="icon"
        className="-mt-2 -mr-2"
        onClick={onDismiss}
        aria-label={t.common.close}
      >
        <X size={16} />
      </Button>
    </Notice>
  );
}

export interface SystemAlertBannersProps {
  ready: boolean;
  error: HostErrorView | null;
  inputActionError: string | null;
  platform: HostSnapshotView["platform"];
  t: TranslationSchema;
  onRefresh: () => void;
}

interface SettingsLauncher {
  openingPane: SettingsPane | null;
  onOpenPane: (pane: SettingsPane) => void;
}
function HostStatusError({
  error,
  platform,
  t,
  onRefresh,
  openingPane,
  onOpenPane,
}: Pick<
  SystemAlertBannersProps,
  "error" | "platform" | "t" | "onRefresh"
> &
  SettingsLauncher) {
  if (!error) return null;
  // A status query that fails on a permission is exactly when the shortcut is
  // needed, so it must not depend on a successful status.
  const canOpenSettings = platform === "macos";
  return (
    <Notice
      tone="error"
      className="flex flex-wrap items-center justify-between gap-3"
    >
      <Text className="flex min-w-0 items-start gap-2">
        <AlertTriangle size={16} className="shrink-0" />
        {error.message}
      </Text>
      <div className="flex flex-wrap gap-2">
        {canOpenSettings && error.kind === "remote-desktop-permission" && (
          <Button
            variant="secondary"
            busy={openingPane === "remote_desktop"}
            onClick={() => onOpenPane("remote_desktop")}
          >
            {t.host.openRemoteDesktopSettings}
          </Button>
        )}
        {canOpenSettings && error.kind === "screen-permission" && (
          <Button
            variant="secondary"
            busy={openingPane === "screencapture"}
            onClick={() => onOpenPane("screencapture")}
          >
            {t.host.openScreenCaptureSettings}
          </Button>
        )}
        <Button variant="secondary" onClick={onRefresh}>
          {t.common.retry}
        </Button>
      </div>
    </Notice>
  );
}
export function SystemAlertBanners(props: SystemAlertBannersProps) {
  const settings = useSettingsPane(props.t);
  if (!props.ready && !props.error)
    return <Notice>{props.t.host.checkingHost}</Notice>;
  return (
    <>
      <HostStatusError
        {...props}
        openingPane={settings.opening}
        onOpenPane={(pane) => void settings.open(pane)}
      />
      {props.inputActionError && (
        <Notice
          tone="error"
          className="flex flex-wrap items-center justify-between gap-3"
        >
          <Text>{props.inputActionError}</Text>
          <Button variant="secondary" onClick={props.onRefresh}>
            {props.t.common.retry}
          </Button>
        </Notice>
      )}
      {settings.error && (
        <Notice
          tone="error"
          className="flex flex-wrap items-center justify-between gap-3"
        >
          <Text>{settings.error}</Text>
          <Button
            variant="secondary"
            busy={settings.opening !== null}
            onClick={settings.retry}
          >
            {props.t.common.retry}
          </Button>
        </Notice>
      )}
    </>
  );
}
export default SystemAlertBanners;
