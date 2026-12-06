import { createRoot } from "react-dom/client";
import { Channel, invoke } from "@tauri-apps/api/core";
import { getTranslation, type SupportedLanguage } from "@leftcar/ui-tokens";
import { StreamView } from "./viewer/StreamView";
import { StreamWindow } from "./viewer/stream";
import { HubView } from "./viewer/HubView";
import { HubWindow } from "./viewer/hub";
import type { ViewerEvent, WindowState } from "./viewer/protocol";
import { Button } from "./ui/primitives";
import "./index.css";
import "./viewer/viewer.css";

function syncTheme() {
  const mode = localStorage.getItem("leftcar_theme");
  if (mode === "dark" || mode === "light") document.documentElement.dataset.theme = mode;
  else delete document.documentElement.dataset.theme;
}
syncTheme();
window.addEventListener("storage", (event) => {
  if (event.key === "leftcar_theme" || !event.key) syncTheme();
});

const params = new URLSearchParams(location.search);
const root = createRoot(document.getElementById("root")!);
const model = params.get("window") === "stream" ? new StreamWindow(invoke) : new HubWindow(invoke);
function render(language: SupportedLanguage) {
  document.documentElement.lang = language;
  const t = getTranslation(language);
  const title =
    model instanceof StreamWindow
      ? [model.snapshot().computer?.name, model.snapshot().display?.name].filter(Boolean).join(" · ")
      : "";
  document.title = `${title ? `${title} — ` : ""}Leftcar ${t.desktopViewer.viewer}`;
  root.render(
    model instanceof StreamWindow ? (
      <StreamView model={model} language={language} />
    ) : (
      <HubView model={model} language={language} />
    ),
  );
}
function receive(event: ViewerEvent) {
  if (event.kind === "settings" && (event.lang === "en" || event.lang === "ko")) render(event.lang);
  if (model instanceof StreamWindow) model.receive(event);
  else if (event.kind === "pair") model.pairResult(event);
}
async function start() {
  let queued: ViewerEvent[] | null = [];
  const onEvent = new Channel<ViewerEvent>((event) => (queued ? queued.push(event) : receive(event)));
  await invoke("viewer_subscribe", { onEvent });
  window.addEventListener(
    "pagehide",
    () => {
      if (model instanceof HubWindow) model.dispose();
      else model.deactivate();
      onEvent.onmessage = () => {};
    },
    { once: true },
  );
  if (model instanceof StreamWindow) await invoke("viewer_set_capture", { active: false });
  const snapshot = await invoke<WindowState>("viewer_window_state");
  if (model instanceof StreamWindow) model.initialize(snapshot);
  else void model.initialize(snapshot.maxFps);
  render(document.documentElement.lang === "en" ? "en" : "ko");
  for (const event of queued) receive(event);
  queued = null;
}
render(params.get("lang") === "en" ? "en" : "ko");
void start().catch((error) => {
  const t = getTranslation(document.documentElement.lang === "en" ? "en" : "ko");
  root.render(
    <main className="v-recovery">
      <div>
        <h1>{model instanceof StreamWindow ? t.desktopViewer.failed : t.host.desktopViewFailed}</h1>
        <p role="alert">{String(error)}</p>
        <div className="v-recovery-actions">
          <Button onClick={() => location.reload()}>→ {t.common.retry}</Button>
        </div>
      </div>
    </main>,
  );
});
