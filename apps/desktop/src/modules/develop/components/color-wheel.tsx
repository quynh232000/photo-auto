/**
 * @module modules/develop/components/color-wheel
 * Vòng màu: hướng của núm là màu, càng xa tâm càng đậm. Dùng ở mục Màu vùng tối, vùng sáng.
 *
 * Khoảng cách từ tâm tỉ lệ với căn bậc hai của độ đậm, vì người ta hay dùng mức 5–30: với vòng nhỏ thì phần đó phải
 * chiếm nhiều chỗ mới kéo chính xác được.
 */
import { type PointerEvent, useRef } from "react";

/** Thuộc tính của {@link ColorWheel}. */
export interface ColorWheelProps {
  /** Tên vùng mà vòng này chỉnh, cho trình đọc màn hình. */
  label: string;
  /** Màu (độ, 0..360): 0 đỏ ở bên phải, tăng theo ngược chiều kim đồng hồ. */
  hue: number;
  /** Đậm nhạt (0..100). */
  saturation: number;
  /** Vùng này đang được chọn. */
  selected: boolean;
  /** Khi nhấn vào vòng, trước khi màu đổi. */
  onSelect: () => void;
  /** Gọi trước `onChange` đầu tiên của một lần kéo, dùng để ghi một mốc Undo. */
  onCommitStart: () => void;
  /** Gọi liên tục khi kéo. */
  onChange: (hue: number, saturation: number) => void;
  /** Khi nhấp đúp. */
  onReset: () => void;
}

/** Nhấn cách núm chừng này (px) là nắm lấy núm, nó không nhảy tới con trỏ. */
const GRAB_PX = 7;

/** Màu của một góc trên vòng màu, dịu hơn màu rực nhất để hợp với nền xám của app. */
export const hueColor = (hue: number) => `hsl(${hue} 68% 50%)`;

/** Nền của vòng: xám ở tâm, rõ màu dần ra mép. */
const WHEEL = `radial-gradient(closest-side, #808080, rgb(128 128 128 / 0.15)), conic-gradient(from 90deg, ${[
  360, 300, 240, 180, 120, 60, 0,
]
  .map(hueColor)
  .join(", ")})`;

/** Vòng màu kéo được. Chỉnh bằng bàn phím thì dùng các thanh trượt đi kèm. */
export function ColorWheel({
  label,
  hue,
  saturation,
  selected,
  onSelect,
  onCommitStart,
  onChange,
  onReset,
}: ColorWheelProps) {
  /** Từ con trỏ tới núm lúc bắt đầu kéo (px); `null` khi không kéo. */
  const grab = useRef<{ x: number; y: number } | null>(null);

  const distance = Math.sqrt(saturation / 100);
  const angle = (hue * Math.PI) / 180;
  const [x, y] = [distance * Math.cos(angle), -distance * Math.sin(angle)];

  const pick = (e: PointerEvent<HTMLDivElement>) => {
    if (!grab.current) return;
    const box = e.currentTarget.getBoundingClientRect();
    const dx = ((e.clientX + grab.current.x - box.left) / box.width) * 2 - 1;
    const dy = ((e.clientY + grab.current.y - box.top) / box.height) * 2 - 1;
    const s = Math.round(Math.min(1, dx * dx + dy * dy) * 100);
    // Ở tâm thì không có màu nào để nhớ.
    const h = s === 0 ? 0 : (Math.round((Math.atan2(-dy, dx) * 180) / Math.PI) + 360) % 360;
    if (h !== hue || s !== saturation) onChange(h, s);
  };

  return (
    <div
      role="img"
      aria-label={`${label}: màu ${hue}°, đậm ${saturation}`}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        onSelect();
        onCommitStart();
        const box = e.currentTarget.getBoundingClientRect();
        const toPuck = {
          x: box.left + ((x + 1) / 2) * box.width - e.clientX,
          y: box.top + ((y + 1) / 2) * box.height - e.clientY,
        };
        grab.current = Math.hypot(toPuck.x, toPuck.y) <= GRAB_PX ? toPuck : { x: 0, y: 0 };
        pick(e);
      }}
      onPointerMove={pick}
      onPointerUp={() => {
        grab.current = null;
      }}
      onPointerCancel={() => {
        grab.current = null;
      }}
      onDoubleClick={onReset}
      className={`relative aspect-square w-full touch-none rounded-full ring-offset-2 ring-offset-[var(--color-panel)] transition-shadow ${
        selected ? "ring-lamp-400 ring-2" : "ring-neutral-500 hover:ring-1"
      }`}
      style={{ background: WHEEL }}
    >
      <span
        className="pointer-events-none absolute h-3 w-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_3px_rgb(0_0_0/0.8)]"
        style={{
          left: `${(x + 1) * 50}%`,
          top: `${(y + 1) * 50}%`,
          background: saturation > 0 ? hueColor(hue) : undefined,
        }}
      />
    </div>
  );
}
