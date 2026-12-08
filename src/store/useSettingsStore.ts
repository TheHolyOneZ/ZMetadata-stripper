import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { OutputMode, ThemeChoice } from "../types";

interface Settings {
  theme: ThemeChoice;
  activePresetId: string;
  outputMode: OutputMode;
  outputDir: string | null;
  concurrency: number;
  autoBackup: boolean;
  minimizeToTray: boolean;
}

interface SettingsStore extends Settings {
  setTheme: (t: ThemeChoice) => void;
  setActivePreset: (id: string) => void;
  setOutputMode: (m: OutputMode) => void;
  setOutputDir: (dir: string | null) => void;
  setConcurrency: (n: number) => void;
  setAutoBackup: (v: boolean) => void;
  setMinimizeToTray: (v: boolean) => void;
}

export const useSettingsStore = create<SettingsStore>()(
  persist(
    (set) => ({
      theme: "system",
      activePresetId: "max_privacy",
      outputMode: "Overwrite",
      outputDir: null,
      concurrency: 4,
      autoBackup: false,
      minimizeToTray: false,

      setTheme: (theme) => set({ theme }),
      setActivePreset: (activePresetId) => set({ activePresetId }),
      setOutputMode: (outputMode) => set({ outputMode }),
      setOutputDir: (outputDir) => set({ outputDir }),
      setConcurrency: (concurrency) => set({ concurrency: Math.max(1, Math.min(16, Math.round(concurrency))) }),
      setAutoBackup: (autoBackup) => set({ autoBackup }),
      setMinimizeToTray: (minimizeToTray) => set({ minimizeToTray }),
    }),
    {
      name: "zms-settings",
      partialize: (s) => ({
        theme: s.theme,
        activePresetId: s.activePresetId,
        outputMode: s.outputMode,
        outputDir: s.outputDir,
        concurrency: s.concurrency,
        autoBackup: s.autoBackup,
        minimizeToTray: s.minimizeToTray,
      }),
    },
  ),
);

export function storedTheme(): ThemeChoice {
  try {
    const raw = localStorage.getItem("zms-settings");
    const t = raw ? JSON.parse(raw)?.state?.theme : null;
    return t === "dark" || t === "light" || t === "system" ? t : "system";
  } catch {
    return "system";
  }
}

export function applyTheme(choice: ThemeChoice): () => void {
  const root = document.documentElement;
  if (choice !== "system") {
    root.setAttribute("data-theme", choice);
    return () => {};
  }
  const mq = window.matchMedia("(prefers-color-scheme: light)");
  const apply = () => root.setAttribute("data-theme", mq.matches ? "light" : "dark");
  apply();
  mq.addEventListener("change", apply);
  return () => mq.removeEventListener("change", apply);
}
