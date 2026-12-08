export function fmtBytes(b: number): string {
  if (!Number.isFinite(b) || b <= 0) return "0 B";
  if (b < 1024) return `${b} B`;
  if (b < 1_048_576) return `${(b / 1024).toFixed(1)} KB`;
  if (b < 1_073_741_824) return `${(b / 1_048_576).toFixed(1)} MB`;
  return `${(b / 1_073_741_824).toFixed(2)} GB`;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function fileName(path: string): string {
  return path.split(/[/\\]/).pop() ?? path;
}

export function dirName(path: string): string {
  const parts = path.split(/[/\\]/);
  parts.pop();
  return parts.join(path.includes("\\") && !path.includes("/") ? "\\" : "/");
}
