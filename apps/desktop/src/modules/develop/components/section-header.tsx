/**
 * @module modules/develop/components/section-header
 * Hai thứ đặt ở bên phải thanh tiêu đề của một mục (`trailing` của `CollapsibleSection`): nút chỉnh nhanh và dòng báo
 * đang làm việc. Dùng chung để các mục trông giống nhau; thanh nhóm ảnh trên filmstrip cũng dùng nút này.
 */
import type { ReactNode } from "react";
import { Icon, type IconName } from "@/core/ui";

/** Thuộc tính của {@link QuickButton}. */
export interface QuickButtonProps {
  /** Biểu tượng trước chữ. */
  icon: IconName;
  /** Đang bật hay không (mặc định tắt). */
  active?: boolean;
  /** Không cho bấm. */
  disabled: boolean;
  /** Giải thích khi rê chuột. */
  title: string;
  /** Khi bấm. */
  onClick: () => void;
  /** Chữ trên nút. */
  children: ReactNode;
}

/** Nút nhỏ trên thanh tiêu đề của một mục hoặc trên filmstrip, cho cách chỉnh nhanh. */
export function QuickButton({
  icon,
  active = false,
  disabled,
  title,
  onClick,
  children,
}: QuickButtonProps) {
  return (
    <button
      type="button"
      aria-pressed={active}
      disabled={disabled}
      title={title}
      onClick={onClick}
      className={`flex shrink-0 items-center gap-1.5 rounded-md px-2 py-1 text-[12px] whitespace-nowrap transition-colors disabled:opacity-40 ${
        active
          ? "bg-lamp-500/15 text-lamp-300"
          : "bg-neutral-800/70 text-neutral-300 enabled:hover:bg-neutral-700/70 enabled:hover:text-neutral-100"
      }`}
    >
      <Icon name={icon} className="h-3.5 w-3.5" />
      {children}
    </button>
  );
}

/**
 * Báo đang làm việc, trên thanh tiêu đề để các mục bên dưới không bị đẩy đi. Hiện chậm một nhịp để không nháy.
 * Chữ luôn nằm trên một dòng: giữ ngắn, nhất là khi cạnh đó còn nút.
 */
export function Working({ children = "Đang xoá…" }: { children?: string }) {
  return (
    <span
      role="status"
      className="flex shrink-0 items-center gap-1.5 text-[11.5px] leading-4 whitespace-nowrap text-neutral-400 transition-opacity delay-150 duration-150 starting:opacity-0"
    >
      <span className="border-t-lamp-500 h-3 w-3 shrink-0 animate-spin rounded-full border-2 border-neutral-700" />
      {children}
    </span>
  );
}
