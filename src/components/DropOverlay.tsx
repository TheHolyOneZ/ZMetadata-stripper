import { useEffect } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useUiStore } from "../store/useUiStore";
import { useQueueStore } from "../store/useQueueStore";
import { enqueuePaths } from "../lib/files";

export function DropOverlay() {
  const dragging = useUiStore((s) => s.dragging);
  const setDragging = useUiStore((s) => s.setDragging);

  useEffect(() => {
    let off: (() => void) | undefined;
    let cancelled = false;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") {
          if (!useQueueStore.getState().isProcessing) setDragging(true);
        } else if (p.type === "leave") {
          setDragging(false);
        } else if (p.type === "drop") {
          setDragging(false);
          if (!useQueueStore.getState().isProcessing && p.paths.length) enqueuePaths(p.paths);
        }
      })
      .then((fn) => {
        if (cancelled) fn();
        else off = fn;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      off?.();
    };
  }, [setDragging]);

  return (
    <AnimatePresence>
      {dragging && (
        <motion.div
          className="pointer-events-none fixed inset-0 z-[80] flex items-center justify-center bg-scrim"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.12 }}
        >
          <div className="absolute inset-3 rounded-lg border-2 border-dashed border-mark" />
          <motion.div
            initial={{ y: 6, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="rounded-md bg-raised px-5 py-3.5 text-center shadow-dialog"
          >
            <p className="text-md font-[620] text-text-1">Drop to add these files</p>
            <p className="mt-0.5 text-xs text-text-3">Folders are searched for files this app can clean.</p>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
