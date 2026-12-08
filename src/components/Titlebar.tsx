import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Info, Search, Settings2 } from "lucide-react";
import { IconButton } from "../ui/Button";
import { CloseGlyph, MaximizeGlyph, MinimizeGlyph, RestoreGlyph } from "../ui/Glyphs";
import { useSettingsStore } from "../store/useSettingsStore";
import { useUiStore } from "../store/useUiStore";
import { hideToTray } from "../lib/tauri";
import { toast } from "../store/useToastStore";

export function Titlebar() {
  const [maximized, setMaximized] = useState(false);
  const { setPalette, setSettings, setAbout } = useUiStore();

  useEffect(() => {
    const win = getCurrentWindow();
    win.isMaximized().then(setMaximized).catch(() => {});
    const un = win.onResized(async () => setMaximized(await win.isMaximized()));
    return () => {
      un.then((f) => f()).catch(() => {});
    };
  }, []);

  const close = async () => {
    const win = getCurrentWindow();
    if (useSettingsStore.getState().minimizeToTray) {
      try {
        await hideToTray();
        return;
      } catch (e) {
        toast({ tone: "error", title: "Could not hide to the tray", detail: String(e) });
        return;
      }
    }
    await win.close();
  };

  const winBtn =
    "flex h-full w-11 items-center justify-center text-text-3 transition-[background-color,color] duration-(--dur-instant) hover:bg-hover hover:text-text-1";

  return (
    <header data-tauri-drag-region className="relative z-10 flex h-(--titlebar-h) shrink-0 items-center border-b border-line-1 bg-ground">
      <div data-tauri-drag-region className="flex w-(--sidebar-w) shrink-0 items-center gap-2 pl-3.5">
        <img src="/icon.png" alt="" draggable={false} className="pointer-events-none size-[18px]" />
        <span data-tauri-drag-region className="text-xs font-[600] text-text-2">
          ZMetadata Stripper
        </span>
      </div>

      <div data-tauri-drag-region className="flex min-w-0 flex-1 justify-center px-4">
        <button
          type="button"
          onClick={() => setPalette(true)}
          className="well flex h-7 w-full max-w-[400px] items-center gap-2 rounded-sm px-2.5 text-xs text-text-3 hover:text-text-2"
        >
          <Search size={14} strokeWidth={1.75} />
          <span className="flex-1 text-left">Search or run a command</span>
          <span className="kbd">Ctrl K</span>
        </button>
      </div>

      <div className="flex items-center gap-0.5 pr-2">
        <IconButton label="Settings (Ctrl ,)" onClick={() => setSettings(true)}>
          <Settings2 size={16} strokeWidth={1.75} />
        </IconButton>
        <IconButton label="About" onClick={() => setAbout(true)}>
          <Info size={16} strokeWidth={1.75} />
        </IconButton>
      </div>

      <div className="flex h-full">
        <button type="button" aria-label="Minimize" className={winBtn} onClick={() => getCurrentWindow().minimize()}>
          <MinimizeGlyph />
        </button>
        <button
          type="button"
          aria-label={maximized ? "Restore" : "Maximize"}
          className={winBtn}
          onClick={() => getCurrentWindow().toggleMaximize()}
        >
          {maximized ? <RestoreGlyph /> : <MaximizeGlyph />}
        </button>
        <button
          type="button"
          aria-label="Close"
          className="flex h-full w-11 items-center justify-center text-text-3 transition-[background-color,color] duration-(--dur-instant) hover:bg-close hover:text-on-danger"
          onClick={close}
        >
          <CloseGlyph />
        </button>
      </div>
    </header>
  );
}
