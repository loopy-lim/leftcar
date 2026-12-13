# Leftcar NSH Migration Guide

Leftcar's UI apps are being migrated to **Native Shell (NSH)** using **TSX UI + Rust `nshm` extensions**, built side-by-side alongside the existing Tauri (`apps/host-desktop`) and Expo/React Native (`apps/viewer-expo`) apps so existing releases and tests remain untouched during transition.

## Architecture

| Existing App | Parallel NSH App | Rust Extension (`ext/`) | Native Runtime Boundary |
| --- | --- | --- | --- |
| `apps/host-desktop` (Tauri 2 + React + Vite) | `apps/host-nsh` | `ext/leftcar-host-native` | Talks to `leftcar-hostd` over the authenticated loopback panel protocol (TCP `127.0.0.1` + 0600 token file) and reuses `crates/viewer-app-core` for the built-in desktop viewer. |
| `apps/viewer-expo` (Expo + React Native + UniKit JSI) | `apps/viewer-nsh` | `ext/leftcar-viewer-native` | Directly links `crates/viewer-app-core` for ChaCha20-Poly1305 control, QR/6-digit pairing, and credentials, and links `native/android-viewer` (`AMediaCodec` hardware decoder + encrypted UDP + native `TextureView` pointer/keyboard/IME input) for standalone Android APKs (`nsh package --target android`) alongside optional `NshViewerBridge.kt` embedding. |

## Shared Design System & Localization

- Both `apps/host-nsh/theme.json` and `apps/viewer-nsh/theme.json` mirror the monochrome Zinc light/dark palette and radius rules in [DESIGN.md](../DESIGN.md).
- Both apps import the unified Korean/English copy directly from [packages/ui-tokens/src/i18n.ts](../packages/ui-tokens/src/i18n.ts) with zero duplicated translation tables.
- All UI controls live in each app's `src/ui/` layer wrapping `nsh/base` (`Button`, `Switch`, `Input`, `OtpInput`, `Dialog`, `AlertDialog`, `Sheet`, `NavStack`, `NavPage`), with vector icons and aspect-correct display miniatures drawn on NSH `Canvas`.

## Development & Verification Commands

```sh
# Desktop Host + Built-in Viewer (NSH)
cd apps/host-nsh
nsh check
nsh build
nsh test
nsh run          # Requires `leftcar-hostd` running (or click "Start leftcar-hostd" in the error banner)

# Mobile Viewer (NSH)
cd apps/viewer-nsh
nsh check
nsh build
nsh test
nsh run --target android
```

Or from the repository root:

```sh
bun run nsh:host:check
bun run nsh:host:build
bun run nsh:host:test
bun run nsh:viewer:check
bun run nsh:viewer:build
bun run nsh:viewer:test
```

## Cutover Checklist

1. **Desktop (`apps/host-nsh` -> replaces Tauri webview in `apps/host-desktop`)**:
   - Build `leftcar-hostd` (`cargo build --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-hostd --release`) and place it beside the packaged `apps/host-nsh` binary (`nsh package --target linux|macos|windows`).
   - Run live host acceptance checks: pairing QR + 6-digit approval, per-source grants, active stream controls, stop sharing confirmation, tray hide/restore, and built-in viewer catalog.
   - Once accepted across macOS, Linux, and Windows, retire the Tauri/React frontend in `apps/host-desktop/src` while retaining `leftcar-hostd` and `leftcar-cli`.
2. **Android Viewer (`apps/viewer-nsh` -> replaces Expo/RN UI in `apps/viewer-expo`)**:
   - Build the NSH release bundle (`nsh build apps/viewer-nsh --release --out <android-app>/src/main/assets/nsh`) and add `nsh.aar` to the Android project.
   - Wire `NshViewerBridge.attach(activity, nshView, services)` from [NshViewerBridge.kt](../apps/viewer-nsh/android-bridge/NshViewerBridge.kt) to `StreamActivity`, `NsdModule`, `UsbAccessory`, `KmRuntime`, `DiagnosticsRuntime`, and CameraX QR scanning.
   - Verify end-to-end streaming, USB AOAP, multi-display `StreamActivity` launch, input requests, and KM sharing on physical Android hardware before removing `apps/viewer-expo` and `@unikit-bridge/react-native`.
