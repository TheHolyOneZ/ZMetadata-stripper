import { useId, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, ReactNode } from "react";
import { motion } from "framer-motion";
import { Check, ChevronDown, Minus, Plus } from "lucide-react";

export function Switch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`relative inline-flex h-[18px] w-8 shrink-0 items-center rounded-full transition-[background-color,box-shadow] duration-(--dur-quick) ease-settle disabled:opacity-45 ${
        checked ? "bg-mark" : "bg-sunken shadow-[inset_0_0_0_1px_var(--line-3)]"
      }`}
    >
      <span
        className={`absolute top-[3px] left-[3px] size-3 rounded-full transition-[transform,background-color] duration-(--dur-quick) ease-settle ${
          checked ? "translate-x-[14px] bg-mark-ink" : "translate-x-0 bg-text-3"
        }`}
      />
    </button>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  full,
}: {
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (v: T) => void;
  label: string;
  full?: boolean;
}) {
  const id = useId();
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={`relative flex rounded-sm bg-sunken p-0.5 shadow-[inset_0_0_0_1px_var(--line-1)] ${full ? "w-full" : "w-fit"}`}
    >
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o.value)}
            className={`relative h-7 px-3 text-xs font-[550] rounded-[5px] transition-[color] duration-(--dur-quick) ${full ? "flex-1" : ""} ${
              on ? "text-text-1" : "text-text-3 hover:text-text-1"
            }`}
          >
            {on && (
              <motion.span
                layoutId={`seg-${id}`}
                transition={{ type: "spring", stiffness: 520, damping: 40 }}
                className="absolute inset-0 rounded-[5px] bg-raised shadow-control"
              />
            )}
            <span className="relative inline-flex items-center gap-1.5">{o.label}</span>
          </button>
        );
      })}
    </div>
  );
}

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  hint?: string;
}

export function Select<T extends string>({
  value,
  options,
  onChange,
  label,
  width = 220,
}: {
  value: T;
  options: SelectOption<T>[];
  onChange: (v: T) => void;
  label: string;
  width?: number;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [place, setPlace] = useState<CSSProperties>({});
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const listId = useId();
  const current = options.find((o) => o.value === value) ?? options[0];

  useLayoutEffect(() => {
    if (!open) return;
    setActive(Math.max(0, options.findIndex((o) => o.value === value)));
    const r = trigger.current?.getBoundingClientRect();
    if (r) {
      const right = window.innerWidth - r.right;
      const below = window.innerHeight - r.bottom;
      setPlace(
        below > 64 + options.length * 48
          ? { position: "fixed", top: r.bottom + 4, right, minWidth: r.width }
          : { position: "fixed", bottom: window.innerHeight - r.top + 4, right, minWidth: r.width },
      );
    }
    const onDown = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open, options, value]);

  const choose = (i: number) => {
    onChange(options[i].value);
    setOpen(false);
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) return setOpen(true);
      setActive((a) => (a + (e.key === "ArrowDown" ? 1 : -1) + options.length) % options.length);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (open) choose(active);
      else setOpen(true);
    } else if (e.key === "Escape" && open) {
      e.preventDefault();
      e.stopPropagation();
      setOpen(false);
    }
  };

  return (
    <div ref={root} className="relative" style={{ width }}>
      <button
        ref={trigger}
        type="button"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        data-open={open}
        onClick={() => setOpen((o) => !o)}
        onKeyDown={onKey}
        className="well flex h-8 w-full items-center justify-between gap-2 rounded-sm pl-3 pr-2 text-sm text-text-1"
      >
        <span className="truncate">{current.label}</span>
        <ChevronDown
          size={14}
          strokeWidth={1.75}
          className={`shrink-0 text-text-3 transition-transform duration-(--dur-quick) ease-settle ${open ? "rotate-180" : ""}`}
        />
      </button>
      {open && (
        <div
          id={listId}
          role="listbox"
          aria-label={label}
          style={place}
          className="z-50 rounded-md bg-raised py-1 shadow-pop"
        >
          {options.map((o, i) => {
            const selected = o.value === value;
            return (
              <div
                key={o.value}
                role="option"
                aria-selected={selected}
                onMouseEnter={() => setActive(i)}
                onMouseDown={(e) => {
                  e.preventDefault();
                  choose(i);
                }}
                className={`mx-1 flex items-start gap-2 rounded-sm px-2.5 py-1.5 ${i === active ? "bg-hover" : ""}`}
              >
                <span className="mt-0.5 w-3.5 shrink-0 text-mark-text">
                  {selected && <Check size={14} strokeWidth={2.25} />}
                </span>
                <span className="min-w-0">
                  <span className="block text-sm text-text-1">{o.label}</span>
                  {o.hint && <span className="block text-xs text-text-3">{o.hint}</span>}
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function Stepper({
  value,
  min,
  max,
  onChange,
  label,
}: {
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  label: string;
}) {
  const btn =
    "flex size-8 items-center justify-center text-text-3 hover:text-text-1 hover:bg-hover disabled:opacity-40 disabled:pointer-events-none transition-[background-color,color] duration-(--dur-quick)";
  return (
    <div role="group" aria-label={label} className="well flex h-8 items-center overflow-hidden rounded-sm">
      <button type="button" aria-label={`Fewer ${label.toLowerCase()}`} className={btn} disabled={value <= min} onClick={() => onChange(value - 1)}>
        <Minus size={14} strokeWidth={1.75} />
      </button>
      <span className="num w-8 text-center text-sm font-[550] text-text-1" aria-live="polite">
        {value}
      </span>
      <button type="button" aria-label={`More ${label.toLowerCase()}`} className={btn} disabled={value >= max} onClick={() => onChange(value + 1)}>
        <Plus size={14} strokeWidth={1.75} />
      </button>
    </div>
  );
}
