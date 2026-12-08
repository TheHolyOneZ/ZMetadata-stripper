const common = {
  width: 10,
  height: 10,
  viewBox: "0 0 10 10",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.1,
  "aria-hidden": true,
} as const;

export function MinimizeGlyph() {
  return (
    <svg {...common}>
      <path d="M0.5 5.5h9" />
    </svg>
  );
}

export function MaximizeGlyph() {
  return (
    <svg {...common}>
      <rect x="0.55" y="0.55" width="8.9" height="8.9" />
    </svg>
  );
}

export function RestoreGlyph() {
  return (
    <svg {...common}>
      <rect x="0.55" y="2.55" width="6.9" height="6.9" />
      <path d="M2.55 2.5V0.55h6.9v6.9H7.5" />
    </svg>
  );
}

export function CloseGlyph() {
  return (
    <svg {...common}>
      <path d="M0.8 0.8l8.4 8.4M9.2 0.8l-8.4 8.4" />
    </svg>
  );
}
