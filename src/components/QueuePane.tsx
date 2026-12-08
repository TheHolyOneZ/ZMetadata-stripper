import { useEffect, useRef } from "react";
import type { KeyboardEvent } from "react";
import { motion, useReducedMotion } from "framer-motion";
import { FolderPlus, ListX, LoaderCircle, Plus } from "lucide-react";
import { Button } from "../ui/Button";
import { QueueRow } from "./QueueRow";
import { useQueueStore } from "../store/useQueueStore";
import { pickFiles, pickFolder } from "../lib/files";
import { clearWithUndo, removeWithUndo, stripFiles, STRIPPABLE } from "../lib/stripper";
import { fmtBytes, plural } from "../lib/format";

export function QueuePane() {
  const files = useQueueStore((s) => s.files);
  const activeFileId = useQueueStore((s) => s.activeFileId);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const moveActive = useQueueStore((s) => s.moveActive);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!activeFileId) return;
    document.getElementById(`row-${activeFileId}`)?.scrollIntoView({ block: "nearest" });
  }, [activeFileId]);

  if (files.length === 0) return <EmptyQueue />;

  const total = files.reduce((a, f) => a + f.size, 0);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      moveActive(e.key === "ArrowDown" ? 1 : -1);
    } else if ((e.key === "Delete" || e.key === "Backspace") && activeFileId && !isProcessing) {
      e.preventDefault();
      removeWithUndo(activeFileId);
    } else if (e.key === "Enter" && activeFileId && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      stripFiles([activeFileId]);
    }
  };

  return (
    <section className="flex min-w-0 flex-1 flex-col bg-panel" aria-label="Files">
      <div className="flex h-12 shrink-0 items-center gap-3 border-b border-line-1 pl-4 pr-2.5">
        <div className="num flex min-w-0 flex-1 items-baseline gap-2">
          <h1 className="text-md font-[620] text-text-1">{plural(files.length, "file")}</h1>
          {total > 0 && <span className="text-xs text-text-3">{fmtBytes(total)}</span>}
        </div>
        <Button variant="quiet" size="sm" icon={<Plus size={14} strokeWidth={1.75} />} onClick={pickFiles} disabled={isProcessing}>
          Add files
        </Button>
        <Button variant="quiet" size="sm" icon={<FolderPlus size={14} strokeWidth={1.75} />} onClick={pickFolder} disabled={isProcessing}>
          Add folder
        </Button>
        <Button variant="quiet" size="sm" icon={<ListX size={14} strokeWidth={1.75} />} onClick={clearWithUndo} disabled={isProcessing}>
          Clear
        </Button>
      </div>

      <div
        ref={listRef}
        role="listbox"
        tabIndex={0}
        aria-label="Files to strip"
        aria-activedescendant={activeFileId ? `row-${activeFileId}` : undefined}
        onKeyDown={onKey}
        className="min-h-0 flex-1 overflow-y-auto p-2 focus-visible:outline-offset-[-2px]"
      >
        <div className="flex flex-col gap-px">
          {files.map((f) => (
            <QueueRow key={f.id} file={f} active={f.id === activeFileId} />
          ))}
        </div>
      </div>

      <ActionBar />
    </section>
  );
}

function ActionBar() {
  const files = useQueueStore((s) => s.files);
  const batch = useQueueStore((s) => s.batch);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const ready = files.filter((f) => STRIPPABLE.includes(f.status)).length;
  const reading = files.some((f) => f.status === "inspecting" || f.status === "pending");

  let note: string;
  if (batch) note = `Stripping ${Math.min(batch.done + 1, batch.total)} of ${batch.total}`;
  else if (reading) note = "Reading metadata";
  else if (ready === 0) note = "Every file in the list is done";
  else note = `${plural(ready, "file")} ready`;

  return (
    <div className="flex h-14 shrink-0 items-center gap-4 border-t border-line-1 pl-4 pr-3">
      <div className="min-w-0 flex-1">
        <div className="text-xs text-text-3" aria-live="polite">
          {note}
          {batch && batch.failed > 0 && <span className="text-danger">, {batch.failed} failed</span>}
        </div>
        {batch && <Progress done={batch.done} failed={batch.failed} total={batch.total} />}
      </div>
      <Button
        variant={ready > 0 || isProcessing ? "primary" : "secondary"}
        size="lg"
        kbd={isProcessing ? undefined : "Ctrl Enter"}
        icon={isProcessing ? <LoaderCircle size={15} strokeWidth={2} className="spin" /> : undefined}
        disabled={isProcessing || ready === 0}
        onClick={() => stripFiles()}
        className={`min-w-[168px] ${isProcessing ? "disabled:opacity-100" : ""}`}
      >
        {isProcessing ? "Stripping" : ready > 0 ? `Strip ${plural(ready, "file")}` : "Nothing to strip"}
      </Button>
    </div>
  );
}

function Progress({ done, failed, total }: { done: number; failed: number; total: number }) {
  if (total > 48) {
    return (
      <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-sunken">
        <div
          className="h-full rounded-full bg-mark transition-[width] duration-(--dur-base) ease-settle"
          style={{ width: `${(done / total) * 100}%` }}
        />
      </div>
    );
  }
  return (
    <div className="mt-1.5 flex h-1 gap-[3px]" aria-hidden>
      {Array.from({ length: total }, (_, i) => (
        <span
          key={i}
          className={`h-full flex-1 rounded-[1px] transition-[background-color] duration-(--dur-quick) ${
            i < done - failed ? "bg-mark" : i < done ? "bg-danger" : "bg-sunken"
          }`}
        />
      ))}
    </div>
  );
}

function EmptyQueue() {
  return (
    <section className="flex min-w-0 flex-1 flex-col items-center justify-center overflow-y-auto bg-panel px-10 py-8" aria-label="Files">
      <Specimen />
      <h1 className="mt-7 text-xl font-[650] tracking-[-0.015em] text-text-1">Drop files to see what they give away</h1>
      <p className="mt-2 max-w-[46ch] text-center text-sm text-text-2">
        Photos, documents, audio and video. Checking and stripping happen on this computer. Nothing is uploaded.
      </p>
      <div className="mt-5 flex items-center gap-2">
        <Button variant="primary" size="lg" kbd="Ctrl O" icon={<Plus size={15} strokeWidth={2} />} onClick={pickFiles}>
          Add files
        </Button>
        <Button variant="secondary" size="lg" icon={<FolderPlus size={15} strokeWidth={1.75} />} onClick={pickFolder}>
          Add folder
        </Button>
      </div>
      <dl className="mt-8 grid max-w-[560px] grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-xs">
        {[
          ["Images", "JPEG, PNG, WebP, HEIC, AVIF, TIFF, GIF, SVG"],
          ["Documents", "PDF, Word, Excel, PowerPoint, OpenDocument, RTF"],
          ["Audio", "MP3, FLAC, Ogg, Opus, WAV, AIFF, M4A"],
          ["Video", "MP4, MOV, MKV, WebM"],
        ].map(([k, v]) => (
          <div key={k} className="contents">
            <dt className="text-text-3">{k}</dt>
            <dd className="text-text-2">{v}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

const SPECIMEN: { name: string; width: number; removed: boolean }[] = [
  { name: "GPSLatitude", width: 74, removed: true },
  { name: "Artist", width: 58, removed: true },
  { name: "Orientation", width: 30, removed: false },
  { name: "DateTimeOriginal", width: 66, removed: true },
  { name: "Software", width: 46, removed: true },
];

function Specimen() {
  const reduce = useReducedMotion();
  return (
    <div aria-hidden className="w-[300px] rounded-sm bg-paper px-4 py-3.5 shadow-[inset_0_0_0_1px_var(--line-2)]">
      {SPECIMEN.map((row, i) => (
        <div key={row.name} className="flex h-6 items-center gap-3">
          <span className="mono w-[118px] shrink-0 text-xs text-text-3">{row.name}</span>
          <span className="relative h-[11px]" style={{ width: `${row.width}%` }}>
            {row.removed ? (
              <>
                <motion.span
                  className="absolute inset-0 rounded-[2px] bg-mark-wash"
                  style={{ transformOrigin: "left center" }}
                  initial={reduce ? false : { scaleX: 0 }}
                  animate={{ scaleX: 1 }}
                  transition={{ duration: 0.42, delay: 0.25 + i * 0.07, ease: [0.65, 0, 0.35, 1] }}
                />
                <motion.span
                  className="redact-bar absolute inset-0"
                  initial={reduce ? false : { scaleX: 0 }}
                  animate={{ scaleX: 1 }}
                  transition={{ duration: 0.42, delay: 1.05 + i * 0.07, ease: [0.65, 0, 0.35, 1] }}
                />
              </>
            ) : (
              <span className="absolute inset-0 rounded-[2px] bg-line-2" />
            )}
          </span>
        </div>
      ))}
    </div>
  );
}
