/**
 * @module modules/develop/lib/waist-geometry
 * Hình học của công cụ Bóp eo (thuần hàm): đổi đường eo giữa recipe và ảnh làm việc, vẽ vùng ảnh hưởng.
 *
 * Đường eo lưu theo tỉ lệ ảnh **đã xoay theo EXIF, chưa cắt**. Các hàm ở đây làm việc với px ảnh làm việc.
 */
import type { WaistOp } from "@photo-auto/gl-pipeline";
import type { Size } from "./crop-geometry";
import type { Point } from "./retouch-geometry";

/** Hai mép eo (px ảnh làm việc). */
export interface Line {
  readonly from: Point;
  readonly to: Point;
}

/** Mức bóp của đường vừa kẻ: thấy được nhưng vẫn tự nhiên. */
export const DEFAULT_AMOUNT = 40;
/** Tầm ảnh hưởng của đường vừa kẻ, theo tỉ lệ độ dài đường eo; khớp mặc định của `WaistOp` ở Rust. */
export const DEFAULT_REACH = 0.8;
/** Khoảng chỉnh được của tầm ảnh hưởng. */
export const REACH_RANGE = { min: 0.4, max: 1.6 } as const;
/** Đường ngắn hơn chừng này (px màn hình) là bấm nhầm, không phải kẻ. */
export const MIN_LINE = 16;

const round = (v: number) => Math.round(v * 1e5) / 1e5;

/** Độ dài đường eo (px). */
export const lengthOf = ({ from, to }: Line) => Math.hypot(to[0] - from[0], to[1] - from[1]);

/** Điểm giữa đường eo (px). */
export const middleOf = ({ from, to }: Line): Point => [
  (from[0] + to[0]) / 2,
  (from[1] + to[1]) / 2,
];

/** Đường eo đã lưu, đổi về px ảnh làm việc. */
export const lineOf = ({ from, to }: WaistOp, { width, height }: Size): Line => ({
  from: [from[0] * width, from[1] * height],
  to: [to[0] * width, to[1] * height],
});

/** Đường eo ở dạng lưu trong recipe. */
export const toStored = ({ from, to }: Line, size: Size): Pick<WaistOp, "from" | "to"> => ({
  from: [round(from[0] / size.width), round(from[1] / size.height)],
  to: [round(to[0] / size.width), round(to[1] / size.height)],
});

/** Dời cả đường đi `(dx, dy)` px, giữ trong ảnh. */
export function moveLine({ from, to }: Line, dx: number, dy: number, size: Size): Line {
  const limit = (d: number, a: number, b: number, max: number) =>
    Math.min(max - Math.max(a, b), Math.max(-Math.min(a, b), d));
  const x = limit(dx, from[0], to[0], size.width);
  const y = limit(dy, from[1], to[1], size.height);
  return { from: [from[0] + x, from[1] + y], to: [to[0] + x, to[1] + y] };
}

/**
 * Đường SVG của hai mép thân trong vùng ảnh hưởng, cong vào ở eo: gợi ý chỗ nào sẽ thon lại.
 * @param reach tầm ảnh hưởng, theo tỉ lệ độ dài đường eo
 */
export function outlineOf(line: Line, reach: number): string {
  const length = lengthOf(line);
  if (length === 0) return "";
  const u: Point = [(line.to[0] - line.from[0]) / length, (line.to[1] - line.from[1]) / length];
  const far = reach * length;
  const flare = length * 0.12;
  const at = ([x, y]: Point, along: number, down: number) =>
    `${(x + u[0] * along - u[1] * down).toFixed(1)} ${(y + u[1] * along + u[0] * down).toFixed(1)}`;
  const side = (p: Point, out: number) =>
    `M${at(p, out, -far)}C${at(p, out, -far / 2)} ${at(p, 0, -far / 3)} ${at(p, 0, 0)}` +
    `C${at(p, 0, far / 3)} ${at(p, out, far / 2)} ${at(p, out, far)}`;
  return side(line.from, -flare) + side(line.to, flare);
}
