import { AnimatePresence, motion } from "framer-motion";
import { Check, CircleAlert, Info, TriangleAlert, X } from "lucide-react";
import { useToastStore } from "../store/useToastStore";
import type { ToastTone } from "../store/useToastStore";

const TONE: Record<ToastTone, { icon: React.ReactNode; className: string }> = {
  done: { icon: <Check size={15} strokeWidth={2} />, className: "text-ok" },
  error: { icon: <CircleAlert size={15} strokeWidth={1.75} />, className: "text-danger" },
  warn: { icon: <TriangleAlert size={15} strokeWidth={1.75} />, className: "text-warn" },
  info: { icon: <Info size={15} strokeWidth={1.75} />, className: "text-text-3" },
};

export function ToastStack() {
  const { toasts, dismiss } = useToastStore();

  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-[calc(var(--statusbar-h)+72px)] z-[70] flex flex-col items-center gap-2" aria-live="polite">
      <AnimatePresence initial={false}>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            layout
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 6, transition: { duration: 0.12 } }}
            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
            role={t.tone === "error" ? "alert" : "status"}
            className="pointer-events-auto flex w-[min(400px,calc(100vw-48px))] items-start gap-2.5 rounded-md bg-raised py-2.5 pr-2 pl-3 shadow-pop"
          >
            <span className={`mt-px shrink-0 ${TONE[t.tone].className}`}>{TONE[t.tone].icon}</span>
            <div className="min-w-0 flex-1">
              <p className="text-sm font-[600] text-text-1">{t.title}</p>
              {t.detail && <p className="mt-0.5 text-xs break-words text-text-3">{t.detail}</p>}
            </div>
            {t.action && (
              <button
                type="button"
                onClick={() => {
                  t.action?.run();
                  dismiss(t.id);
                }}
                className="h-7 shrink-0 rounded-sm px-2 text-xs font-[600] text-mark-text transition-[background-color] duration-(--dur-quick) hover:bg-hover"
              >
                {t.action.label}
              </button>
            )}
            <button
              type="button"
              aria-label="Dismiss"
              onClick={() => dismiss(t.id)}
              className="flex size-7 shrink-0 items-center justify-center rounded-sm text-text-3 transition-[background-color,color] duration-(--dur-quick) hover:bg-hover hover:text-text-1"
            >
              <X size={14} strokeWidth={1.75} />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
