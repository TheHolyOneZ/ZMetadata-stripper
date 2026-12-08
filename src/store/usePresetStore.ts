import { create } from "zustand";
import { getStripOptions } from "../lib/tauri";
import type { Preset, StripOptions } from "../types";

export const PRESETS: Preset[] = [
  {
    id: "max_privacy",
    label: "Max privacy",
    description: "Removes everything it can find. Only the photo orientation stays.",
  },
  {
    id: "keep_quality",
    label: "Keep quality",
    description: "Removes location and author. Keeps camera settings, dates and colour profile.",
  },
  {
    id: "social_media",
    label: "Social media",
    description: "Removes location, author and dates. Keeps camera settings and colour profile.",
  },
  {
    id: "documents_only",
    label: "Documents",
    description: "Removes author, dates and software names. Leaves camera data in photos.",
  },
];

interface PresetStore {
  options: Record<string, StripOptions>;
  load: (id: string) => Promise<StripOptions>;
}

export const usePresetStore = create<PresetStore>((set, get) => ({
  options: {},
  load: async (id) => {
    const cached = get().options[id];
    if (cached) return cached;
    const opts = await getStripOptions(id);
    set((s) => ({ options: { ...s.options, [id]: opts } }));
    return opts;
  },
}));

export function presetLabel(id: string): string {
  return PRESETS.find((p) => p.id === id)?.label ?? "Max privacy";
}
