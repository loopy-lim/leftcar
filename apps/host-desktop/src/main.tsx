import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

// macOS draws the window controls over the app header (titleBarStyle: Overlay).
// The layout needs that fact before the first paint, ahead of the async host
// platform query, so it is read once from the webview itself.
if (
  "__TAURI_INTERNALS__" in window &&
  /Macintosh/.test(navigator.userAgent)
) {
  document.documentElement.dataset.platform = "macos";
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
