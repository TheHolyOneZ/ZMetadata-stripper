import { invoke } from "@tauri-apps/api/core";
import type { MetadataField, StripOptions } from "../types";

export interface InspectResult {
  fields: MetadataField[];
  sensitivity_score: number;
  thumbnail_b64: string | null;
  format: string;
  size: number;
  supported: boolean;
}

export interface StripResult {
  success: boolean;
  output_path: string;
  fields_stripped: MetadataField[];
  fields_kept: MetadataField[];
  fields_left: MetadataField[];
  fields_injected: MetadataField[];
  sensitivity_score: number;
  bytes_saved: number;
  backup_path: string | null;
  error: string | null;
}

export const inspectFile = (path: string): Promise<InspectResult> => invoke("inspect_file", { path });

export const stripFile = (path: string, options: StripOptions): Promise<StripResult> =>
  invoke("strip_file", { path, options });

export const getStripOptions = (presetId: string): Promise<StripOptions> =>
  invoke("get_strip_options", { presetId });

export const scanFolder = (path: string): Promise<string[]> => invoke("scan_folder", { path });

export const hideToTray = (): Promise<void> => invoke("hide_to_tray");
