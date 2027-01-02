/**
 * @module modules/library/components/face-overlay
 * Khung khuôn mặt vẽ đè lên ảnh xem lớn. Đặt trong phần tử cha `relative` có đúng kích thước hình:
 * toạ độ mặt đã chuẩn hoá 0..1 nên dùng thẳng phần trăm. Mặt có kết quả mắt tin được thì ghi mức
 * khép mắt (phần trăm, mắt mở hơn trong hai mắt) dưới khung.
 */
import type { Face } from "../types";

/** Thuộc tính của {@link FaceOverlay}. */
export interface FaceOverlayProps {
  /** Các khuôn mặt cần vẽ. */
  faces: Face[];
}

/** Đổi tỉ lệ 0..1 thành phần trăm CSS. */
const pct = (v: number) => `${v * 100}%`;

/** `presence` tối thiểu để hiện mức khép mắt (khớp `MIN_PRESENCE` ở `pa-culling`). */
const MIN_PRESENCE = 0.5;

/** Mức khép mắt 0..100 của mặt, `null` khi không có hoặc không tin được. */
function closurePct(f: Face): number | null {
  if (!f.eyes || f.eyes.presence < MIN_PRESENCE) return null;
  return Math.round(Math.min(f.eyes.blink[0], f.eyes.blink[1]) * 100);
}

/** Lớp phủ không bắt chuột, mỗi mặt một khung. */
export function FaceOverlay({ faces }: FaceOverlayProps) {
  return (
    <div className="pointer-events-none absolute inset-0 overflow-hidden">
      {faces.map((f) => {
        const [x, y, w, h] = f.bbox;
        const closure = closurePct(f);
        return (
          <div
            key={f.bbox.join(",")}
            className="border-lamp-400 absolute rounded-sm border shadow-[0_0_0_1px_rgba(0,0,0,0.5)]"
            style={{ left: pct(x), top: pct(y), width: pct(w), height: pct(h) }}
          >
            {closure !== null && (
              <span className="absolute top-full left-0 mt-0.5 rounded-sm bg-black/60 px-1 text-[10px] text-white tabular-nums">
                khép mắt {closure}%
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}
