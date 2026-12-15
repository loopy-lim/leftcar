# Leftcar Desktop

Use NSH 0.9.0 and the repository Rust toolchain. From the repository root, run `bun run nsh:host:build` to build the UI, `leftcar-hostd` and `leftcar-cli`. Run `nsh run` in this directory for development. The dashboard can start the local daemon; set `LEFTCAR_HOSTD_BIN` if using a custom Cargo target directory.

The dashboard talks to `leftcar-hostd` over an authenticated loopback connection. The viewer uses `viewer-desktop` directly. Select **Viewer → Find nearby computers** or add a computer by address. Pair with the host, open a shared display and request control separately. Click the picture after approval to capture input. Escape releases local input capture; closing the window stops the stream.

Desktop playback uses NVDEC on supported Linux systems and otherwise loads OpenH264 at runtime. On macOS install `openh264` with Homebrew; Windows needs `openh264.dll` or `libopenh264.dll` in the application directory or library search path. On Linux install the distribution's OpenH264 runtime. The installers do not bundle this codec.

Run `nsh check`, `nsh build` and `nsh test` here. The headless window tests mock the native bridge. Verify playback, control approval and teardown on a separate real host before release.
