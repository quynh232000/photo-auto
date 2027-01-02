/**
 * @module modules/develop/components/collapsible-section
 * Khung mục thu gọn dùng chung cho hai panel của Develop: tiêu đề có chevron, nút "đặt lại mục"
 * hiện khi rê chuột (tuỳ chọn), rồi nút phụ sát mép phải (tuỳ chọn, xem `section-header`). Mục có `id` thì app nhớ đang mở hay đóng.
 */
import { type ReactNode, useState } from "react";

/** Nơi nhớ mục nào đang mở, theo `id`. */
const STORAGE_KEY = "pa.develop.sections.v1";

/** Trạng thái đã nhớ; rỗng khi chưa có hoặc không đọc được. */
function savedStates(): Record<string, boolean> {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
  } catch {
    return {};
  }
}

/** Thuộc tính của {@link CollapsibleSection}. */
export interface CollapsibleSectionProps {
  /** Khoá để nhớ trạng thái mở, đóng giữa các lần dùng app; thiếu thì không nhớ. */
  id?: string;
  /** Tiêu đề hiển thị trên thanh tiêu đề. */
  title: string;
  /** Mở ra mặc định hay thu gọn (mặc định mở). */
  defaultOpen?: boolean;
  /** Nội dung bên trong. */
  children: ReactNode;
  /** Nội dung bổ sung ở bên phải tiêu đề (nút phụ, số đếm). */
  trailing?: ReactNode;
  /** Khi có: hiện nút đặt lại toàn bộ thông số của mục này. */
  onReset?: () => void;
  /** `true` khi mục đã có chỉnh sửa (tô sáng tiêu đề, bật nút đặt lại). */
  modified?: boolean;
}

/** Mục thu gọn được trong panel trái/phải của Develop. */
export function CollapsibleSection({
  id,
  title,
  defaultOpen = true,
  children,
  trailing,
  onReset,
  modified = false,
}: CollapsibleSectionProps) {
  const [open, setOpen] = useState(() => (id ? savedStates()[id] : undefined) ?? defaultOpen);
  const toggle = () => {
    setOpen(!open);
    if (!id) return;
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...savedStates(), [id]: !open }));
    } catch {
      // Không ghi được thì lần sau về mặc định.
    }
  };

  return (
    <section className="group/section border-b border-neutral-800/70">
      <div className="flex items-center pr-3">
        <button
          type="button"
          aria-expanded={open}
          onClick={toggle}
          className="flex min-w-0 flex-1 items-center gap-2 py-2.5 pl-3 text-left text-[12.5px] font-semibold transition-colors hover:text-neutral-100"
        >
          <svg
            className={`h-2.5 w-2.5 shrink-0 text-neutral-500 transition-transform duration-150 ${open ? "rotate-90" : ""}`}
            viewBox="0 0 12 12"
            fill="currentColor"
            aria-hidden="true"
          >
            <path d="M4 1.5L9.5 6L4 10.5V1.5Z" />
          </svg>
          <span className={`truncate ${modified ? "text-neutral-200" : "text-neutral-400"}`}>
            {title}
          </span>
          {modified && <span className="bg-lamp-400 h-1 w-1 shrink-0 rounded-full" />}
        </button>
        {onReset && (
          <button
            type="button"
            title={`Đặt lại ${title}`}
            disabled={!modified}
            onClick={onReset}
            className="ml-1 flex h-5 w-5 shrink-0 items-center justify-center rounded text-neutral-500 opacity-0 transition-opacity group-hover/section:opacity-100 hover:bg-neutral-800 hover:text-neutral-200 disabled:pointer-events-none disabled:opacity-0"
          >
            <svg
              className="h-3 w-3"
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.6"
              aria-hidden="true"
            >
              <path d="M3 8a5 5 0 1 0 1.5-3.5" />
              <path d="M3 2.5V5h2.5" />
            </svg>
          </button>
        )}
        {trailing && <div className="ml-1 flex shrink-0 items-center gap-2">{trailing}</div>}
      </div>
      {open && <div className="px-3 pb-3">{children}</div>}
    </section>
  );
}
