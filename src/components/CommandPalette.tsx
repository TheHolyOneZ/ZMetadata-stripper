import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Eraser, FolderPlus, Info, Moon, Plus, Search, Settings2, SlidersHorizontal, Sun, Zap } from "lucide-react";
import { useQueueStore } from "../store/useQueueStore";
import { PRESETS } from "../store/usePresetStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { useUiStore } from "../store/useUiStore";
import { pickFiles, pickFolder } from "../lib/files";
import { clearWithUndo, stripFiles, STRIPPABLE } from "../lib/stripper";
import { plural } from "../lib/format";

interface Command {
  id: string;
  group: string;
  label: string;
  hint?: string;
  icon: ReactNode;
  disabled?: boolean;
  run: () => void;
}

const icon = (I: typeof Plus) => <I size={15} strokeWidth={1.75} />;

export function CommandPalette() {
  const open = useUiStore((s) => s.paletteOpen);
  const setPalette = useUiStore((s) => s.setPalette);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const files = useQueueStore((s) => s.files);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const { activePresetId, setActivePreset, theme, setTheme } = useSettingsStore();
  const ready = files.filter((f) => STRIPPABLE.includes(f.status)).length;

  const commands: Command[] = useMemo(() => {
    const ui = useUiStore.getState();
    const dark = document.documentElement.getAttribute("data-theme") !== "light";
    return [
      { id: "strip", group: "Actions", label: ready ? `Strip ${plural(ready, "file")}` : "Strip files", hint: "Ctrl Enter", icon: icon(Zap), disabled: !ready || isProcessing, run: () => stripFiles() },
      { id: "add", group: "Actions", label: "Add files", hint: "Ctrl O", icon: icon(Plus), disabled: isProcessing, run: pickFiles },
      { id: "folder", group: "Actions", label: "Add folder", hint: "Ctrl Shift O", icon: icon(FolderPlus), disabled: isProcessing, run: pickFolder },
      { id: "clear", group: "Actions", label: "Clear the list", icon: icon(Eraser), disabled: !files.length || isProcessing, run: clearWithUndo },
      ...PRESETS.map((p) => ({
        id: `preset-${p.id}`,
        group: "Preset",
        label: p.label,
        hint: p.id === activePresetId ? "Current" : undefined,
        icon: icon(SlidersHorizontal),
        disabled: isProcessing,
        run: () => setActivePreset(p.id),
      })),
      { id: "settings", group: "App", label: "Open settings", hint: "Ctrl ,", icon: icon(Settings2), run: () => ui.setSettings(true) },
      {
        id: "theme",
        group: "App",
        label: dark ? "Switch to light theme" : "Switch to dark theme",
        hint: theme === "system" ? "Now following the system" : undefined,
        icon: icon(dark ? Sun : Moon),
        run: () => setTheme(dark ? "light" : "dark"),
      },
      { id: "about", group: "App", label: "About ZMetadata Stripper", icon: icon(Info), run: () => ui.setAbout(true) },
    ];
  }, [ready, isProcessing, files.length, activePresetId, setActivePreset, theme, setTheme]);

  const q = query.trim().toLowerCase();
  const filtered = commands.filter((c) => !q || c.label.toLowerCase().includes(q) || c.group.toLowerCase().includes(q));
  const runnable = filtered.filter((c) => !c.disabled);

  useEffect(() => {
    if (open) {
      setQuery("");
      setActive(0);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  useEffect(() => setActive(0), [query]);

  const run = (c: Command | undefined) => {
    if (!c || c.disabled) return;
    setPalette(false);
    c.run();
  };

  const groups = [...new Set(filtered.map((c) => c.group))];

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className="fixed inset-0 z-[75] flex items-start justify-center bg-scrim pt-[14vh]"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.12 }}
          onMouseDown={() => setPalette(false)}
        >
          <motion.div
            role="dialog"
            aria-label="Command palette"
            initial={{ opacity: 0, y: -6, scale: 0.985 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -4, scale: 0.99 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            onMouseDown={(e) => e.stopPropagation()}
            className="w-[min(560px,calc(100vw-48px))] overflow-hidden rounded-md bg-raised shadow-dialog"
          >
            <div className="flex h-11 items-center gap-2.5 border-b border-line-1 px-3.5">
              <Search size={16} strokeWidth={1.75} className="text-text-3" />
              <input
                ref={inputRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setActive((a) => Math.min(runnable.length - 1, a + 1));
                  } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setActive((a) => Math.max(0, a - 1));
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    run(runnable[active]);
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    setPalette(false);
                  }
                }}
                placeholder="Type a command, like strip or preset"
                aria-label="Search commands"
                className="selectable h-full flex-1 bg-transparent text-sm text-text-1 outline-none placeholder:text-text-4"
              />
              <span className="kbd">Esc</span>
            </div>
            <div className="max-h-[min(380px,60vh)] overflow-y-auto p-1.5" role="listbox" aria-label="Commands">
              {filtered.length === 0 && <p className="px-3 py-6 text-center text-sm text-text-3">No command matches "{query}".</p>}
              {groups.map((g) => (
                <div key={g} className="pb-1">
                  <div className="px-2.5 pt-1.5 pb-1 text-xs font-[550] text-text-3">{g}</div>
                  {filtered
                    .filter((c) => c.group === g)
                    .map((c) => {
                      const idx = runnable.indexOf(c);
                      const on = idx === active && !c.disabled;
                      return (
                        <div
                          key={c.id}
                          role="option"
                          aria-selected={on}
                          aria-disabled={c.disabled}
                          onMouseMove={() => idx >= 0 && setActive(idx)}
                          onClick={() => run(c)}
                          className={`flex min-h-8 items-center gap-2.5 rounded-sm px-2.5 text-sm ${
                            c.disabled ? "text-text-4" : on ? "bg-hover text-text-1" : "text-text-2"
                          }`}
                        >
                          <span className={c.disabled ? "text-text-4" : "text-text-3"}>{c.icon}</span>
                          <span className="flex-1 truncate">{c.label}</span>
                          {c.hint && (c.hint.startsWith("Ctrl") ? <span className="kbd">{c.hint}</span> : <span className="text-xs text-text-3">{c.hint}</span>)}
                        </div>
                      );
                    })}
                </div>
              ))}
            </div>
            <div className="flex items-center gap-3 border-t border-line-1 px-3.5 py-2 text-xs text-text-3">
              <span className="flex items-center gap-1">
                <span className="kbd">↑</span>
                <span className="kbd">↓</span> to move
              </span>
              <span className="flex items-center gap-1">
                <span className="kbd">Enter</span> to run
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
