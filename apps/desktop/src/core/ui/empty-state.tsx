/**
 * @module core/ui/empty-state
 * Ô thông báo khi chưa có dữ liệu (vd. thư viện trống). Trung lập domain.
 */
import type { ReactNode } from "react";

/** Thuộc tính của {@link EmptyState}. */
export interface EmptyStateProps {
  /** Dòng chính, ngắn. */
  title: string;
  /** Giải thích hoặc hành động gợi ý (tuỳ chọn). */
  children?: ReactNode;
}

/** Khối căn giữa báo trạng thái trống. */
export function EmptyState({ title, children }: EmptyStateProps) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 text-center text-neutral-400">
      <p className="text-base text-neutral-300">{title}</p>
      {children ? <div className="text-sm">{children}</div> : null}
    </div>
  );
}
