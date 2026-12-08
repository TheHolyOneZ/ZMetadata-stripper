import { open as dialogOpen } from "@tauri-apps/plugin-dialog";
import { FolderOpen, TriangleAlert } from "lucide-react";
import { Button } from "../ui/Button";
import { Segmented, Select, Stepper, Switch } from "../ui/Controls";
import { Dialog, SettingRow } from "../ui/Dialog";
import { useSettingsStore } from "../store/useSettingsStore";
import { useUiStore } from "../store/useUiStore";
import type { OutputMode, ThemeChoice } from "../types";

export function Settings() {
  const open = useUiStore((s) => s.settingsOpen);
  const setOpen = useUiStore((s) => s.setSettings);
  const s = useSettingsStore();

  const pickDir = async () => {
    const dir = await dialogOpen({ multiple: false, directory: true });
    if (dir) s.setOutputDir(Array.isArray(dir) ? dir[0] : dir);
  };

  return (
    <Dialog
      open={open}
      onClose={() => setOpen(false)}
      title="Settings"
      description="Changes apply right away and are kept for next time."
      footer={
        <Button variant="primary" onClick={() => setOpen(false)}>
          Done
        </Button>
      }
    >
      <h3 className="pt-1 text-xs font-[600] text-text-3">Output</h3>
      <SettingRow
        title="Where cleaned files go"
        hint="Applies to every file in the next run."
        control={
          <Select<OutputMode>
            label="Where cleaned files go"
            value={s.outputMode}
            onChange={s.setOutputMode}
            width={210}
            options={[
              { value: "Overwrite", label: "Overwrite the original", hint: "The file is replaced in place." },
              { value: "SaveCopy", label: "Save a clean copy", hint: "Writes name_clean next to it." },
              { value: "CustomDir", label: "Save to a folder", hint: "Same name, in a folder you pick." },
            ]}
          />
        }
      >
        {s.outputMode === "Overwrite" && !s.autoBackup && (
          <p className="mt-2.5 flex gap-2 rounded-sm bg-warn-soft px-2.5 py-2 text-xs text-text-2">
            <TriangleAlert size={14} strokeWidth={1.75} className="mt-px shrink-0 text-warn" />
            Originals are overwritten and cannot be brought back. Turn on Keep a backup below, or pick Save a clean copy.
          </p>
        )}
        {s.outputMode === "CustomDir" && (
          <div className="mt-2.5 flex items-center gap-2">
            <span className={`mono min-w-0 flex-1 truncate rounded-sm bg-sunken px-2.5 py-1.5 text-xs shadow-[inset_0_0_0_1px_var(--line-2)] ${s.outputDir ? "text-text-1" : "text-text-3"}`} title={s.outputDir ?? undefined}>
              {s.outputDir ?? "No folder picked yet"}
            </span>
            <Button size="sm" icon={<FolderOpen size={14} strokeWidth={1.75} />} onClick={pickDir}>
              {s.outputDir ? "Change" : "Pick folder"}
            </Button>
          </div>
        )}
      </SettingRow>
      <SettingRow
        title="Keep a backup"
        hint={
          s.outputMode === "Overwrite"
            ? "Copies each original to name.orig before it is overwritten."
            : "Only used with Overwrite the original. Copies are already safe."
        }
        control={<Switch label="Keep a backup" checked={s.autoBackup} onChange={s.setAutoBackup} disabled={s.outputMode !== "Overwrite"} />}
      />

      <h3 className="pt-5 text-xs font-[600] text-text-3">Processing</h3>
      <SettingRow
        title="Files at once"
        hint="How many files are cleaned at the same time. More is faster for big folders."
        control={<Stepper label="Files at once" value={s.concurrency} min={1} max={16} onChange={s.setConcurrency} />}
      />

      <h3 className="pt-5 text-xs font-[600] text-text-3">Appearance and window</h3>
      <SettingRow
        title="Theme"
        hint="System follows your desktop setting."
        control={
          <Segmented<ThemeChoice>
            label="Theme"
            value={s.theme}
            onChange={s.setTheme}
            options={[
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
              { value: "system", label: "System" },
            ]}
          />
        }
      />
      <SettingRow
        title="Close to the tray"
        hint="The close button hides the window to the system tray instead of quitting. On GNOME the tray needs the AppIndicator extension."
        control={<Switch label="Close to the tray" checked={s.minimizeToTray} onChange={s.setMinimizeToTray} />}
      />
    </Dialog>
  );
}
