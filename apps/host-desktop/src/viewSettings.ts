import { invoke } from "@tauri-apps/api/core";
import { createToggleGate } from "./toggleGate";

export type ViewScale = "fit" | "native";
interface ViewSettings {
  diagnosticsDefault: boolean;
  scale: ViewScale;
}

type Action = { type: "load" } | { type: "save"; patch: Partial<ViewSettings> } | { type: "sync" };
interface State {
  settings: ViewSettings | null;
  pending: boolean;
  failure: { action: Action; detail: string } | null;
}

export function createViewSettingsStore() {
  let state: State = { settings: null, pending: false, failure: null };
  const listeners = new Set<() => void>();
  const gate = createToggleGate();
  const publish = (next: State) => {
    state = next;
    for (const listener of listeners) listener();
  };
  const run = async (action: Action) => {
    if (state.pending || (!state.settings && action.type !== "load")) return;
    const seq = gate.issue();
    let confirmed = state.settings;
    const optimistic = action.type === "save" && confirmed ? { ...confirmed, ...action.patch } : confirmed;
    publish({ settings: optimistic, pending: true, failure: null });
    let step = action;
    try {
      if (action.type === "load") {
        confirmed = await invoke<ViewSettings>("get_view_settings");
      } else {
        if (action.type === "save") {
          confirmed = await invoke<ViewSettings>("set_view_settings", action.patch);
          step = { type: "sync" };
        }
        await invoke("viewer_settings_changed");
      }
      if (gate.isCurrent(seq)) publish({ settings: confirmed, pending: false, failure: null });
    } catch (cause) {
      if (gate.isCurrent(seq)) publish({ settings: confirmed, pending: false, failure: { action: step, detail: String(cause) } });
    }
  };
  return {
    snapshot: () => state,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => { listeners.delete(listener); };
    },
    load: () => run({ type: "load" }),
    toggleDiagnostics: () => run({ type: "save", patch: { diagnosticsDefault: !state.settings?.diagnosticsDefault } }),
    selectScale: (scale: ViewScale) => state.settings?.scale !== scale && run({ type: "save", patch: { scale } }),
    retry: () => state.failure && run(state.failure.action),
  };
}
