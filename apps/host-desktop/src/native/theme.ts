import { colors, hitTargets, radii, type ThemeMode } from "@leftcar/ui-tokens";

export interface DesktopPalette {
  mode: ThemeMode;
  canvas: string;
  surface: string;
  subtle: string;
  hover: string;
  border: string;
  line: string;
  text: string;
  muted: string;
  primary: string;
  primaryForeground: string;
  live: string;
  liveSubtle: string;
  liveBorder: string;
  warning: string;
  warningSubtle: string;
  danger: string;
  dangerSubtle: string;
}

export function desktopPalette(mode: ThemeMode): DesktopPalette {
  const token = colors[mode];
  if (mode === "dark") {
    return {
      mode,
      canvas: "#101012",
      surface: "#19191C",
      subtle: token.bgSubtle,
      hover: token.bgHover,
      border: token.borderCard,
      line: token.borderSubtle,
      text: "#F4F4F5",
      muted: token.textSecondary,
      primary: "#6468D8",
      primaryForeground: "#FFFFFF",
      live: token.statusLive,
      liveSubtle: token.statusLiveSubtle,
      liveBorder: token.statusLiveBorder,
      warning: token.statusWarning,
      warningSubtle: token.statusWarningSubtle,
      danger: "#FBA2A7",
      dangerSubtle: token.statusDangerSubtle,
    };
  }
  return {
    mode,
    canvas: "#FAFAFB",
    surface: "#FFFFFF",
    subtle: token.bgSubtle,
    hover: token.bgHover,
    border: token.borderCard,
    line: token.borderSubtle,
    text: "#18181B",
    muted: token.textSecondary,
    primary: "#565AC9",
    primaryForeground: "#FFFFFF",
    live: token.statusLive,
    liveSubtle: token.statusLiveSubtle,
    liveBorder: token.statusLiveBorder,
    warning: token.statusWarning,
    warningSubtle: token.statusWarningSubtle,
    danger: "#B91C2E",
    dangerSubtle: token.statusDangerSubtle,
  };
}

export const desktopMetrics = {
  controlRadius: 7,
  cardRadius: radii.lg,
  buttonMinHeight: hitTargets.desktopMin,
  compactMinHeight: 36,
  sidebarWidth: 236,
  wideBreakpoint: 800,
} as const;
