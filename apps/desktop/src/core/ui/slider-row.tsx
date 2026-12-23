/**
 * @module core/ui/slider-row
 * Một hàng thanh trượt kiểu ứng dụng chỉnh ảnh chuyên nghiệp: nhãn bên trái, giá trị bên phải,
 * thanh kéo bên dưới. Có thể tô dải màu cho thanh (nhiệt độ, tint, HSL) hoặc tô phần lệch so với
 * gốc. Nhấp đúp vào nhãn hoặc giá trị để đặt về mặc định.
 */

/** Thuộc tính của {@link SliderRow}. */
export interface SliderRowProps {
  /** Nhãn hiển thị. */
  label: string;
  /** Giá trị hiện tại (cùng đơn vị với `min`/`max`). */
  value: number;
  /** Giới hạn dưới. */
  min: number;
  /** Giới hạn trên. */
  max: number;
  /** Bước nhảy (mặc định 1). */
  step?: number;
  /** Chuỗi giá trị hiển thị (mặc định `value` làm tròn, có dấu `+` khi dương). */
  display?: string;
  /** Giá trị gốc để tô phần lệch (mặc định 0 nếu `min < 0`, ngược lại `min`). */
  origin?: number;
  /** CSS gradient tô cả thanh (ví dụ xanh → vàng cho nhiệt độ). Khi có thì không tô phần lệch. */
  track?: string;
  /** Màu tô phần lệch khi không có `track` (mặc định xanh trời). */
  accent?: string;
  /** Gọi liên tục khi kéo. */
  onChange: (value: number) => void;
  /** Gọi khi nhấp đúp để đặt về mặc định. */
  onReset: () => void;
  /** Gọi khi bắt đầu một thao tác (nhấn chuột hoặc phím), dùng để ghi một mốc Undo. */
  onCommitStart?: () => void;
  /** Gọi khi kết thúc một thao tác (thả chuột hoặc phím), dùng khi việc áp giá trị tốn thời gian. */
  onCommitEnd?: () => void;
  /** Giải thích ngắn, hiện khi rê chuột vào nhãn (mặc định nhắc cách đặt lại). */
  hint?: string;
  /**
   * Thả chuột thì nhả luôn focus, cho những màn dùng phím mũi tên vào việc khác. Thanh được chọn bằng
   * phím `Tab` vẫn chỉnh được bằng mũi tên.
   */
  blurOnRelease?: boolean;
}

/** Lời nhắc cách đặt lại, luôn có trong tooltip. */
const RESET_HINT = "Nhấp đúp để đặt lại";

/** Định dạng số có dấu: `+12`, `0`, `-8`. */
function signed(value: number): string {
  const v = Math.round(value);
  return v > 0 ? `+${v}` : `${v}`;
}

/** Hàng thanh trượt có nhãn, giá trị và thanh kéo. */
export function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  display,
  origin,
  track,
  accent = "var(--color-lamp-400)",
  onChange,
  onReset,
  onCommitStart,
  onCommitEnd,
  hint,
  blurOnRelease = false,
}: SliderRowProps) {
  const span = max - min;
  const pct = Math.min(100, Math.max(0, ((value - min) / span) * 100));
  const base = origin ?? (min < 0 ? 0 : min);
  const basePct = Math.min(100, Math.max(0, ((base - min) / span) * 100));
  const changed = Math.abs(value - base) > step / 2;

  return (
    <div className="group/slider flex flex-col">
      <div className="flex items-center justify-between text-[12.5px] leading-5">
        <button
          type="button"
          title={hint ? `${hint}\n${RESET_HINT}` : RESET_HINT}
          onDoubleClick={onReset}
          className={`truncate text-left transition-colors ${
            changed ? "text-neutral-200" : "text-neutral-400"
          } group-hover/slider:text-neutral-100`}
        >
          {label}
        </button>
        <button
          type="button"
          title={RESET_HINT}
          onDoubleClick={onReset}
          className={`min-w-[3.5em] text-right text-[12px] tabular-nums ${
            changed ? "text-neutral-200" : "text-neutral-500"
          }`}
        >
          {display ?? signed(value)}
        </button>
      </div>
      <div className="relative h-4">
        <div
          className="absolute top-1/2 h-[3px] w-full -translate-y-1/2 rounded-full"
          style={{ background: track ?? "#383838", opacity: track ? 0.85 : 1 }}
        />
        {!track && changed && (
          <div
            className="absolute top-1/2 h-[3px] -translate-y-1/2 rounded-full"
            style={{
              left: `${Math.min(basePct, pct)}%`,
              width: `${Math.abs(pct - basePct)}%`,
              background: accent,
            }}
          />
        )}
        <input
          type="range"
          aria-label={label}
          aria-valuetext={display}
          min={min}
          max={max}
          step={step}
          value={value}
          onPointerDown={onCommitStart}
          onKeyDown={onCommitStart}
          onPointerUp={(e) => {
            onCommitEnd?.();
            if (blurOnRelease) e.currentTarget.blur();
          }}
          onPointerCancel={onCommitEnd}
          onKeyUp={onCommitEnd}
          onChange={(e) => onChange(Number(e.target.value))}
          className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        />
        <div
          className="pointer-events-none absolute top-1/2 h-[11px] w-[11px] -translate-x-1/2 -translate-y-1/2 rounded-full border border-black/40 bg-neutral-300 shadow transition-colors group-hover/slider:bg-white"
          style={{ left: `${pct}%` }}
        />
      </div>
    </div>
  );
}
