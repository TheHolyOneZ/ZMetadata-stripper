import { stripFile } from "./tauri";
import { plural } from "./format";
import { withOverrides } from "./options";
import { useQueueStore } from "../store/useQueueStore";
import { usePresetStore } from "../store/usePresetStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { toast } from "../store/useToastStore";
import { useUiStore } from "../store/useUiStore";
import type { QueueFile, StripOptions } from "../types";

export const STRIPPABLE: QueueFile["status"][] = ["ready"];

type Outcome = "clean" | "partial" | "failed";

async function baseOptions(): Promise<StripOptions | null> {
  const s = useSettingsStore.getState();
  if (s.outputMode === "CustomDir" && !s.outputDir) {
    toast({
      tone: "warn",
      title: "Pick an output folder first",
      detail: "Settings has the folder picker under Where cleaned files go.",
      action: { label: "Open settings", run: () => useUiStore.getState().setSettings(true) },
    });
    return null;
  }
  const opts = { ...(await usePresetStore.getState().load(s.activePresetId)) };
  opts.output_mode = s.outputMode;
  opts.output_dir = s.outputDir;
  opts.backup_original = s.outputMode === "Overwrite" && s.autoBackup;
  return opts;
}

async function runOne(f: QueueFile, base: StripOptions): Promise<Outcome> {
  const q = useQueueStore.getState();
  const firstRun = f.status === "ready" || f.status === "failed";
  q.updateFile(f.id, { status: "processing", error: undefined });
  try {
    const r = await stripFile(f.path, withOverrides(base, f.overrides));
    if (!r.success) {
      useQueueStore.getState().updateFile(f.id, { status: "failed", error: r.error ?? "The file could not be cleaned." });
      return "failed";
    }
    const outcome: Outcome = r.fields_left.length ? "partial" : "clean";
    useQueueStore.getState().updateFile(f.id, {
      status: outcome,
      metadataBefore: firstRun ? f.metadataBefore : [...r.fields_stripped, ...r.fields_kept],
      metadataAfter: r.fields_kept,
      fieldsStripped: r.fields_stripped,
      fieldsLeft: r.fields_left,
      scoreAfter: r.sensitivity_score,
      outputPath: r.output_path,
      backupPath: r.backup_path ?? undefined,
      bytesSaved: r.bytes_saved,
    });
    return outcome;
  } catch (e) {
    useQueueStore.getState().updateFile(f.id, { status: "failed", error: String(e) });
    return "failed";
  }
}

function summary(clean: number, partial: number, failed: number) {
  const parts = [`${clean} cleaned`];
  if (partial) parts.push(`${partial} partly cleaned`);
  if (failed) parts.push(`${failed} failed`);
  if (!partial && !failed) {
    return toast({ tone: "done", title: `${plural(clean, "file")} cleaned` });
  }
  return toast({
    tone: failed ? "error" : "warn",
    title: parts.join(", "),
    detail: failed ? "Select a failed file to see why." : "Some fields could not be removed. The After tab lists them.",
  });
}

export async function stripFiles(ids?: string[]) {
  const q = useQueueStore.getState();
  if (q.isProcessing) return;
  const targets = q.files.filter((f) => (ids ? ids.includes(f.id) && f.status !== "unsupported" : STRIPPABLE.includes(f.status)));
  if (!targets.length) {
    toast({ tone: "info", title: "Nothing waiting to be stripped", detail: q.files.length ? "Every file in the list is already done." : "Add files first." });
    return;
  }

  q.setProcessing(true);
  q.setBatch({ total: targets.length, done: 0, failed: 0 });
  let clean = 0;
  let partial = 0;
  let failed = 0;
  try {
    const base = await baseOptions();
    if (!base) return;
    const pending = [...targets];
    const workers = Math.max(1, Math.min(useSettingsStore.getState().concurrency, pending.length));
    await Promise.all(
      Array.from({ length: workers }, async () => {
        while (pending.length) {
          const f = pending.shift();
          if (!f) break;
          const outcome = await runOne(f, base);
          if (outcome === "clean") clean++;
          else if (outcome === "partial") partial++;
          else failed++;
          const b = useQueueStore.getState().batch;
          if (b) useQueueStore.getState().setBatch({ ...b, done: b.done + 1, failed: b.failed + (outcome === "failed" ? 1 : 0) });
        }
      }),
    );
    if (targets.length === 1 && ids) {
      const name = targets[0].name;
      if (failed) toast({ tone: "error", title: `Could not clean ${name}`, detail: useQueueStore.getState().files.find((f) => f.id === targets[0].id)?.error });
      else if (partial) toast({ tone: "warn", title: `${name} partly cleaned`, detail: "The After tab lists what is still in the file." });
      else toast({ tone: "done", title: `${name} cleaned` });
    } else {
      summary(clean, partial, failed);
    }
  } catch (e) {
    toast({ tone: "error", title: "Stripping stopped", detail: String(e) });
  } finally {
    useQueueStore.getState().setProcessing(false);
    useQueueStore.getState().setBatch(null);
  }
}

export function removeWithUndo(id: string) {
  const r = useQueueStore.getState().removeFile(id);
  if (!r) return;
  toast({
    tone: "info",
    title: `Removed ${r.file.name} from the list`,
    detail: "The file stays on disk.",
    action: { label: "Undo", run: () => useQueueStore.getState().restoreFile(r.file, r.index) },
  });
}

export function clearWithUndo() {
  const q = useQueueStore.getState();
  if (q.isProcessing || !q.files.length) return;
  const removed = q.clearQueue();
  toast({
    tone: "info",
    title: `Cleared ${plural(removed.length, "file")} from the list`,
    detail: "Files stay on disk.",
    action: { label: "Undo", run: () => useQueueStore.getState().restoreAll(removed) },
  });
}
