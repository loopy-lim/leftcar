import { Globe, HelpCircle, Laptop, Moon, QrCode, Settings, Sun } from "lucide-react";
import {
  cn,
  interpolate,
  type SupportedLanguage,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import { Button, Text } from "../ui/primitives";
export type ThemeMode = "system" | "light" | "dark";
export interface DashboardHeaderProps {
  isStreaming: boolean;
  sessionCount: number;
  viewerConnected: boolean | null;
  themeMode: ThemeMode;
  themeLabel: string;
  language: SupportedLanguage;
  t: TranslationSchema;
  onHelp: () => void;
  onTheme: () => void;
  onToggleLanguage: () => void;
  onOpenSettings: () => void;
  onOpenPairing: () => void;
}

/** main.tsx marks the document before the first paint when the window controls sit over this header. */
function titleBarMerged() {
  return typeof document !== "undefined" && document.documentElement?.dataset.platform === "macos";
}

/** Horizontal room for the macOS window controls placed at x=16 (tauri.macos.conf.json). */
const WINDOW_CONTROLS_INSET = 78;

export function DashboardHeader({
  isStreaming,
  sessionCount,
  viewerConnected,
  themeMode,
  themeLabel,
  language,
  t,
  onHelp,
  onTheme,
  onToggleLanguage,
  onOpenSettings,
  onOpenPairing,
}: DashboardHeaderProps) {
  const ThemeIcon = { light: Sun, dark: Moon, system: Laptop }[themeMode];
  const statusText = isStreaming
    ? interpolate(t.host.statusStreaming, { count: sessionCount })
    : viewerConnected === null
      ? t.host.statusChecking
      : viewerConnected ? t.host.statusViewerConnected : t.host.statusIdle;
  return (
    // On macOS this row is the title bar: the window is dragged from its empty
    // space, so it must stay free of text or controls there.
    <header
      data-tauri-drag-region={titleBarMerged() || undefined}
      className={cn(
        "shrink-0",
        titleBarMerged() && "border-b border-line bg-surface",
      )}
    >
      <div
        data-tauri-drag-region={titleBarMerged() || undefined}
        className="dashboard-rail flex flex-wrap items-center justify-between gap-x-3 py-0"
        style={titleBarMerged() ? { paddingLeft: WINDOW_CONTROLS_INSET } : undefined}
      >
        <div
          role="status"
          className={cn(
            "flex min-w-0 shrink-0 items-center gap-1.5 whitespace-nowrap",
            // On macOS this is the window-controls row even when the icon
            // buttons wrap below in a narrow window.
            titleBarMerged() ? "min-h-[52px]" : "min-h-11",
          )}
        >
          <span
            aria-hidden="true"
            className={cn(
              "h-2 w-2 shrink-0 rounded-full",
              isStreaming || viewerConnected ? "bg-live" : "bg-strong",
            )}
          />
          <Text variant="caption" tone="muted">
            {statusText}
          </Text>
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1">
          <Button
            variant="ghost"
            onClick={onOpenPairing}
            title={`${t.host.btnManageDevices} (${t.host.shortcutPair})`}
            aria-label={t.host.btnManageDevices}
          >
            <QrCode size={16} />
            <Text variant="caption" className="hidden font-semibold min-[650px]:inline">
              {t.host.btnManageDevices}
            </Text>
          </Button>
          <Button
            variant="ghost"
            onClick={onToggleLanguage}
            title={t.common.toggleLanguage}
            aria-label={t.common.toggleLanguage}
          >
            <Globe size={16} />
            <Text variant="caption" className="hidden font-semibold min-[540px]:inline">
              {language === "ko" ? "EN" : "한국어"}
            </Text>
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onTheme}
            title={`${t.common.theme}: ${themeLabel}`}
            aria-label={`${t.common.theme}: ${themeLabel}`}
          >
            <ThemeIcon size={16} />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onHelp}
            title={`${t.host.btnHelp} (${t.host.shortcutHelp})`}
            aria-label={t.host.btnHelp}
          >
            <HelpCircle size={16} />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onOpenSettings}
            title={`${t.host.settingsTitle} (${t.host.shortcutSettings})`}
            aria-label={t.host.settingsTitle}
          >
            <Settings size={16} />
          </Button>
        </div>
      </div>
    </header>
  );
}
export default DashboardHeader;
