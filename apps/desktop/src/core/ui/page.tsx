/**
 * @module core/ui/page
 * Khung trang chung: tiêu đề + vùng nội dung cuộn được. Trung lập domain.
 */
import type { ReactNode } from "react";

/** Thuộc tính của {@link Page}. */
export interface PageProps {
  /** Tiêu đề hiển thị ở đầu trang. */
  title: string;
  /** Nội dung trang. */
  children?: ReactNode;
}

/** Trang có tiêu đề lớn, nội dung rộng tối đa 960 px và cuộn dọc. */
export function Page({ title, children }: PageProps) {
  return (
    <section className="h-full overflow-auto px-8 py-8">
      <div className="mx-auto max-w-[960px]">
        <h1 className="mb-8 text-2xl font-semibold text-neutral-50">{title}</h1>
        <div>{children}</div>
      </div>
    </section>
  );
}
