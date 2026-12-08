import { useEffect } from "react";
import { MotionConfig } from "framer-motion";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Titlebar } from "./components/Titlebar";
import { Sidebar } from "./components/Sidebar";
import { QueuePane } from "./components/QueuePane";
import { Inspector } from "./components/Inspector";
import { StatusBar } from "./components/StatusBar";
import { CommandPalette } from "./components/CommandPalette";
import { Settings } from "./components/Settings";
import { About } from "./components/About";
import { ToastStack } from "./components/Toast";
import { ContextMenu } from "./components/ContextMenu";
import { DropOverlay } from "./components/DropOverlay";
import { applyTheme, useSettingsStore } from "./store/useSettingsStore";
import { usePresetStore } from "./store/usePresetStore";
import { useQueueStore } from "./store/useQueueStore";
import { useUiStore } from "./store/useUiStore";
import { pickFiles, pickFolder } from "./lib/files";
import { stripFiles } from "./lib/stripper";

type ResizeDir = "North" | "South" | "West" | "East" | "NorthWest" | "NorthEast" | "SouthWest" | "SouthEast";

const EDGES: { dir: ResizeDir; className: string }[] = [
  { dir: "North", className: "top-0 inset-x-3 h-1 cursor-n-resize" },
  { dir: "South", className: "bottom-0 inset-x-3 h-1 cursor-s-resize" },
  { dir: "West", className: "left-0 inset-y-3 w-1 cursor-w-resize" },
  { dir: "East", className: "right-0 inset-y-3 w-1 cursor-e-resize" },
  { dir: "NorthWest", className: "top-0 left-0 size-3 cursor-nw-resize" },
  { dir: "NorthEast", className: "top-0 right-0 size-3 cursor-ne-resize" },
  { dir: "SouthWest", className: "bottom-0 left-0 size-3 cursor-sw-resize" },
  { dir: "SouthEast", className: "bottom-0 right-0 size-3 cursor-se-resize" },
];

function typing(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
}

export default function App() {
  const theme = useSettingsStore((s) => s.theme);
  const presetId = useSettingsStore((s) => s.activePresetId);

  useEffect(() => applyTheme(theme), [theme]);

  useEffect(() => {
    usePresetStore.getState().load(presetId).catch(() => {});
  }, [presetId]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ui = useUiStore.getState();
      const mod = e.ctrlKey || e.metaKey;
      const modal = ui.settingsOpen || ui.aboutOpen;
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        if (!modal) ui.setPalette(!ui.paletteOpen);
        return;
      }
      if (ui.paletteOpen || modal) return;
      if (mod && e.key === "Enter") {
        e.preventDefault();
        stripFiles();
      } else if (mod && e.key === ",") {
        e.preventDefault();
        ui.setSettings(true);
      } else if (mod && e.key.toLowerCase() === "o" && !useQueueStore.getState().isProcessing) {
        e.preventDefault();
        if (e.shiftKey) pickFolder();
        else pickFiles();
      } else if (!mod && !typing(e) && (e.key === "ArrowDown" || e.key === "ArrowUp") && document.activeElement === document.body) {
        e.preventDefault();
        useQueueStore.getState().moveActive(e.key === "ArrowDown" ? 1 : -1);
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  return (
    <MotionConfig reducedMotion="user">
      <div className="relative flex h-screen flex-col overflow-hidden bg-ground">
        {EDGES.map(({ dir, className }) => (
          <div
            key={dir}
            className={`absolute z-[90] ${className}`}
            onMouseDown={(e) => {
              if (e.button === 0) getCurrentWindow().startResizeDragging(dir).catch(() => {});
            }}
          />
        ))}

        <Titlebar />
        <div className="flex min-h-0 flex-1">
          <Sidebar />
          <main className="flex min-w-0 flex-1 overflow-hidden rounded-tl-md shadow-[inset_1px_0_0_var(--line-1),inset_0_1px_0_var(--line-1)]">
            <QueuePane />
            <Inspector />
          </main>
        </div>
        <StatusBar />

        <CommandPalette />
        <Settings />
        <About />
        <ContextMenu />
        <ToastStack />
        <DropOverlay />
      </div>
    </MotionConfig>
  );
}
