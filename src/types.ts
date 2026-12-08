export type MetadataCategory =
  | "Gps"
  | "Author"
  | "Camera"
  | "Timestamps"
  | "Software"
  | "Iptc"
  | "Xmp"
  | "Other";

export type RiskLevel = "Critical" | "High" | "Medium" | "Low";

export interface MetadataField {
  name: string;
  value: string;
  category: MetadataCategory;
  risk: RiskLevel;
}

export type FileStatus =
  | "pending"
  | "inspecting"
  | "ready"
  | "processing"
  | "clean"
  | "partial"
  | "failed"
  | "unsupported";

export type Overrides = Partial<Record<MetadataCategory, boolean>>;

export interface QueueFile {
  id: string;
  name: string;
  path: string;
  size: number;
  format: string;
  status: FileStatus;
  sensitivityScore: number;
  scoreAfter?: number;
  metadataBefore: MetadataField[];
  metadataAfter: MetadataField[];
  fieldsStripped: MetadataField[];
  fieldsLeft: MetadataField[];
  overrides: Overrides;
  thumbnail?: string;
  outputPath?: string;
  backupPath?: string;
  bytesSaved?: number;
  error?: string;
}

export type OutputMode = "Overwrite" | "SaveCopy" | "CustomDir";

export interface StripOptions {
  preset: string;
  strip_gps: boolean;
  strip_author: boolean;
  strip_camera: boolean;
  strip_timestamps: boolean;
  strip_software: boolean;
  strip_icc: boolean;
  strip_iptc: boolean;
  strip_xmp: boolean;
  strip_makernotes: boolean;
  strip_thumbnail: boolean;
  strip_other: boolean;
  inject_neutral: boolean;
  pdf_full_rewrite: boolean;
  output_mode: OutputMode;
  output_dir: string | null;
  rename_file: boolean;
  backup_original: boolean;
}

export interface Preset {
  id: string;
  label: string;
  description: string;
}

export type ThemeChoice = "dark" | "light" | "system";
