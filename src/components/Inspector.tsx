import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { motion, useReducedMotion } from "framer-motion";
import {
  CalendarClock,
  Camera,
  ChevronDown,
  CircleAlert,
  Cpu,
  Ellipsis,
  FileCode2,
  MapPin,
  Newspaper,
  ScanSearch,
  TriangleAlert,
  UserRound,
} from "lucide-react";
import { Button } from "../ui/Button";
import { Segmented, Switch } from "../ui/Controls";
import { useQueueStore } from "../store/useQueueStore";
import { usePresetStore } from "../store/usePresetStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { CATEGORY_ORDER, groupByCategory, removesCategory, removesField, withOverrides } from "../lib/options";
import { EXPOSURE_LABEL, exposure } from "../lib/sensitivityScore";
import type { Exposure } from "../lib/sensitivityScore";
import { fmtBytes, plural } from "../lib/format";
import { stripFiles } from "../lib/stripper";
import type { MetadataCategory, MetadataField, QueueFile, StripOptions } from "../types";

const CAT: Record<MetadataCategory, { label: string; icon: ReactNode }> = {
  Gps: { label: "Location", icon: <MapPin size={14} strokeWidth={1.75} /> },
  Author: { label: "Author and identity", icon: <UserRound size={14} strokeWidth={1.75} /> },
  Camera: { label: "Camera and device", icon: <Camera size={14} strokeWidth={1.75} /> },
  Timestamps: { label: "Dates and times", icon: <CalendarClock size={14} strokeWidth={1.75} /> },
  Software: { label: "Software", icon: <Cpu size={14} strokeWidth={1.75} /> },
  Iptc: { label: "IPTC and Photoshop", icon: <Newspaper size={14} strokeWidth={1.75} /> },
  Xmp: { label: "XMP", icon: <FileCode2 size={14} strokeWidth={1.75} /> },
  Other: { label: "Other", icon: <Ellipsis size={14} strokeWidth={1.75} /> },
};

const EXPOSURE_TONE: Record<Exposure, string> = {
  none: "text-text-3",
  low: "text-text-3",
  medium: "text-text-2",
  high: "text-warn",
  critical: "text-danger",
};

const DONE: QueueFile["status"][] = ["clean", "partial"];

const revealed = new Set<string>();

const ALL_OR_NOTHING = ["WAV", "SVG"];

export function Inspector() {
  const file = useQueueStore((s) => s.files.find((f) => f.id === s.activeFileId));
  const hasFiles = useQueueStore((s) => s.files.length > 0);
  const presetId = useSettingsStore((s) => s.activePresetId);
  const presetOpts = usePresetStore((s) => s.options[presetId]);
  const load = usePresetStore((s) => s.load);
  const [tab, setTab] = useState<"before" | "after">("before");
  const lastStatus = useRef<{ id?: string; status?: string }>({});

  useEffect(() => {
    load(presetId).catch(() => {});
  }, [presetId, load]);

  useEffect(() => {
    const prev = lastStatus.current;
    if (!file) return;
    if (prev.id !== file.id) setTab(DONE.includes(file.status) || file.status === "failed" ? "after" : "before");
    else if (prev.status === "processing" && file.status !== "processing") setTab("after");
    lastStatus.current = { id: file.id, status: file.status };
  }, [file?.id, file?.status, file]);

  if (!file) {
    return (
      <aside className="flex w-(--inspector-w) shrink-0 flex-col items-center justify-center border-l border-line-1 bg-paper px-10 text-center">
        <div className="flex size-11 items-center justify-center rounded-md bg-raised text-text-3 shadow-[inset_0_0_0_1px_var(--line-1)]">
          <ScanSearch size={20} strokeWidth={1.5} />
        </div>
        <p className="mt-3 text-md font-[620] text-text-1">Nothing selected</p>
        <p className="mt-1 max-w-[30ch] text-sm text-text-2">
          {hasFiles ? "Pick a file in the list to see what it carries. The arrow keys move through it." : "Add a file and it shows up here, field by field."}
        </p>
      </aside>
    );
  }

  const opts = presetOpts ? withOverrides(presetOpts, file.overrides) : null;
  const done = DONE.includes(file.status);
  const score = done ? (file.scoreAfter ?? 0) : file.sensitivityScore;
  const exp = exposure(score);

  return (
    <aside className="flex w-(--inspector-w) shrink-0 flex-col border-l border-line-1 bg-paper" aria-label="Inspector">
      <div className="shrink-0 px-5 pt-4 pb-3">
        <h2 className="line-clamp-2 text-md font-[620] break-words text-text-1 selectable" title={file.name}>
          {file.name}
        </h2>
        <div className="mt-1 flex items-center gap-2 text-xs text-text-3">
          <span className="mono rounded-xs bg-sunken px-1.5 py-px text-[11px] text-text-2 shadow-[inset_0_0_0_1px_var(--line-1)]">{file.format}</span>
          {file.size > 0 && <span className="num">{fmtBytes(file.size)}</span>}
          {file.status !== "pending" && file.status !== "inspecting" && file.status !== "unsupported" && (
            <span className={`truncate ${EXPOSURE_TONE[exp]}`}>{done ? (score > 0 ? `Still in file: ${EXPOSURE_LABEL[exp].toLowerCase()}` : "Nothing identifying left") : EXPOSURE_LABEL[exp]}</span>
          )}
        </div>
        <p className="mono mt-1.5 truncate text-[11px] text-text-3 selectable" title={file.path}>
          {file.path}
        </p>
        <div className="mt-3">
          <Segmented
            full
            label="Before or after stripping"
            value={tab}
            onChange={setTab}
            options={[
              { value: "before", label: <>Before <span className="num text-text-3">{file.metadataBefore.length}</span></> },
              { value: "after", label: <>After {done && <span className="num text-text-3">{file.metadataAfter.length}</span>}</> },
            ]}
          />
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto border-t border-line-1 px-3 pt-3 pb-6">
        {tab === "before" ? <BeforeView file={file} opts={opts} base={presetOpts ?? null} /> : <AfterView key={`${file.id}-${file.status}`} file={file} />}
      </div>
    </aside>
  );
}

function Note({ children, tone = "text-text-2" }: { children: ReactNode; tone?: string }) {
  return <p className={`px-2 py-6 text-center text-sm ${tone}`}>{children}</p>;
}

function BeforeView({ file, opts, base }: { file: QueueFile; opts: StripOptions | null; base: StripOptions | null }) {
  const setOverride = useQueueStore((s) => s.setOverride);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const [collapsed, setCollapsed] = useState<Set<MetadataCategory>>(new Set());
  const groups = useMemo(() => groupByCategory(file.metadataBefore), [file.metadataBefore]);

  if (file.status === "pending" || file.status === "inspecting") return <Note tone="text-text-3">Reading metadata</Note>;
  if (file.status === "unsupported") return <Note>This file type cannot be cleaned yet, so it is left alone.</Note>;
  if (file.metadataBefore.length === 0) {
    return <Note>{file.status === "failed" ? file.error ?? "This file could not be read." : "No metadata found. Stripping leaves it as it is."}</Note>;
  }

  const fixed = ALL_OR_NOTHING.includes(file.format);
  const gps = groups.Gps ?? [];
  const removingGps = fixed || !opts ? true : removesCategory(opts, "Gps");
  const locked = isProcessing || file.status === "processing";

  return (
    <div className="flex flex-col gap-3">
      {gps.length > 0 && <LocationBanner fields={gps} removing={removingGps} done={DONE.includes(file.status)} />}
      {CATEGORY_ORDER.filter((c) => groups[c]).map((cat) => {
        const fields = groups[cat]!;
        const removing = fixed || !opts ? true : removesCategory(opts, cat);
        const open = !collapsed.has(cat);
        return (
          <section key={cat}>
            <div className="flex h-8 items-center gap-1 rounded-sm pr-1 hover:bg-hover">
              <button
                type="button"
                aria-expanded={open}
                onClick={() =>
                  setCollapsed((p) => {
                    const n = new Set(p);
                    if (n.has(cat)) n.delete(cat);
                    else n.add(cat);
                    return n;
                  })
                }
                className="flex h-full min-w-0 flex-1 items-center gap-2 pl-2 text-left"
              >
                <ChevronDown
                  size={13}
                  strokeWidth={1.75}
                  className={`shrink-0 text-text-3 transition-transform duration-(--dur-quick) ease-settle ${open ? "" : "-rotate-90"}`}
                />
                <span className="shrink-0 text-text-3">{CAT[cat].icon}</span>
                <span className="truncate text-sm font-[600] text-text-1">{CAT[cat].label}</span>
                <span className="num text-xs text-text-3">{fields.length}</span>
              </button>
              {fixed ? (
                <span className="pr-1 text-xs text-text-3" title={`${file.format} files are cleaned as a whole, so groups cannot be kept.`}>
                  Always removed
                </span>
              ) : (
                <>
                  <span className={`text-xs ${removing ? "text-text-3" : "font-[550] text-text-1"}`}>{removing ? "Remove" : "Keep"}</span>
                  <Switch
                    label={`Remove ${CAT[cat].label.toLowerCase()}`}
                    checked={removing}
                    disabled={locked || !base}
                    onChange={(v) => {
                      if (!base) return;
                      setOverride(file.id, cat, v === removesCategory(base, cat) ? undefined : v);
                    }}
                  />
                </>
              )}
            </div>
            {open && (
              <ul className="mt-0.5 ml-[30px] border-l border-line-1">
                {fields.map((f, i) => (
                  <BeforeRow key={`${f.name}-${i}`} field={f} marked={fixed || !opts ? true : removesField(opts, f)} />
                ))}
              </ul>
            )}
          </section>
        );
      })}
    </div>
  );
}

function BeforeRow({ field, marked }: { field: MetadataField; marked: boolean }) {
  return (
    <li className="py-1.5 pl-3 pr-2">
      <div className="mono flex items-center gap-2 text-[11px] text-text-3">
        <span className="truncate">{field.name}</span>
        {!marked && <span className="font-sans text-[11px] font-[550] text-text-2">kept</span>}
      </div>
      <div className="mono mt-0.5 text-xs break-words text-text-1 selectable">
        <span className={marked ? "marked" : ""}>{field.value || "empty"}</span>
      </div>
    </li>
  );
}

function pickCoords(fields: MetadataField[]) {
  const preferred = fields.filter((f) => /latitude|longitude|iso6709|location|altitude/i.test(f.name) && !/ref$/i.test(f.name));
  return (preferred.length ? preferred : fields).slice(0, 3);
}

function LocationBanner({ fields, removing, done }: { fields: MetadataField[]; removing: boolean; done: boolean }) {
  return (
    <div className="rounded-sm bg-danger-soft px-3 py-2.5 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--danger)_22%,transparent)]">
      <div className="flex items-center gap-1.5 text-sm font-[620] text-danger">
        <MapPin size={14} strokeWidth={2} />
        Location found
      </div>
      <dl className="mt-1.5 flex flex-col gap-0.5">
        {pickCoords(fields).map((f, i) => (
          <div key={`${f.name}-${i}`} className="flex items-baseline justify-between gap-3">
            <dt className="mono shrink-0 text-[11px] text-text-3">{f.name}</dt>
            <dd className="mono text-right text-xs break-all text-text-1 selectable">{f.value}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-1.5 text-xs text-text-2">
        {done ? "This is what the file had before it was stripped." : removing ? "Removed when you strip this file." : "Kept, because Location is set to Keep."}
      </p>
    </div>
  );
}

function AfterView({ file }: { file: QueueFile }) {
  const reduce = useReducedMotion();
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const outputMode = useSettingsStore((s) => s.outputMode);
  const revealKey = `${file.id}:${file.outputPath}:${file.fieldsStripped.length}:${file.metadataAfter.length}`;
  const [animate] = useState(() => !reduce && DONE.includes(file.status) && !revealed.has(revealKey));
  useEffect(() => {
    if (DONE.includes(file.status)) revealed.add(revealKey);
  }, [revealKey, file.status]);

  if (file.status === "processing") return <Note tone="text-text-3">Stripping this file</Note>;
  if (file.status === "unsupported") return <Note>This file type cannot be cleaned yet.</Note>;
  if (file.status === "failed") {
    return (
      <div className="rounded-sm bg-danger-soft px-3 py-3 shadow-[inset_0_0_0_1px_color-mix(in_oklab,var(--danger)_22%,transparent)]">
        <div className="flex items-center gap-1.5 text-sm font-[620] text-danger">
          <CircleAlert size={14} strokeWidth={2} />
          Could not clean this file
        </div>
        <p className="mt-1 text-xs break-words text-text-1 selectable">{file.error ?? "Unknown error."}</p>
        <div className="mt-2 flex items-center justify-between gap-3">
          <p className="text-xs text-text-2">The original was not changed.</p>
          <Button size="sm" variant="secondary" disabled={isProcessing} onClick={() => stripFiles([file.id])}>
            Try again
          </Button>
        </div>
      </div>
    );
  }
  if (!DONE.includes(file.status)) {
    return (
      <div className="flex flex-col items-center px-4 py-8 text-center">
        <p className="text-sm text-text-2">Strip this file to see what is left in it.</p>
        <Button className="mt-3" size="sm" variant="secondary" kbd="Enter" disabled={isProcessing || file.status !== "ready"} onClick={() => stripFiles([file.id])}>
          Strip this file
        </Button>
      </div>
    );
  }

  const leftKeys = new Set(file.fieldsLeft.map((f) => `${f.name}\u0000${f.value}`));
  const removedGroups = groupByCategory(file.fieldsStripped);
  const keptGroups = groupByCategory(file.metadataAfter);
  const cats = CATEGORY_ORDER.filter((c) => removedGroups[c] || keptGroups[c]);
  const overwrote = outputMode === "Overwrite" && file.outputPath === file.path;
  let n = 0;

  return (
    <div className="flex flex-col gap-3">
      <div className="px-2 pt-1">
        <p className="num text-lg font-[620] text-text-1">
          {file.fieldsStripped.length ? `Removed ${plural(file.fieldsStripped.length, "field")}` : "Nothing needed removing"}
        </p>
        <p className="mt-0.5 text-xs text-text-3">
          {file.metadataAfter.length ? `${plural(file.metadataAfter.length, "field")} still in the file` : "No metadata left in the file"}
          {file.bytesSaved && file.bytesSaved > 0 ? `, ${fmtBytes(file.bytesSaved)} smaller` : ""}
        </p>
        <dl className="mt-2.5 flex flex-col gap-1 text-xs">
          <div>
            <dt className="text-text-3">{overwrote ? "Overwrote the original" : "Saved to"}</dt>
            <dd className="mono mt-0.5 break-all text-[11px] text-text-2 selectable">{file.outputPath}</dd>
          </div>
          {file.backupPath && (
            <div>
              <dt className="text-text-3">Backup of the original</dt>
              <dd className="mono mt-0.5 break-all text-[11px] text-text-2 selectable">{file.backupPath}</dd>
            </div>
          )}
        </dl>
      </div>

      {file.fieldsLeft.length > 0 && (
        <div className="rounded-sm bg-warn-soft px-3 py-2.5 text-xs text-text-2">
          <div className="flex items-center gap-1.5 text-sm font-[620] text-warn">
            <TriangleAlert size={14} strokeWidth={2} />
            {plural(file.fieldsLeft.length, "field")} could not be removed
          </div>
          <p className="mt-1">They are marked below. The format keeps them somewhere this app cannot rewrite yet.</p>
        </div>
      )}

      {cats.map((cat) => (
        <section key={cat}>
          <div className="flex h-8 items-center gap-2 pl-2">
            <span className="text-text-3">{CAT[cat].icon}</span>
            <span className="text-sm font-[600] text-text-1">{CAT[cat].label}</span>
          </div>
          <ul className="ml-[22px] border-l border-line-1">
            {(removedGroups[cat] ?? []).map((f, i) => {
              const delay = Math.min(n++, 24) * 0.03;
              return (
                <li key={`r-${f.name}-${i}`} className="py-1.5 pl-3 pr-2">
                  <div className="mono truncate text-[11px] text-text-3">{f.name}</div>
                  <div className="mt-1 flex h-4 items-center" aria-label="Removed">
                    <motion.span
                      className="redact-bar"
                      style={{ width: `${Math.min(100, Math.max(18, f.value.length * 4.2))}%` }}
                      initial={animate ? { scaleX: 0 } : false}
                      animate={{ scaleX: 1 }}
                      transition={{ duration: 0.42, delay, ease: [0.65, 0, 0.35, 1] }}
                    />
                  </div>
                </li>
              );
            })}
            {(keptGroups[cat] ?? []).map((f, i) => {
              const left = leftKeys.has(`${f.name}\u0000${f.value}`);
              return (
                <li key={`k-${f.name}-${i}`} className="py-1.5 pl-3 pr-2">
                  <div className="mono flex items-center gap-2 text-[11px] text-text-3">
                    <span className="truncate">{f.name}</span>
                    {left ? (
                      <span className="flex items-center gap-1 font-sans font-[550] text-warn">
                        <TriangleAlert size={11} strokeWidth={2} />
                        still there
                      </span>
                    ) : (
                      <span className="font-sans font-[550] text-text-2">kept</span>
                    )}
                  </div>
                  <div className="mono mt-0.5 text-xs break-words text-text-1 selectable">{f.value || "empty"}</div>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
