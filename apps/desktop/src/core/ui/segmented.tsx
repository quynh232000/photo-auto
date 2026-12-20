/**
 * @module core/ui/segmented
 * Nhóm nút chọn một trong vài giá trị, tuỳ chọn có số đếm.
 */

/** Thuộc tính của {@link Segmented}. */
export interface SegmentedProps<T extends string> {
  /** Giá trị đang chọn. */
  value: T;
  /** Gọi khi chọn giá trị khác. */
  onChange: (value: T) => void;
  /** Các lựa chọn; `count` hiện mờ sau nhãn. */
  options: ReadonlyArray<{ value: T; label: string; count?: number; title?: string }>;
}

/** Nhóm nút chọn một. */
export function Segmented<T extends string>({ value, onChange, options }: SegmentedProps<T>) {
  return (
    <div className="bg-well inline-flex rounded-md p-0.5">
      {options.map((opt) => {
        const on = value === opt.value;
        return (
          <button
            key={opt.value}
            type="button"
            aria-pressed={on}
            title={opt.title}
            onClick={() => onChange(opt.value)}
            className={`rounded-[5px] px-2.5 py-1 text-[13px] whitespace-nowrap transition-colors ${
              on ? "bg-neutral-700 text-neutral-50" : "text-neutral-400 hover:text-neutral-100"
            }`}
          >
            {opt.label}
            {opt.count !== undefined ? (
              <span
                className={`ml-1.5 text-[11px] tabular-nums ${on ? "text-neutral-300" : "text-neutral-500"}`}
              >
                {opt.count.toLocaleString("vi-VN")}
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
