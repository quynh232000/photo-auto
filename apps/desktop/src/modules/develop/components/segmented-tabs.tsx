/**
 * @module modules/develop/components/segmented-tabs
 * Hàng nút chọn một, trải hết bề ngang của mục (Đường cong sáng tối, Từng màu).
 */

/** Một nút của {@link SegmentedTabs}. */
export interface SegmentedTab<T extends string> {
  /** Giá trị của nút. */
  value: T;
  /** Chữ trên nút. */
  label: string;
  /** Giải thích khi rê chuột. */
  title?: string;
  /** Màu của chấm trước chữ; thiếu thì không có chấm. */
  color?: string;
  /** Phần của nút này đã có chỉnh sửa: chấm tô đặc thay vì để rỗng. */
  modified?: boolean;
}

/** Thuộc tính của {@link SegmentedTabs}. */
export interface SegmentedTabsProps<T extends string> {
  /** Giá trị đang chọn. */
  value: T;
  /** Gọi khi bấm một nút. */
  onChange: (value: T) => void;
  /** Các nút, từ trái sang. */
  options: ReadonlyArray<SegmentedTab<T>>;
}

/** Hàng nút chọn một. */
export function SegmentedTabs<T extends string>({
  value,
  onChange,
  options,
}: SegmentedTabsProps<T>) {
  return (
    <div className="bg-well flex rounded-md p-0.5">
      {options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          aria-pressed={value === opt.value}
          title={opt.title}
          onClick={() => onChange(opt.value)}
          className={`flex flex-auto items-center justify-center gap-1.5 rounded-[5px] py-1 text-[12px] font-medium whitespace-nowrap transition-colors ${
            value === opt.value
              ? "bg-neutral-700/80 text-neutral-100"
              : "text-neutral-500 hover:text-neutral-300"
          }`}
        >
          {opt.color ? (
            <span
              className="h-[7px] w-[7px] rounded-full border-[1.5px]"
              style={{
                borderColor: opt.color,
                background: opt.modified ? opt.color : undefined,
              }}
            />
          ) : null}
          {opt.label}
        </button>
      ))}
    </div>
  );
}
