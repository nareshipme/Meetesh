import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { FeaturesProvider } from "./hooks/useFeatures";
import "./styles.css";

async function boot() {
  // Dev-only: run the UI in a plain browser against a fake backend (see src/devMock.ts).
  const params = new URLSearchParams(window.location.search);
  if (import.meta.env.DEV && params.has("mock")) {
    (await import("./devMock")).installMock(params.get("mock") ?? "");
  }
  // The floating live transcript is a second window of the same app: it shows only the widget.
  let widget = params.has("widget");
  if (!widget && !params.has("mock")) {
    try {
      widget = (await import("@tauri-apps/api/webviewWindow")).getCurrentWebviewWindow().label === "widget";
    } catch {
      /* not inside the desktop app */
    }
  }
  const WidgetView = widget ? (await import("./components/WidgetView")).default : null;
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      {WidgetView ? (
        <WidgetView />
      ) : (
        <FeaturesProvider>
          <App />
        </FeaturesProvider>
      )}
    </React.StrictMode>,
  );
}

boot();
