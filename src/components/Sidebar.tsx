import { TriangleAlert } from "lucide-react";
import { useQueueStore } from "../store/useQueueStore";
import { PRESETS } from "../store/usePresetStore";
import { useSettingsStore } from "../store/useSettingsStore";
import { useUiStore } from "../store/useUiStore";
import { fmtBytes } from "../lib/format";

export function Sidebar() {
  const files = useQueueStore((s) => s.files);
  const isProcessing = useQueueStore((s) => s.isProcessing);
  const { activePresetId, setActivePreset, outputMode, autoBackup } = useSettingsStore();
  const setSettings = useUiStore((s) => s.setSettings);

  const done = files.filter((f) => f.status === "clean" || f.status === "partial");
  const fieldsRemoved = done.reduce((a, f) => a + f.fieldsStripped.length, 0);
  const locations = done.filter((f) => f.fieldsStripped.some((m) => m.category === "Gps")).length;
  const saved = done.reduce((a, f) => a + Math.max(0, f.bytesSaved ?? 0), 0);
  const failed = files.filter((f) => f.status === "failed").length;

  return (
    <aside className="flex w-(--sidebar-w) shrink-0 flex-col overflow-y-auto bg-ground px-3 pt-4 pb-3">
      <h2 className="px-2 pb-2 text-xs font-[600] text-text-3">Preset</h2>
      <div role="radiogroup" aria-label="Preset" className="flex flex-col gap-0.5">
        {PRESETS.map((p) => {
          const on = p.id === activePresetId;
          return (
            <button
              key={p.id}
              type="button"
              role="radio"
              aria-checked={on}
              title={p.description}
              disabled={isProcessing}
              onClick={() => setActivePreset(p.id)}
              className={`group flex gap-2.5 rounded-sm px-2 py-2 text-left transition-[background-color,box-shadow] duration-(--dur-quick) ease-settle disabled:opacity-60 ${
                on ? "bg-raised shadow-[inset_0_0_0_1px_var(--line-1)]" : "hover:bg-hover"
              }`}
            >
              <span
                aria-hidden
                className={`mt-[3px] flex size-3.5 shrink-0 items-center justify-center rounded-full transition-[box-shadow] duration-(--dur-quick) ${
                  on ? "shadow-[inset_0_0_0_4px_var(--mark)]" : "shadow-[inset_0_0_0_1.5px_var(--line-3)]"
                }`}
              />
              <span className="min-w-0">
                <span className={`block text-sm font-[550] ${on ? "text-text-1" : "text-text-2 group-hover:text-text-1"}`}>{p.label}</span>
                <span className={`mt-0.5 block text-xs text-text-3 ${on ? "" : "[@media(max-height:780px)]:hidden"}`}>{p.description}</span>
              </span>
            </button>
          );
        })}
      </div>

      <h2 className="mt-6 px-2 pb-1.5 text-xs font-[600] text-text-3">This session</h2>
      <dl className="num px-2 text-sm">
        <Stat label="Files cleaned" value={done.length} />
        <Stat label="Fields removed" value={fieldsRemoved} />
        <Stat label="Locations removed" value={locations} />
        <Stat label="Space saved" value={fmtBytes(saved)} />
        {failed > 0 && <Stat label="Failed" value={failed} tone="text-danger" />}
      </dl>

      <div className="mt-auto pt-4">
        {outputMode === "Overwrite" && !autoBackup ? (
          <button
            type="button"
            onClick={() => setSettings(true)}
            className="flex w-full gap-2 rounded-sm bg-warn-soft px-2.5 py-2 text-left text-xs text-text-2 transition-[background-color] duration-(--dur-quick) hover:bg-[color-mix(in_oklab,var(--warn)_14%,transparent)]"
          >
            <TriangleAlert size={14} strokeWidth={1.75} className="mt-px shrink-0 text-warn" />
            <span>
              <span className="block font-[550] text-text-1">Originals are overwritten</span>
              Turn on Keep a backup or pick Save a clean copy in Settings.
            </span>
          </button>
        ) : null}
      </div>
    </aside>
  );
}

function Stat({ label, value, tone = "text-text-1" }: { label: string; value: number | string; tone?: string }) {
  return (
    <div className="flex items-baseline justify-between gap-2 py-1">
      <dt className="text-text-3">{label}</dt>
      <dd className={`font-[550] ${tone}`}>{value}</dd>
    </div>
  );
}
