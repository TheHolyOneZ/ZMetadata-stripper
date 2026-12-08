import { useQueueStore } from "../store/useQueueStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { presetLabel } from "../store/usePresetStore";
import { useUiStore } from "../store/useUiStore";
import { plural } from "../lib/format";

const OUTPUT_LABEL = {
  Overwrite: "Overwrites originals",
  SaveCopy: "Saves a clean copy",
  CustomDir: "Saves to a folder",
} as const;

export function StatusBar() {
  const files = useQueueStore((s) => s.files);
  const batch = useQueueStore((s) => s.batch);
  const { activePresetId, outputMode, autoBackup } = useSettingsStore();
  const setSettings = useUiStore((s) => s.setSettings);

  const cleaned = files.filter((f) => f.status === "clean" || f.status === "partial").length;
  const failed = files.filter((f) => f.status === "failed").length;
  const waiting = files.filter((f) => f.status === "ready").length;

  return (
    <footer className="flex h-(--statusbar-h) shrink-0 items-center justify-between gap-4 border-t border-line-1 bg-ground px-3.5 text-xs text-text-3">
      <div className="num flex items-center gap-4" aria-live="polite">
        {files.length === 0 ? (
          <span>No files yet</span>
        ) : (
          <>
            <span>{plural(files.length, "file")}</span>
            {batch && (
              <span className="text-text-2">
                Stripping {Math.min(batch.done + 1, batch.total)} of {batch.total}
              </span>
            )}
            {!batch && waiting > 0 && <span>{waiting} waiting</span>}
            {cleaned > 0 && <span className="text-ok">{cleaned} cleaned</span>}
            {failed > 0 && <span className="text-danger">{failed} failed</span>}
          </>
        )}
      </div>
      <button
        type="button"
        onClick={() => setSettings(true)}
        className="flex h-6 items-center gap-2 rounded-sm px-2 text-text-3 transition-[background-color,color] duration-(--dur-quick) hover:bg-hover hover:text-text-1"
      >
        <span>{presetLabel(activePresetId)}</span>
        <span aria-hidden className="h-3 w-px bg-line-2" />
        <span className={outputMode === "Overwrite" && !autoBackup ? "text-warn" : ""}>
          {OUTPUT_LABEL[outputMode]}
          {outputMode === "Overwrite" && autoBackup ? ", backup on" : ""}
        </span>
      </button>
    </footer>
  );
}
