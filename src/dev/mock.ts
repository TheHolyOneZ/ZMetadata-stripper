import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { InspectResult, StripResult } from "../lib/tauri";
import { removesField } from "../lib/options";
import { computeScore } from "../lib/sensitivityScore";
import type { MetadataCategory, MetadataField, RiskLevel, StripOptions } from "../types";

const f = (name: string, value: string, category: MetadataCategory, risk: RiskLevel): MetadataField => ({ name, value, category, risk });

const PHOTO: MetadataField[] = [
  f("GPSLatitude", "52 deg 31 min 12.4 sec", "Gps", "Critical"),
  f("GPSLongitude", "13 deg 24 min 17.8 sec", "Gps", "Critical"),
  f("GPSAltitude", "41.2 m", "Gps", "Critical"),
  f("Make", "\"Sample Camera Co\"", "Camera", "Medium"),
  f("Model", "\"Model S2\"", "Camera", "Medium"),
  f("ExposureTime", "1/240 s", "Camera", "Medium"),
  f("FNumber", "f/1.7", "Camera", "Medium"),
  f("MakerNote", "1840 bytes", "Camera", "High"),
  f("BodySerialNumber", "\"SN-0000-1234\"", "Author", "High"),
  f("Artist", "\"Sample Person\"", "Author", "High"),
  f("DateTimeOriginal", "2026-06-14 18:30:12", "Timestamps", "Low"),
  f("OffsetTimeOriginal", "\"+02:00\"", "Timestamps", "Low"),
  f("Software", "\"Photo app 4.2\"", "Software", "Medium"),
  f("ICC profile", "Colour profile", "Software", "Low"),
  f("Embedded thumbnail", "Preview image inside the EXIF block", "Other", "Medium"),
];

const PDF: MetadataField[] = [
  f("Author", "Sample Person", "Author", "High"),
  f("Comment authors", "Sample Person, Reviewer Two", "Author", "High"),
  f("Creator", "Word processor 16", "Software", "Medium"),
  f("Producer", "PDF export library 2.1", "Software", "Medium"),
  f("CreationDate", "2026-03-01 10:15:00 +01:00", "Timestamps", "Low"),
  f("ModDate", "2026-03-04 08:02:11 +01:00", "Timestamps", "Low"),
  f("Title", "Quarterly report draft", "Other", "Medium"),
  f("XMP creator", "Sample Person", "Author", "High"),
  f("XMP document ID", "uuid:6f3c0d0e-2b1a-4c51-9a77-0d3c1b2a9e10", "Xmp", "Medium"),
  f("Embedded photo 1 location", "GPSLatitude 48 deg 8 min 2.1 sec, GPSLongitude 11 deg 34 min 30.5 sec", "Gps", "Critical"),
];

const DOCX: MetadataField[] = [
  f("Creator", "Sample Person", "Author", "High"),
  f("Last modified by", "Sample Person", "Author", "High"),
  f("Company", "Example Ltd", "Author", "High"),
  f("Comment and revision authors", "Sample Person, Reviewer Two", "Author", "High"),
  f("Created", "2026-02-11T09:00:00Z", "Timestamps", "Low"),
  f("Modified", "2026-02-12T17:45:00Z", "Timestamps", "Low"),
  f("Application", "Microsoft Office Word", "Software", "Medium"),
  f("Document thumbnail", "docProps/thumbnail.jpeg (6120 bytes)", "Other", "Medium"),
];

const AUDIO: MetadataField[] = [
  f("Artist", "Sample Person", "Author", "High"),
  f("Title", "Voice memo 0412", "Other", "Low"),
  f("Date", "2026-04-12", "Timestamps", "Low"),
  f("Encoder", "Lavf61.7.100", "Software", "Medium"),
];

const VIDEO: MetadataField[] = [
  f("ISO6709", "+52.5200+013.4050+034.000/", "Gps", "Critical"),
  f("make", "Sample Phone Co", "Camera", "Medium"),
  f("model", "Phone 15", "Camera", "Medium"),
  f("software", "17.5.1", "Software", "Medium"),
  f("creationdate", "2026-07-02T10:15:44+0200", "Timestamps", "Low"),
  f("Creation time", "2026-07-02 08:15:44 UTC", "Timestamps", "Low"),
];

interface Sample {
  path: string;
  format: string;
  size: number;
  fields: MetadataField[];
  hue?: number;
  fail?: string;
  stubborn?: string[];
  unsupported?: boolean;
}

const HOME = "/home/demo";

const SAMPLES: Sample[] = [
  { path: `${HOME}/Pictures/IMG_20260614_183012.jpg`, format: "JPEG", size: 4_812_330, fields: PHOTO, hue: 28 },
  { path: `${HOME}/Pictures/holiday_beach_panorama_final_v2.png`, format: "PNG", size: 9_220_118, fields: PHOTO.filter((x) => x.category !== "Camera").slice(0, 6), hue: 200 },
  { path: `${HOME}/Documents/Quarterly report draft v3 (final) - with comments from legal.pdf`, format: "PDF", size: 1_402_771, fields: PDF },
  { path: `${HOME}/Documents/offer-letter.docx`, format: "DOCX", size: 88_204, fields: DOCX },
  { path: `${HOME}/Music/voice-memo-0412.m4a`, format: "M4A", size: 2_301_002, fields: AUDIO },
  { path: `${HOME}/Videos/IMG_4471.MOV`, format: "MOV", size: 48_119_004, fields: VIDEO, stubborn: ["software"] },
  { path: `${HOME}/Pictures/screenshot.webp`, format: "WebP", size: 310_552, fields: [], hue: 120 },
  { path: `${HOME}/Documents/diagram.svg`, format: "SVG", size: 24_118, fields: [f("Export path", "/home/demo/Desktop/diagram.png", "Author", "High")], fail: "The SVG could not be read, so it was left untouched: ill-formed document: expected `</g>`, but `</svg>` was found" },
  { path: `${HOME}/Videos/old_clip.avi`, format: "AVI", size: 12_000_000, fields: [], unsupported: true },
];

const DEMO_FOLDER = `${HOME}/Pictures/Trip`;

function thumb(hue: number): string {
  const c = document.createElement("canvas");
  c.width = 112;
  c.height = 112;
  const g = c.getContext("2d");
  if (!g) return "";
  const grad = g.createLinearGradient(0, 0, 112, 112);
  grad.addColorStop(0, `hsl(${hue} 45% 62%)`);
  grad.addColorStop(1, `hsl(${(hue + 40) % 360} 35% 28%)`);
  g.fillStyle = grad;
  g.fillRect(0, 0, 112, 112);
  g.fillStyle = `hsl(${hue} 30% 18% / 0.55)`;
  g.beginPath();
  g.moveTo(0, 112);
  g.lineTo(40, 58);
  g.lineTo(70, 84);
  g.lineTo(112, 40);
  g.lineTo(112, 112);
  g.fill();
  return c.toDataURL("image/jpeg", 0.8).split(",")[1] ?? "";
}

function presetOptions(id: string): StripOptions {
  const base: StripOptions = {
    preset: id,
    strip_gps: true,
    strip_author: true,
    strip_camera: true,
    strip_timestamps: true,
    strip_software: true,
    strip_icc: true,
    strip_iptc: true,
    strip_xmp: true,
    strip_makernotes: true,
    strip_thumbnail: true,
    strip_other: true,
    inject_neutral: false,
    pdf_full_rewrite: true,
    output_mode: "Overwrite",
    output_dir: null,
    rename_file: false,
    backup_original: false,
  };
  if (id === "keep_quality") return { ...base, strip_camera: false, strip_timestamps: false, strip_icc: false, pdf_full_rewrite: false };
  if (id === "social_media") return { ...base, strip_camera: false, strip_icc: false, pdf_full_rewrite: false };
  if (id === "documents_only")
    return { ...base, strip_camera: false, strip_icc: false, strip_iptc: false, strip_makernotes: false, strip_thumbnail: false };
  return base;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export function installMock() {
  mockWindows("main");
  const params = new URLSearchParams(location.search);
  const stripped = new Map<string, MetadataField[]>();

  mockIPC(
    async (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "plugin:dialog|open": {
          const o = (a.options ?? {}) as { directory?: boolean };
          return o.directory ? DEMO_FOLDER : SAMPLES.slice(0, 6).map((s) => s.path);
        }
        case "scan_folder":
          return a.path === DEMO_FOLDER ? SAMPLES.map((s) => s.path) : [];
        case "inspect_file": {
          await sleep(120 + Math.random() * 260);
          const s = SAMPLES.find((x) => x.path === a.path);
          if (!s) throw new Error("No such file");
          const fields = stripped.get(s.path) ?? s.fields;
          const r: InspectResult = {
            fields,
            sensitivity_score: computeScore(fields),
            thumbnail_b64: s.hue !== undefined ? thumb(s.hue) : null,
            format: s.format,
            size: s.size,
            supported: !s.unsupported,
          };
          return r;
        }
        case "get_strip_options":
          return presetOptions(String(a.presetId ?? "max_privacy"));
        case "strip_file": {
          await sleep(params.has("slow") ? 2500 : 500 + Math.random() * 900);
          const s = SAMPLES.find((x) => x.path === a.path);
          const opts = a.options as StripOptions;
          if (!s || s.fail) {
            const r: StripResult = {
              success: false,
              output_path: String(a.path),
              fields_stripped: [],
              fields_kept: [],
              fields_left: [],
              fields_injected: [],
              sensitivity_score: 0,
              bytes_saved: 0,
              backup_path: null,
              error: s?.fail ?? "File not found",
            };
            return r;
          }
          const before = stripped.get(s.path) ?? s.fields;
          const kept = before.filter((x) => !removesField(opts, x) || s.stubborn?.includes(x.name));
          const removed = before.filter((x) => !kept.includes(x));
          const left = kept.filter((x) => removesField(opts, x));
          const out =
            opts.output_mode === "SaveCopy"
              ? s.path.replace(/(\.[^.]+)$/, "_clean$1")
              : opts.output_mode === "CustomDir"
                ? `${opts.output_dir}/${s.path.split("/").pop()}`
                : s.path;
          if (opts.output_mode === "Overwrite") stripped.set(s.path, kept);
          const r: StripResult = {
            success: true,
            output_path: out,
            fields_stripped: removed,
            fields_kept: kept,
            fields_left: left,
            fields_injected: [],
            sensitivity_score: computeScore(kept),
            bytes_saved: removed.length * 1873,
            backup_path: opts.backup_original ? s.path.replace(/(\.[^.]+)$/, ".orig$1") : null,
            error: null,
          };
          return r;
        }
        case "plugin:window|is_maximized":
          return false;
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}

export async function loadDemo() {
  const { enqueuePaths } = await import("../lib/files");
  await enqueuePaths(SAMPLES.map((s) => s.path));
}
