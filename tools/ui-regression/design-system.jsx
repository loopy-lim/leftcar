import React, { useState } from "react";
import { createRoot } from "react-dom/client";
import { colors } from "@leftcar/ui-tokens";
import { Action, Label, Surface } from "../../apps/viewer-expo/src/ui/primitives";

function Fixture() {
  const [busy, setBusy] = useState(false);
  window.designPalette = colors;
  window.designClicks = window.designClicks ?? 0;
  const act = () => { window.designClicks += 1; setBusy(true); };
  return <Surface variant="card">
    <Label nativeID="body">Body</Label>
    <Label nativeID="caption" variant="caption" tone="muted">Caption</Label>
    <Action label="Save" busy={busy} onPress={act} />
    <Action label="Tab" variant="secondary" accessibilityRole="tab" accessibilityState={{ selected: true }} onPress={() => {}} />
  </Surface>;
}
createRoot(document.getElementById("root")).render(<Fixture />);
