import { create } from "zustand";

export interface ContextMenuState {
  x: number;
  y: number;
  fileId: string;
}

interface UiStore {
  paletteOpen: boolean;
  settingsOpen: boolean;
  aboutOpen: boolean;
  menu: ContextMenuState | null;
  dragging: boolean;
  setPalette: (v: boolean) => void;
  setSettings: (v: boolean) => void;
  setAbout: (v: boolean) => void;
  setMenu: (m: ContextMenuState | null) => void;
  setDragging: (v: boolean) => void;
}

export const useUiStore = create<UiStore>((set) => ({
  paletteOpen: false,
  settingsOpen: false,
  aboutOpen: false,
  menu: null,
  dragging: false,
  setPalette: (paletteOpen) => set({ paletteOpen }),
  setSettings: (settingsOpen) => set({ settingsOpen }),
  setAbout: (aboutOpen) => set({ aboutOpen }),
  setMenu: (menu) => set({ menu }),
  setDragging: (dragging) => set({ dragging }),
}));
