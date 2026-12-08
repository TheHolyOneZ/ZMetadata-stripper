import type { MetadataCategory, MetadataField, Overrides, StripOptions } from "../types";

type Flag = {
  [K in keyof StripOptions]: StripOptions[K] extends boolean ? K : never;
}[keyof StripOptions];

export const CATEGORY_FLAGS: Record<MetadataCategory, Flag[]> = {
  Gps: ["strip_gps"],
  Author: ["strip_author"],
  Camera: ["strip_camera", "strip_makernotes"],
  Timestamps: ["strip_timestamps"],
  Software: ["strip_software", "strip_icc"],
  Iptc: ["strip_iptc"],
  Xmp: ["strip_xmp"],
  Other: ["strip_other", "strip_thumbnail"],
};

export const CATEGORY_ORDER: MetadataCategory[] = [
  "Gps",
  "Author",
  "Camera",
  "Timestamps",
  "Software",
  "Iptc",
  "Xmp",
  "Other",
];

export function removesCategory(opts: StripOptions, cat: MetadataCategory): boolean {
  return opts[CATEGORY_FLAGS[cat][0]];
}

export function removesField(opts: StripOptions, f: MetadataField): boolean {
  if (f.name === "ICC profile") return opts.strip_icc;
  if (f.name === "MakerNote") return opts.strip_makernotes;
  if (f.name === "Embedded thumbnail" || f.name === "Document thumbnail") return opts.strip_thumbnail;
  return removesCategory(opts, f.category);
}

export function withOverrides(base: StripOptions, overrides: Overrides): StripOptions {
  const o = { ...base };
  for (const cat of CATEGORY_ORDER) {
    const v = overrides[cat];
    if (v === undefined) continue;
    for (const flag of CATEGORY_FLAGS[cat]) o[flag] = v;
  }
  return o;
}

export function groupByCategory(fields: MetadataField[]) {
  const map: Partial<Record<MetadataCategory, MetadataField[]>> = {};
  for (const f of fields) (map[f.category] ??= []).push(f);
  return map;
}
