import { open as dialogOpen } from "@tauri-apps/plugin-dialog";
import { inspectFile, scanFolder } from "./tauri";
import { fileName, plural } from "./format";
import { useQueueStore } from "../store/useQueueStore";
import { toast } from "../store/useToastStore";
import type { QueueFile } from "../types";

export const FORMAT_GROUPS: { name: string; exts: string[] }[] = [
  { name: "Images", exts: ["jpg", "jpeg", "png", "webp", "heic", "heif", "avif", "tiff", "tif", "gif", "bmp", "svg"] },
  { name: "Documents", exts: ["pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf"] },
  { name: "Audio", exts: ["mp3", "flac", "ogg", "oga", "opus", "wav", "wave", "aiff", "aif", "m4a"] },
  { name: "Video", exts: ["mp4", "m4v", "mov", "mkv", "webm"] },
];

const SUPPORTED = new Set(FORMAT_GROUPS.flatMap((g) => g.exts));

export function normalizePath(p: string): string {
  return p.startsWith("file://") ? decodeURIComponent(p.slice(7)) : p;
}

function extOf(p: string): string {
  const name = fileName(p);
  return name.includes(".") ? (name.split(".").pop() ?? "").toLowerCase() : "";
}

function makeQueueFile(path: string): QueueFile {
  return {
    id: crypto.randomUUID(),
    name: fileName(path),
    path,
    size: 0,
    format: extOf(path).toUpperCase() || "FILE",
    status: "pending",
    sensitivityScore: 0,
    metadataBefore: [],
    metadataAfter: [],
    fieldsStripped: [],
    fieldsLeft: [],
    overrides: {},
  };
}

export async function enqueuePaths(rawPaths: string[]) {
  const store = useQueueStore.getState();
  const expanded: string[] = [];
  let skipped = 0;
  for (const raw of rawPaths) {
    const p = normalizePath(raw);
    const ext = extOf(p);
    if (SUPPORTED.has(ext)) {
      expanded.push(p);
      continue;
    }
    try {
      const found = await scanFolder(p);
      if (found.length) expanded.push(...found);
      else skipped++;
    } catch {
      skipped++;
    }
  }

  const added = store.addFiles(expanded.map(makeQueueFile));
  if (added[0] && !useQueueStore.getState().activeFileId) store.setActiveFile(added[0].id);
  if (!added.length) {
    toast({
      tone: "info",
      title: skipped ? "Nothing to add" : "Already in the list",
      detail: skipped ? "Those files are not a type this app can clean." : undefined,
    });
    return;
  }
  if (skipped) {
    toast({ tone: "info", title: `Added ${plural(added.length, "file")}`, detail: `Skipped ${plural(skipped, "item")} this app cannot clean.` });
  }

  for (const f of added) {
    useQueueStore.getState().updateFile(f.id, { status: "inspecting" });
    try {
      const r = await inspectFile(f.path);
      useQueueStore.getState().updateFile(f.id, {
        status: r.supported ? "ready" : "unsupported",
        format: r.format,
        size: r.size,
        sensitivityScore: r.sensitivity_score,
        metadataBefore: r.fields,
        thumbnail: r.thumbnail_b64 ?? undefined,
      });
    } catch (err) {
      useQueueStore.getState().updateFile(f.id, { status: "failed", error: String(err) });
    }
  }
}

export async function pickFiles() {
  const selected = await dialogOpen({
    multiple: true,
    directory: false,
    filters: [
      { name: "Supported files", extensions: FORMAT_GROUPS.flatMap((g) => g.exts) },
      ...FORMAT_GROUPS.map((g) => ({ name: g.name, extensions: g.exts })),
    ],
  });
  if (!selected) return;
  await enqueuePaths(Array.isArray(selected) ? selected : [selected]);
}

export async function pickFolder() {
  const selected = await dialogOpen({ multiple: false, directory: true });
  if (!selected) return;
  await enqueuePaths([Array.isArray(selected) ? selected[0] : selected]);
}
