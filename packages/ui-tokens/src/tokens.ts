/**
 * Leftcar Design System - Ultra-Simple Dark & White Theme Tokens
 * Single source of truth shared across Desktop (Tauri) and Mobile (React Native / Expo).
 */

export const colors = {
  light: {
    curtain: "#000000",
    curtainInk: "#A1A1AA",
    qr: "#FFFFFF",
    scrim: "rgba(0, 0, 0, 0.48)",
    bgCanvas: "#FAFAFA",
    bgSurface: "#FFFFFF",
    bgSubtle: "#F4F4F5",
    bgHover: "#E4E4E7",
    bgActive: "#D4D4D8",

    borderSubtle: "#E4E4E7",
    borderCard: "#D4D4D8",
    borderStrong: "#A1A1AA",
    borderFocus: "#18181B",

    btnPrimaryBg: "#09090B",
    btnPrimaryText: "#FFFFFF",
    btnSecondaryBg: "#F4F4F5",
    btnSecondaryText: "#09090B",
    btnSecondaryBorder: "#E4E4E7",

    textPrimary: "#09090B",
    textSecondary: "#52525B",
    textMuted: "#62626C",
    textDim: "#62626C",

    brandPrimary: "#09090B",
    brandHover: "#27272A",
    brandSubtle: "#F4F4F5",

    statusLive: "#5055BE",
    statusLiveSubtle: "#F0F1FF",
    statusLiveBorder: "#DADBF8",
    statusWarning: "#D97706",
    statusWarningSubtle: "#FFFBEB",
    statusDanger: "#DC2626",
    statusDangerInk: "#FFFFFF",
    statusDangerSubtle: "#FEF2F2",

    statusDot: "#5055BE",
    chipBg: "#F4F4F5",
    chipBorder: "#E4E4E7",
    chipText: "#52525B",
  },
  dark: {
    curtain: "#000000",
    curtainInk: "#A1A1AA",
    qr: "#FFFFFF",
    scrim: "rgba(0, 0, 0, 0.48)",
    bgCanvas: "#09090B",
    bgSurface: "#18181B",
    bgSubtle: "#27272A",
    bgHover: "#3F3F46",
    bgActive: "#3F3F46",

    borderSubtle: "rgba(255, 255, 255, 0.08)",
    borderCard: "rgba(255, 255, 255, 0.14)",
    borderStrong: "rgba(255, 255, 255, 0.25)",
    borderFocus: "#FAFAFA",

    btnPrimaryBg: "#FAFAFA",
    btnPrimaryText: "#09090B",
    btnSecondaryBg: "#27272A",
    btnSecondaryText: "#FAFAFA",
    btnSecondaryBorder: "rgba(255, 255, 255, 0.14)",

    textPrimary: "#FAFAFA",
    textSecondary: "#A1A1AA",
    textMuted: "#A1A1AA",
    textDim: "#A1A1AA",

    brandPrimary: "#FAFAFA",
    brandHover: "#E4E4E7",
    brandSubtle: "#27272A",

    statusLive: "#B1B4FF",
    statusLiveSubtle: "rgba(144, 147, 255, 0.14)",
    statusLiveBorder: "rgba(144, 147, 255, 0.3)",
    statusWarning: "#F59E0B",
    statusWarningSubtle: "rgba(245, 158, 11, 0.14)",
    statusDanger: "#EF4444",
    statusDangerInk: "#FFFFFF",
    statusDangerSubtle: "rgba(239, 68, 68, 0.15)",

    statusDot: "#B1B4FF",
    chipBg: "#27272A",
    chipBorder: "rgba(255, 255, 255, 0.12)",
    chipText: "#A1A1AA",
  },
} as const;

export type ThemeMode = "light" | "dark";
export type ThemeTokens = { [K in keyof typeof colors.light]: string };

/**
 * Standardized Open UI Typography Hierarchy
 * Eliminates 10px / 11px micro-fonts for legible, accessible typography across platforms.
 */
export const typography = {
  fontSize: {
    xs: 12,
    sm: 13,
    base: 14,
    md: 15,
    lg: 16,
    xl: 18,
    xxl: 22,
  },
  lineHeight: {
    xs: 16,
    sm: 18,
    base: 20,
    md: 21,
    lg: 22,
    xl: 25,
    xxl: 28,
  },
  fontWeight: {
    normal: "400",
    medium: "500",
    semibold: "600",
    bold: "700",
    extrabold: "800",
  },
} as const;

/**
 * Standard 8pt-based Spacing Scale
 */
export const spacing = {
  px: 1,
  0.5: 2,
  1: 4,
  1.5: 6,
  2: 8,
  2.5: 10,
  3: 12,
  3.5: 14,
  4: 16,
  5: 20,
  6: 24,
  8: 32,
  10: 40,
  12: 48,
} as const;

/**
 * Standard Surface and Component Radii
 */
export const radii = {
  none: 0,
  sm: 6,
  md: 8,
  lg: 10,
  xl: 14,
  full: 9999,
} as const;

/**
 * Standardized Touch and Click Hit Targets
 */
export const hitTargets = {
  mobileMin: 48,
  /** Controls remain reachable on touch-enabled desktop displays. */
  desktopMin: 44,
} as const;
