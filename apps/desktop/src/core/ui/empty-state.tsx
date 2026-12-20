/**
 * @module core/ui/empty-state
 * Ô thông báo khi chưa có dữ liệu (vd. thư viện trống). Trung lập domain.
 */
import type { ReactNode } from "react";
import { Icon, type IconName } from "./icon";

/** Thuộc tính của {@link EmptyState}. */
export interface EmptyStateProps {
  /** Dòng chính, ngắn. */
  title: string;
  /** Biểu tượng lớn phía trên (tuỳ chọn). */
  icon?: IconName;
  /** Nút hành động gợi ý (tuỳ chọn). */
  action?: ReactNode;
  /** Giải thích (tuỳ chọn). */
  children?: ReactNode;
}

/** Khối căn giữa báo trạng thái trống, kèm việc nên làm tiếp. */
export function EmptyState({ title, icon, action, children }: EmptyStateProps) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
      {icon ? <Icon name={icon} className="mb-2 h-10 w-10 text-neutral-600" /> : null}
      <p className="text-base font-medium text-neutral-100">{title}</p>
      {children ? (
        <div className="max-w-sm text-[13px] leading-5 text-neutral-400">{children}</div>
      ) : null}
      {action ? <div className="mt-3">{action}</div> : null}
    </div>
  );
}
