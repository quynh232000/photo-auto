/**
 * @module gl-pipeline/crop
 * Hình học vùng cắt/xoay (`EditRecipe.crop`) dùng chung cho WebGL2 và khớp 1-1 với
 * `crates/pa-render/src/crop.rs`.
 *
 * Quy ước (toạ độ ảnh đã xoay theo EXIF, trục y hướng xuống, đơn vị pixel):
 * - Tâm vùng cắt `pc = ((x + w/2)·W, (y + h/2)·H)`; kích thước theo trục riêng của khung cắt
 *   `cw = w·W`, `ch = h·H`.
 * - `angle` (độ, dương = ảnh quay **theo chiều kim đồng hồ** trong ảnh xuất). Điểm ảnh xuất
 *   lệch `d` so với tâm khung lấy mẫu tại `p = pc + R(−angle)·d`, với
 *   `R(−θ) = [[cos θ, sin θ], [−sin θ, cos θ]]`.
 * - Góc bội 90° là xoay ảnh vuông góc (nút xoay trái/phải); phần lẻ ±45° là căn thẳng.
 */
import type { CropRect } from "./types";

/** Vùng cắt phủ toàn ảnh, không xoay. */
export const FULL_CROP: Readonly<CropRect> = Object.freeze({ x: 0, y: 0, w: 1, h: 1, angle: 0 });

const EPS = 1e-5;

/** `true` nếu không có vùng cắt hoặc vùng cắt phủ toàn ảnh, không xoay (bỏ qua được). */
export function isIdentityCrop(crop: CropRect | null | undefined): boolean {
  if (!crop) return true;
  const turns = crop.angle / 360;
  return (
    Math.abs(crop.x) < EPS &&
    Math.abs(crop.y) < EPS &&
    Math.abs(crop.w - 1) < EPS &&
    Math.abs(crop.h - 1) < EPS &&
    Math.abs(turns - Math.round(turns)) < EPS / 360
  );
}

/**
 * Kích thước ảnh xuất (px, làm tròn, tối thiểu 1) của vùng cắt trên ảnh `width × height`.
 * @param crop vùng cắt, `null` = toàn ảnh
 */
export function cropOutputSize(
  crop: CropRect | null | undefined,
  width: number,
  height: number,
): { width: number; height: number } {
  if (isIdentityCrop(crop) || !crop) return { width, height };
  return {
    width: Math.max(1, Math.round(crop.w * width)),
    height: Math.max(1, Math.round(crop.h * height)),
  };
}

/**
 * Ma trận affine 3×3 (column-major, cho `uniformMatrix3fv`) đổi UV ảnh xuất `[0, 1]²`
 * (gốc trên-trái) sang UV ảnh nguồn `[0, 1]²`.
 * @param crop vùng cắt, `null` = ma trận đơn vị
 */
export function cropUvMatrix(
  crop: CropRect | null | undefined,
  width: number,
  height: number,
): Float32Array {
  if (isIdentityCrop(crop) || !crop || width <= 0 || height <= 0) {
    return new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1]);
  }
  const rad = (crop.angle * Math.PI) / 180;
  const c = Math.cos(rad);
  const s = Math.sin(rad);
  const cw = crop.w * width;
  const ch = crop.h * height;
  const pcx = (crop.x + crop.w / 2) * width;
  const pcy = (crop.y + crop.h / 2) * height;
  // src.x = (pcx + c·(u−½)·cw + s·(v−½)·ch) / W ; src.y = (pcy − s·(u−½)·cw + c·(v−½)·ch) / H
  const a = (c * cw) / width;
  const b = (-s * cw) / height;
  const cc = (s * ch) / width;
  const d = (c * ch) / height;
  const e = (pcx - 0.5 * c * cw - 0.5 * s * ch) / width;
  const f = (pcy + 0.5 * s * cw - 0.5 * c * ch) / height;
  return new Float32Array([a, b, 0, cc, d, 0, e, f, 1]);
}
