import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/schibsted-grotesk/wght.css";
import "@fontsource/ibm-plex-mono/400.css";
import "@fontsource/ibm-plex-mono/500.css";
import "./index.css";
import { applyTheme, storedTheme } from "./store/useSettingsStore";

applyTheme(storedTheme());

async function boot() {
  let mocked = false;
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installMock } = await import("./dev/mock");
    installMock();
    mocked = true;
  }
  const { default: App } = await import("./App");
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
  if (mocked && new URLSearchParams(location.search).has("demo")) {
    const { loadDemo } = await import("./dev/mock");
    loadDemo();
  }
}

boot();
