/**
 * @module core/ui/slider-row
 * Một hàng thanh trượt kiểu ứng dụng chỉnh ảnh chuyên nghiệp: nhãn bên trái, giá trị bên phải,
 * thanh kéo bên dưới. Có thể tô dải màu cho thanh (nhiệt độ, tint, HSL) hoặc tô phần lệch so với
 * gốc.
 *
 * - Nhấp đúp vào nhãn hoặc thanh kéo để đặt về mặc định.
 * - Nhấp vào giá trị để gõ số: `Enter` nhận, `Tab` nhận rồi sang ô của thanh kế tiếp, `Esc` bỏ, `↑` / `↓` tăng
 *   giảm một bước (giữ `Shift` là mười bước).
 * - Thả chuột thì thanh nhả focus, để phím mũi tên trở lại việc của màn đang mở (vd. sang ảnh kế). Thanh được
 *   chọn bằng phím `Tab` vẫn chỉnh được bằng mũi tên.
 */
import { type KeyboardEvent, useEffect, useRef, useState } from "react";

/** Cách đổi số cho thanh có `value` khác con số người dùng thấy, vd. thanh chạy theo log₂ của Kelvin. */
export interface SliderUnit {
  /** Con số người dùng thấy (hiện dạng số nguyên trong ô gõ). */
  show: (value: number) => number;
  /** Đổi số vừa gõ về giá trị của thanh; không cần kẹp vào `min`..`max`. */
  read: (typed: number) => number;
  /** Một bước của phím `↑` / `↓`, theo con số người dùng thấy (mặc định 1). */
  step?: number;
}

/** Thanh có `value` từ 0 tới 1 nhưng người dùng thấy phần trăm. */
export const PERCENT: SliderUnit = {
  show: (value) => value * 100,
  read: (typed) => Math.round(typed) / 100,
};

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
  /** Chuỗi giá trị hiển thị (mặc định `value` làm tròn; thanh có cả hai chiều thì thêm dấu `+` khi dương). */
  display?: string;
  /** Cách đổi số khi gõ; thiếu thì số gõ vào chính là `value`, làm tròn theo `step`. */
  unit?: SliderUnit;
  /** Giá trị gốc để tô phần lệch (mặc định 0 nếu `min < 0`, ngược lại `min`). */
  origin?: number;
  /** CSS gradient tô cả thanh (ví dụ xanh → vàng cho nhiệt độ). Khi có thì không tô phần lệch. */
  track?: string;
  /** Màu tô phần lệch khi không có `track` (mặc định màu nhấn). */
  accent?: string;
  /** Gọi liên tục khi kéo, và một lần khi gõ xong một số. */
  onChange: (value: number) => void;
  /** Gọi khi nhấp đúp để đặt về mặc định. */
  onReset: () => void;
  /** Gọi trước `onChange` đầu tiên của một thao tác (kéo, giữ phím, gõ số), dùng để ghi một mốc Undo. */
  onCommitStart?: () => void;
  /** Gọi khi kết thúc một thao tác, dùng khi việc áp giá trị tốn thời gian. */
  onCommitEnd?: () => void;
  /** Giải thích ngắn, hiện khi rê chuột vào nhãn (kèm lời nhắc cách đặt lại). */
  hint?: string;
}

/** Lời nhắc cách đặt lại, luôn có trong tooltip của nhãn. */
const RESET_HINT = "Nhấp đúp để đặt lại";

/** Đánh dấu ô giá trị của mỗi thanh, để `Tab` tìm được ô kế tiếp. */
const VALUE_ATTRIBUTE = "data-slider-value";

/** Định dạng số có dấu: `+12`, `0`, `-8`. */
function signed(value: number): string {
  const v = Math.round(value);
  return v > 0 ? `+${v}` : `${v}`;
}

/** Số chữ số thập phân vừa đủ cho một bước nhảy. */
function decimalsOf(step: number): number {
  if (step >= 1) return 0;
  return step >= 0.1 ? 1 : 2;
}

/**
 * Đọc số trong chuỗi người dùng gõ: nhận dấu phẩy lẫn dấu chấm thập phân, bỏ qua khoảng trắng và đơn vị.
 * @returns `null` khi trong chuỗi không có số
 */
function parseTyped(text: string): number | null {
  const plain = text.replace(/\s/g, "").replace(",", ".").replace("−", "-");
  const found = plain.match(/[-+]?(\d+\.?\d*|\.\d+)/);
  return found ? Number(found[0]) : null;
}

/**
 * Mở ô gõ số của thanh ngay sau (`1`) hoặc ngay trước (`-1`) ô `from`, theo thứ tự trên màn hình; bỏ qua thanh đang
 * khoá.
 */
function openNeighbour(from: HTMLElement, dir: 1 | -1): void {
  const all = [...document.querySelectorAll<HTMLElement>(`[${VALUE_ATTRIBUTE}]:not([inert] *)`)];
  const next = all[all.indexOf(from) + dir];
  next?.scrollIntoView({ block: "nearest" });
  next?.click();
}

/** Hàng thanh trượt có nhãn, giá trị và thanh kéo. */
export function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  display,
  unit,
  origin,
  track,
  accent = "var(--color-lamp-400)",
  onChange,
  onReset,
  onCommitStart,
  onCommitEnd,
  hint,
}: SliderRowProps) {
  const [typing, setTyping] = useState(false);
  const span = max - min;
  const pct = Math.min(100, Math.max(0, ((value - min) / span) * 100));
  const base = origin ?? (min < 0 ? 0 : min);
  const basePct = Math.min(100, Math.max(0, ((base - min) / span) * 100));
  const changed = Math.abs(value - base) > step / 2;

  const decimals = unit ? 0 : decimalsOf(step);
  const read = unit?.read ?? ((typed: number) => Number(typed.toFixed(decimals)));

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
        {typing ? (
          <ValueInput
            label={label}
            value={value}
            show={(v) => (unit?.show(v) ?? v).toFixed(decimals)}
            read={(typed) => Math.min(max, Math.max(min, read(typed)))}
            step={unit ? (unit.step ?? 1) : step}
            onCommitStart={onCommitStart}
            onChange={onChange}
            onCommitEnd={onCommitEnd}
            onClose={() => setTyping(false)}
          />
        ) : (
          <button
            type="button"
            title="Nhấp để gõ số"
            aria-label={`Gõ số cho ${label}`}
            onClick={() => setTyping(true)}
            className={`hover:bg-well -mr-1 min-w-[4em] cursor-text rounded px-1 text-right text-[12px] tabular-nums transition-colors ${
              changed ? "text-neutral-200" : "text-neutral-500"
            }`}
            {...{ [VALUE_ATTRIBUTE]: "" }}
          >
            {display ?? (min < 0 ? signed(value) : Math.round(value))}
          </button>
        )}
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
          onKeyDown={(e) => {
            // Giữ phím mũi tên là một thao tác, không phải mỗi lần lặp một mốc Undo.
            if (!e.repeat) onCommitStart?.();
          }}
          onPointerUp={(e) => {
            onCommitEnd?.();
            e.currentTarget.blur();
          }}
          onPointerCancel={onCommitEnd}
          onKeyUp={onCommitEnd}
          onDoubleClick={onReset}
          onChange={(e) => onChange(Number(e.target.value))}
          className="peer absolute inset-0 h-full w-full cursor-pointer opacity-0"
        />
        <div
          className="peer-focus-visible:outline-lamp-400 pointer-events-none absolute top-1/2 h-[11px] w-[11px] -translate-x-1/2 -translate-y-1/2 rounded-full border border-black/40 bg-neutral-300 shadow outline-offset-1 transition-colors group-hover/slider:bg-white peer-focus-visible:outline-2"
          style={{ left: `${pct}%` }}
        />
      </div>
    </div>
  );
}

/** Thuộc tính của {@link ValueInput}. */
interface ValueInputProps
  extends Pick<SliderRowProps, "label" | "value" | "onChange" | "onCommitStart" | "onCommitEnd"> {
  /** Viết một giá trị của thanh thành số trong ô. */
  show: (value: number) => string;
  /** Đổi số vừa gõ thành giá trị hợp lệ của thanh. */
  read: (typed: number) => number;
  /** Một bước của phím `↑` / `↓`, theo con số trong ô. */
  step: number;
  /** Đóng ô. */
  onClose: () => void;
}

/** Ô gõ số, đứng thay chỗ giá trị từ lúc nhấp vào tới khi gõ xong. */
function ValueInput({
  label,
  value,
  show,
  read,
  step,
  onChange,
  onCommitStart,
  onCommitEnd,
  onClose,
}: ValueInputProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(() => show(value));
  const edit = useRef({
    /** Giá trị lúc mở ô, để `Esc` trả lại. */
    opened: value,
    /** Giá trị đang áp. */
    applied: value,
    /** Chuỗi ứng với `applied`: còn nguyên chuỗi này thì người dùng chưa gõ gì, không áp số đã làm tròn. */
    shown: text,
    /** Đã báo `onCommitStart`. */
    started: false,
    /** Đã đóng: lần mất focus theo sau `Enter` hoặc `Esc` không áp thêm lần nữa. */
    closed: false,
  });

  useEffect(() => {
    inputRef.current?.focus();
    inputRef.current?.select();
  }, []);

  const apply = (next: number) => {
    const now = edit.current;
    if (next === now.applied) return;
    if (!now.started) onCommitStart?.();
    now.started = true;
    now.applied = next;
    onChange(next);
  };

  const close = (next: number) => {
    const now = edit.current;
    if (now.closed) return;
    now.closed = true;
    apply(next);
    if (now.started) onCommitEnd?.();
    onClose();
  };

  /** Nhận số trong ô; không đọc được số nào thì giữ giá trị đang có. */
  const accept = () => {
    const { applied, shown } = edit.current;
    const typed = text === shown ? null : parseTyped(text);
    close(typed === null ? applied : read(typed));
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    const now = edit.current;
    const arrow = { ArrowUp: 1, ArrowDown: -1 }[e.key];
    if (e.key === "Enter") accept();
    else if (e.key === "Escape") close(now.opened);
    else if (e.key === "Tab") {
      openNeighbour(e.currentTarget, e.shiftKey ? -1 : 1);
      accept();
    } else if (arrow) {
      const from = parseTyped(text) ?? Number(now.shown);
      apply(read(from + arrow * step * (e.shiftKey ? 10 : 1)));
      now.shown = show(now.applied);
      setText(now.shown);
    } else return;
    e.preventDefault();
  };

  return (
    <input
      ref={inputRef}
      type="text"
      inputMode="decimal"
      aria-label={label}
      value={text}
      onChange={(e) => setText(e.target.value)}
      onKeyDown={onKeyDown}
      onBlur={accept}
      className="bg-well -mr-1 h-5 w-[5em] rounded px-1 text-right text-[12px] text-neutral-100 tabular-nums select-text"
      {...{ [VALUE_ATTRIBUTE]: "" }}
    />
  );
}
