import { open as shellOpen } from "@tauri-apps/plugin-shell";
import { ArrowUpRight } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { useUiStore } from "../store/useUiStore";

const VERSION = "0.1.1";

const LINKS = [
  { label: "Website and downloads", href: "https://zsync.eu/zmetadata-stripper/", sub: "zsync.eu/zmetadata-stripper" },
  { label: "Source code", href: "https://github.com/TheHolyOneZ/ZMetadata-stripper", sub: "github.com/TheHolyOneZ/ZMetadata-stripper" },
  { label: "Other tools", href: "https://zsync.eu", sub: "zsync.eu" },
];

const REMOVES = [
  ["Location", "GPS coordinates in photos, iPhone videos and photos inside documents"],
  ["Identity", "Author, artist, last saved by, comment and revision authors, serial numbers"],
  ["Device and software", "Camera make and model, lens, editing software, encoder names"],
  ["Dates", "Capture, creation and modification times"],
  ["Embedded extras", "Thumbnails, XMP, IPTC, MakerNotes, colour profiles if you choose"],
];

export function About() {
  const open = useUiStore((s) => s.aboutOpen);
  const setOpen = useUiStore((s) => s.setAbout);
  const go = (url: string) => shellOpen(url).catch(() => {});

  return (
    <Dialog
      open={open}
      onClose={() => setOpen(false)}
      title="ZMetadata Stripper"
      description={`Version ${VERSION}. Removes the hidden data in your files before you share them.`}
      footer={
        <Button variant="primary" onClick={() => setOpen(false)}>
          Close
        </Button>
      }
    >
      <div className="flex items-center gap-3 rounded-sm bg-panel px-3 py-3 shadow-[inset_0_0_0_1px_var(--line-1)]">
        <img src="/icon.png" alt="" className="size-10" draggable={false} />
        <p className="text-sm text-text-2">
          Everything runs on this computer. Files are read and rewritten locally, and the app makes no network requests.
        </p>
      </div>

      <h3 className="pt-5 pb-1 text-xs font-[600] text-text-3">What it removes</h3>
      <dl className="flex flex-col">
        {REMOVES.map(([k, v]) => (
          <div key={k} className="flex gap-4 border-b border-line-1 py-2 last:border-b-0">
            <dt className="w-[130px] shrink-0 text-sm font-[550] text-text-1">{k}</dt>
            <dd className="text-sm text-text-2">{v}</dd>
          </div>
        ))}
      </dl>

      <h3 className="pt-5 pb-1 text-xs font-[600] text-text-3">Links</h3>
      <div className="flex flex-col gap-0.5">
        {LINKS.map((l) => (
          <button
            key={l.href}
            type="button"
            onClick={() => go(l.href)}
            className="group flex items-center gap-3 rounded-sm px-2 py-1.5 text-left transition-[background-color] duration-(--dur-quick) hover:bg-hover"
          >
            <span className="min-w-0 flex-1">
              <span className="block text-sm text-text-1">{l.label}</span>
              <span className="mono block truncate text-[11px] text-text-3">{l.sub}</span>
            </span>
            <ArrowUpRight size={14} strokeWidth={1.75} className="shrink-0 text-text-3 group-hover:text-text-1" />
          </button>
        ))}
      </div>

      <p className="pt-5 text-xs text-text-3">Released under the GNU GPL v3. Made by TheHolyOneZ.</p>
    </Dialog>
  );
}
