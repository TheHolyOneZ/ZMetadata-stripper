import type { MetadataField, RiskLevel } from "../types";

const RISK_POINTS: Record<RiskLevel, number> = {
  Critical: 40,
  High: 20,
  Medium: 10,
  Low: 2,
};

export function computeScore(fields: MetadataField[]): number {
  let score = fields.reduce((acc, f) => acc + RISK_POINTS[f.risk], 0);
  score = Math.min(score, 100);
  if (fields.some((f) => f.category === "Gps")) score = Math.max(score, 80);
  return score;
}

export type Exposure = "none" | "low" | "medium" | "high" | "critical";

export function exposure(score: number): Exposure {
  if (score <= 0) return "none";
  if (score >= 80) return "critical";
  if (score >= 60) return "high";
  if (score >= 30) return "medium";
  return "low";
}

export const EXPOSURE_LABEL: Record<Exposure, string> = {
  none: "Nothing found",
  low: "Low exposure",
  medium: "Some exposure",
  high: "High exposure",
  critical: "Reveals location or identity",
};
