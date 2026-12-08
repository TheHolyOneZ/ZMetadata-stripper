import { create } from "zustand";
import type { MetadataCategory, QueueFile } from "../types";

export interface Batch {
  total: number;
  done: number;
  failed: number;
}

interface QueueStore {
  files: QueueFile[];
  activeFileId: string | null;
  isProcessing: boolean;
  batch: Batch | null;
  addFiles: (files: QueueFile[]) => QueueFile[];
  removeFile: (id: string) => { file: QueueFile; index: number } | null;
  restoreFile: (file: QueueFile, index: number) => void;
  clearQueue: () => QueueFile[];
  restoreAll: (files: QueueFile[]) => void;
  updateFile: (id: string, updates: Partial<QueueFile>) => void;
  setActiveFile: (id: string | null) => void;
  moveActive: (delta: number) => void;
  setProcessing: (v: boolean) => void;
  setBatch: (b: Batch | null) => void;
  setOverride: (fileId: string, cat: MetadataCategory, remove: boolean | undefined) => void;
}

export const useQueueStore = create<QueueStore>((set, get) => ({
  files: [],
  activeFileId: null,
  isProcessing: false,
  batch: null,

  addFiles: (incoming) => {
    const known = new Set(get().files.map((f) => f.path));
    const fresh = incoming.filter((f) => {
      if (known.has(f.path)) return false;
      known.add(f.path);
      return true;
    });
    if (fresh.length) set((s) => ({ files: [...s.files, ...fresh] }));
    return fresh;
  },

  removeFile: (id) => {
    const s = get();
    const index = s.files.findIndex((f) => f.id === id);
    if (index < 0) return null;
    const file = s.files[index];
    const rest = s.files.filter((f) => f.id !== id);
    const next = rest[Math.min(index, rest.length - 1)]?.id ?? null;
    set({ files: rest, activeFileId: s.activeFileId === id ? next : s.activeFileId });
    return { file, index };
  },

  restoreFile: (file, index) =>
    set((s) => {
      if (s.files.some((f) => f.path === file.path)) return s;
      const files = [...s.files];
      files.splice(Math.min(index, files.length), 0, file);
      return { files, activeFileId: file.id };
    }),

  clearQueue: () => {
    const removed = get().files;
    set({ files: [], activeFileId: null });
    return removed;
  },

  restoreAll: (files) =>
    set((s) => ({
      files: [...files.filter((f) => !s.files.some((e) => e.path === f.path)), ...s.files],
      activeFileId: s.activeFileId ?? files[0]?.id ?? null,
    })),

  updateFile: (id, updates) =>
    set((s) => ({ files: s.files.map((f) => (f.id === id ? { ...f, ...updates } : f)) })),

  setActiveFile: (id) => set({ activeFileId: id }),

  moveActive: (delta) => {
    const { files, activeFileId } = get();
    if (!files.length) return;
    const i = files.findIndex((f) => f.id === activeFileId);
    const next = i < 0 ? (delta > 0 ? 0 : files.length - 1) : Math.max(0, Math.min(files.length - 1, i + delta));
    set({ activeFileId: files[next].id });
  },

  setProcessing: (v) => set({ isProcessing: v }),

  setBatch: (b) => set({ batch: b }),

  setOverride: (fileId, cat, remove) =>
    set((s) => ({
      files: s.files.map((f) => {
        if (f.id !== fileId) return f;
        const overrides = { ...f.overrides };
        if (remove === undefined) delete overrides[cat];
        else overrides[cat] = remove;
        return { ...f, overrides };
      }),
    })),
}));
