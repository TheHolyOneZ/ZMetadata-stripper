import { forwardRef } from "react";
import type { ButtonHTMLAttributes, ReactNode } from "react";

type Variant = "primary" | "secondary" | "quiet" | "ghost" | "danger";
type Size = "sm" | "md" | "lg";

const BASE =
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap font-[550] select-none transition-[background-color,color,box-shadow,filter] duration-(--dur-quick) ease-settle disabled:opacity-45 disabled:pointer-events-none";

const VARIANT: Record<Variant, string> = {
  primary:
    "bg-mark text-mark-ink shadow-[inset_0_-1px_0_rgb(0_0_0/0.16),inset_0_1px_0_rgb(255_255_255/0.3)] hover:brightness-[1.05] active:brightness-[0.96]",
  secondary: "bg-raised text-text-1 shadow-control hover:bg-[color-mix(in_oklab,var(--raised),var(--text-1)_5%)] active:bg-[color-mix(in_oklab,var(--raised),var(--text-1)_9%)]",
  quiet: "text-text-2 hover:bg-hover hover:text-text-1 active:bg-press",
  ghost: "text-text-3 hover:text-text-1",
  danger: "text-danger hover:bg-danger-soft active:bg-press",
};

const SIZE: Record<Size, string> = {
  sm: "h-7 px-2.5 text-xs rounded-sm",
  md: "h-8 px-3 text-sm rounded-sm",
  lg: "h-10 px-4 text-sm rounded-md",
};

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  icon?: ReactNode;
  kbd?: string;
}

export const Button = forwardRef<HTMLButtonElement, Props>(function Button(
  { variant = "secondary", size = "md", icon, kbd, className = "", children, type = "button", ...rest },
  ref,
) {
  return (
    <button ref={ref} type={type} className={`${BASE} ${VARIANT[variant]} ${SIZE[size]} ${className}`} {...rest}>
      {icon}
      {children}
      {kbd && <span className={`kbd ml-1 ${variant === "primary" ? "kbd-on-mark" : ""}`}>{kbd}</span>}
    </button>
  );
});

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  size?: "sm" | "md";
}

export function IconButton({ label, size = "md", className = "", children, type = "button", ...rest }: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      title={label}
      className={`inline-flex items-center justify-center rounded-sm text-text-3 hover:bg-hover hover:text-text-1 active:bg-press transition-[background-color,color] duration-(--dur-quick) ease-settle disabled:opacity-45 disabled:pointer-events-none ${size === "sm" ? "size-6" : "size-8"} ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <span className="kbd">{children}</span>;
}
