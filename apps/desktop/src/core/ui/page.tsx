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

/** Trang có tiêu đề và vùng nội dung cuộn dọc. */
export function Page({ title, children }: PageProps) {
  return (
    <section className="flex h-full flex-col">
      <header className="border-b border-neutral-800 px-6 py-4">
        <h1 className="text-lg font-medium">{title}</h1>
      </header>
      <div className="flex-1 overflow-auto p-6">{children}</div>
    </section>
  );
}
