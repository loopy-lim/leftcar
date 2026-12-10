# Repository agent rules

## Leftcar UI: three non-negotiables

1. **Discover the next action without instructions.** A first-time viewer must be able to add a computer, open a display, and request control without knowing an address, gesture, or protocol. Put an icon and a short, localized verb on unfamiliar actions; familiar icon-only controls still need accessible names and keyboard focus. Keep recovery next to the failure.
2. **Give the remote picture priority.** The viewer must not cover a healthy stream at rest with status, diagnostics, or tips. Put controls outside the picture where possible; keep requests and recovery discoverable without a hidden gesture. On the host, preserve explicit approval, a visible sharing state, and a way to stop sharing; cleaning up the viewer must not hide those from the host operator.
3. **Match the layout to the task and the window.** Keep one clear primary action at a time. Show the computer, display, or current decision before addresses and tuning details. Use compact rows or separate working areas on tablets and desktops instead of stretching phone cards. Verify rendered first-run, connected, and recovery states at narrow and wide sizes; passing lint is not visual approval.

## React quality gate

- After changing React, React Native, JSX/TSX, styles, or component behavior, run `npx -y react-doctor@latest . --verbose` from the repository root.
- Completion requires a React Doctor score of `100 / 100`. Fix every reported issue in source; do not hide findings with ignore rules, score overrides, or generated-file edits.
- Re-run the repository typecheck and relevant tests after React Doctor fixes. If the tool itself cannot run, report that as an unverified blocker instead of claiming the gate passed.

## Linux host probes

- Hyprland, weston, and NVENC/NVDEC probes share the NVIDIA kernel driver with the live desktop. On 2026-12-06 two concurrent probes plus a Docker build preceded a hard freeze of the whole machine.
- Run one probe at a time through `tools/linux-workspace.sh`, which holds the machine-wide `leftcar-workspace-$UID.lock`; never start one while a Docker or cargo build is running.
- Launch a nested compositor only through that script or the same bwrap sandbox with a single `/dev/dri/renderD…` node, never on the live session's `WAYLAND_DISPLAY`.
