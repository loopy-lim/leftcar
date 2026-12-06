import { invoke } from "@tauri-apps/api/core";
import { createToggleGate } from "./toggleGate";

export type ViewScale = "fit" | "native";
interface ViewSettings {
  diagnosticsDefault: boolean;
  scale: ViewScale;
}

type Action = { type: "load" } | { type: "save"; patch: Partial<ViewSettings> };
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
    try {
      confirmed = action.type === "load"
        ? await invoke<ViewSettings>("get_view_settings")
        : await invoke<ViewSettings>("set_view_settings", action.patch);
      if (gate.isCurrent(seq)) publish({ settings: confirmed, pending: false, failure: null });
    } catch (cause) {
      if (gate.isCurrent(seq)) publish({ settings: confirmed, pending: false, failure: { action, detail: String(cause) } });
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
