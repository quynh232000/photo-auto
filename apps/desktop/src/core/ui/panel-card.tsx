/**
 * @module core/ui/panel-card
 * Khối nội dung có tiêu đề, biểu tượng và mô tả ngắn (trang Cài đặt).
 */
import type { ReactNode } from "react";
import { Icon, type IconName } from "./icon";

/** Thuộc tính của {@link PanelCard}. */
export interface PanelCardProps {
  /** Biểu tượng đầu khối. */
  icon: IconName;
  /** Tiêu đề. */
  title: string;
  /** Một câu nói khối này để làm gì. */
  description: string;
  /** Nội dung. */
  children?: ReactNode;
}

/** Khối hai cột: tiêu đề + mô tả bên trái, nội dung bên phải (xếp dọc khi hẹp). */
export function PanelCard({ icon, title, description, children }: PanelCardProps) {
  return (
    <section className="grid gap-x-10 gap-y-4 border-b border-neutral-800 py-7 first:pt-0 last:border-0 lg:grid-cols-[240px_minmax(0,1fr)]">
      <div>
        <h2 className="flex items-center gap-2 text-[15px] font-semibold text-neutral-100">
          <Icon name={icon} className="text-lamp-400 h-4 w-4" />
          {title}
        </h2>
        <p className="mt-1.5 text-[13px] leading-5 text-neutral-400">{description}</p>
      </div>
      <div className="bg-panel rounded-lg p-5">{children}</div>
    </section>
  );
}
