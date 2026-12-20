/**
 * @module core/ui/button
 * Nút bấm chung: có chữ ({@link Button}) và chỉ biểu tượng ({@link IconButton}).
 */
import type { ButtonHTMLAttributes } from "react";
import { Icon, type IconName } from "./icon";

const VARIANTS = {
  primary: "bg-lamp-400 text-neutral-950 hover:bg-lamp-300",
  secondary: "bg-raised text-neutral-100 hover:bg-neutral-700",
  ghost: "text-neutral-300 hover:bg-raised hover:text-neutral-100",
  danger: "text-red-300 hover:bg-red-950/60 hover:text-red-200",
} as const;

/** Thuộc tính của {@link Button}. */
export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Vai trò của nút. Mỗi màn chỉ nên có một `primary`: việc nên làm tiếp theo. */
  variant?: keyof typeof VARIANTS;
  /** Biểu tượng trước chữ. */
  icon?: IconName;
}

/** Nút có chữ, cao 32 px. */
export function Button({
  variant = "secondary",
  icon,
  className = "",
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      className={`inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-md px-3 text-[13px] font-medium whitespace-nowrap transition-colors disabled:pointer-events-none disabled:opacity-40 ${VARIANTS[variant]} ${className}`}
      {...rest}
    >
      {icon ? <Icon name={icon} /> : null}
      {children}
    </button>
  );
}

/** Thuộc tính của {@link IconButton}. */
export interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Biểu tượng. */
  icon: IconName;
  /** Tên nút: hiện khi rê chuột và cho trình đọc màn hình. */
  label: string;
}

/** Nút vuông 32 px chỉ có biểu tượng. */
export function IconButton({ icon, label, className = "", ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className={`hover:bg-raised inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-neutral-400 transition-colors hover:text-neutral-100 disabled:pointer-events-none disabled:opacity-30 ${className}`}
      {...rest}
    >
      <Icon name={icon} />
    </button>
  );
}
