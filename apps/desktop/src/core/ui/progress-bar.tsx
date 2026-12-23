/**
 * @module core/ui/progress-bar
 * Thanh tiến độ mảnh đứng cạnh một dòng chữ. Chữ mang con số, nên thanh ẩn với trình đọc màn hình.
 */

/** Thuộc tính của {@link ProgressBar}. */
export interface ProgressBarProps {
  /** Phần đã xong, 0..1. */
  value: number;
  /** Lớp Tailwind đặt bề rộng, vd. `w-32`. */
  className?: string;
}

/** Thanh tiến độ cao 4 px. */
export function ProgressBar({ value, className = "w-32" }: ProgressBarProps) {
  return (
    <span
      aria-hidden="true"
      className={`block h-1 overflow-hidden rounded-full bg-neutral-700 ${className}`}
    >
      <span
        className="bg-lamp-400 block h-full transition-all"
        style={{ width: `${Math.round(value * 100)}%` }}
      />
    </span>
  );
}
