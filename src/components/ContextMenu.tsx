import { useEffect, useRef } from "react";
import type { ReactNode } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Copy, Trash2, Zap } from "lucide-react";
import { useQueueStore } from "../store/useQueueStore";
import { useUiStore } from "../store/useUiStore";
import { removeWithUndo, stripFiles } from "../lib/stripper";
import { toast } from "../store/useToastStore";

export function ContextMenu() {
  const menu = useUiStore((s) => s.menu);
  const setMenu = useUiStore((s) => s.setMenu);
  const file = useQueueStore((s) => s.files.find((f) => f.id === menu?.fileId));
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof MouseEvent && ref.current?.contains(e.target as Node)) return;
      setMenu(null);
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setMenu(null);
    document.addEventListener("mousedown", close);
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    document.addEventListener("keydown", onKey);
    requestAnimationFrame(() => ref.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus());
    return () => {
      document.removeEventListener("mousedown", close);
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      document.removeEventListener("keydown", onKey);
    };
  }, [menu, setMenu]);

  const x = menu ? Math.min(menu.x, window.innerWidth - 232) : 0;
  const y = menu ? Math.min(menu.y, window.innerHeight - 140) : 0;
  const act = (fn: () => void) => () => {
    setMenu(null);
    fn();
  };

  return (
    <AnimatePresence>
      {menu && file && (
        <motion.div
          ref={ref}
          role="menu"
          aria-label={`Actions for ${file.name}`}
          initial={{ opacity: 0, scale: 0.98, y: -3 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, transition: { duration: 0.08 } }}
          transition={{ duration: 0.12, ease: [0.22, 1, 0.36, 1] }}
          style={{ left: x, top: y }}
          onKeyDown={(e) => {
            if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
            e.preventDefault();
            const items = [...(ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
            const i = items.indexOf(document.activeElement as HTMLButtonElement);
            items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
          }}
          className="fixed z-[60] w-[220px] origin-top-left rounded-md bg-raised py-1 shadow-pop"
        >
          <Item
            icon={<Zap size={14} strokeWidth={1.75} />}
            label="Strip this file"
            hint="Enter"
            disabled={isProcessing || file.status === "unsupported" || file.status === "processing"}
            onClick={act(() => stripFiles([file.id]))}
          />
          <Item
            icon={<Copy size={14} strokeWidth={1.75} />}
            label="Copy path"
            onClick={act(() => {
              navigator.clipboard
                .writeText(file.path)
                .then(() => toast({ tone: "done", title: "Path copied" }))
                .catch(() => toast({ tone: "error", title: "Could not copy the path" }));
            })}
          />
          <div className="mx-2 my-1 h-px bg-line-1" />
          <Item
            icon={<Trash2 size={14} strokeWidth={1.75} />}
            label="Remove from list"
            sub="The file stays on disk"
            hint="Del"
            danger
            disabled={isProcessing}
            onClick={act(() => removeWithUndo(file.id))}
          />
        </motion.div>
      )}
    </AnimatePresence>
  );
}

function Item({
  icon,
  label,
  sub,
  hint,
  danger,
  disabled,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  sub?: string;
  hint?: string;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      role="menuitem"
      disabled={disabled}
      onClick={onClick}
      className={`mx-1 flex w-[calc(100%-8px)] items-start gap-2.5 rounded-sm px-2.5 py-1.5 text-left text-sm transition-[background-color,color] duration-(--dur-instant) hover:bg-hover focus-visible:bg-hover focus-visible:outline-none disabled:opacity-45 ${
        danger ? "text-danger" : "text-text-1"
      }`}
    >
      <span className={`mt-[3px] shrink-0 ${danger ? "" : "text-text-3"}`}>{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="block">{label}</span>
        {sub && <span className="block text-xs text-text-3">{sub}</span>}
      </span>
      {hint && <span className="kbd mt-0.5">{hint}</span>}
    </button>
  );
}
