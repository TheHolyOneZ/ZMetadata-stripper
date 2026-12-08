import { memo } from "react";
import type { MouseEvent } from "react";
import { Ban, Check, CircleAlert, Clock3, LoaderCircle, MapPin, TriangleAlert, X } from "lucide-react";
import { useQueueStore } from "../store/useQueueStore";
import { useUiStore } from "../store/useUiStore";
import { fmtBytes, plural } from "../lib/format";
import { removeWithUndo } from "../lib/stripper";
import type { FileStatus, QueueFile } from "../types";

const STATUS: Record<FileStatus, { label: string; tone: string; icon: React.ReactNode }> = {
  pending: { label: "Waiting", tone: "text-text-3", icon: <Clock3 size={13} strokeWidth={1.75} /> },
  inspecting: { label: "Reading", tone: "text-text-3", icon: <LoaderCircle size={13} strokeWidth={1.75} className="spin" /> },
  ready: { label: "Ready", tone: "text-text-3", icon: null },
  processing: { label: "Stripping", tone: "text-text-2", icon: <LoaderCircle size={13} strokeWidth={1.75} className="spin" /> },
  clean: { label: "Clean", tone: "text-ok", icon: <Check size={13} strokeWidth={2} /> },
  partial: { label: "Partly clean", tone: "text-warn", icon: <TriangleAlert size={13} strokeWidth={1.75} /> },
  failed: { label: "Failed", tone: "text-danger", icon: <CircleAlert size={13} strokeWidth={1.75} /> },
  unsupported: { label: "Not supported", tone: "text-text-3", icon: <Ban size={13} strokeWidth={1.75} /> },
};

function findings(f: QueueFile): string {
  if (f.status === "pending" || f.status === "inspecting") return "";
  if (f.status === "clean" || f.status === "partial") {
    return f.fieldsStripped.length ? `${plural(f.fieldsStripped.length, "field")} removed` : "Nothing to remove";
  }
  if (f.status === "unsupported") return "This file type is not handled";
  if (f.status === "failed") return f.error ? f.error.split("\n")[0] : "Could not be cleaned";
  return f.metadataBefore.length ? plural(f.metadataBefore.length, "field") : "No metadata found";
}

export const QueueRow = memo(function QueueRow({ file, active }: { file: QueueFile; active: boolean }) {
  const setActiveFile = useQueueStore((s) => s.setActiveFile);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const setMenu = useUiStore((s) => s.setMenu);
  const s = STATUS[file.status];
  const hasGps = file.status !== "clean" && file.status !== "partial" && file.metadataBefore.some((m) => m.category === "Gps");

  const onContext = (e: MouseEvent) => {
    e.preventDefault();
    setActiveFile(file.id);
    setMenu({ x: e.clientX, y: e.clientY, fileId: file.id });
  };

  return (
    <div
      role="option"
      aria-selected={active}
      id={`row-${file.id}`}
      onMouseDown={() => setActiveFile(file.id)}
      onContextMenu={onContext}
      className={`group relative flex h-14 items-center gap-3 rounded-sm px-2.5 transition-[background-color,box-shadow] duration-(--dur-instant) ${
        active ? "bg-raised shadow-[inset_0_0_0_1px_var(--line-2)]" : "hover:bg-hover"
      }`}
    >
      <div className="flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-xs bg-sunken shadow-[inset_0_0_0_1px_var(--line-1)]">
        {file.thumbnail ? (
          <img src={`data:image/jpeg;base64,${file.thumbnail}`} alt="" draggable={false} className="size-full object-cover" />
        ) : (
          <span className="mono text-[10px] font-[500] text-text-3">{file.format.slice(0, 4)}</span>
        )}
      </div>

      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-[550] text-text-1" title={file.path}>
          {file.name}
        </div>
        <div className="mt-0.5 flex items-center gap-2 text-xs text-text-3">
          <span className="shrink-0">{file.format}</span>
          {file.size > 0 && <span className="num shrink-0">{fmtBytes(file.size)}</span>}
          <span className={`truncate ${file.status === "failed" ? "text-danger" : ""}`}>{findings(file)}</span>
          {hasGps && (
            <span className="flex shrink-0 items-center gap-1 text-danger">
              <MapPin size={12} strokeWidth={1.75} />
              Location
            </span>
          )}
        </div>
      </div>

      <div className={`flex shrink-0 items-center gap-1.5 text-xs font-[550] ${s.tone}`}>
        {s.icon}
        <span>{s.label}</span>
      </div>

      <button
        type="button"
        aria-label={`Remove ${file.name} from the list`}
        title="Remove from list"
        disabled={file.status === "processing" || isProcessing}
        onMouseDown={(e) => e.stopPropagation()}
        onClick={() => removeWithUndo(file.id)}
        className={`flex size-6 shrink-0 items-center justify-center rounded-xs text-text-3 transition-[opacity,background-color,color] duration-(--dur-instant) hover:bg-hover hover:text-text-1 focus-visible:opacity-100 disabled:hidden ${
          active ? "opacity-100" : "opacity-0 group-hover:opacity-100"
        }`}
      >
        <X size={14} strokeWidth={1.75} />
      </button>

      {file.status === "processing" && <div className="sweep" aria-hidden />}
    </div>
  );
});
