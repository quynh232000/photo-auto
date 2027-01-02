/**
 * @module modules/library/lib/crop-box
 * Đặt khung mặt lên ảnh đã cắt (thuần hàm): AI tìm mặt trên ảnh chưa cắt, còn ảnh xem lớn hiện bản đã cắt và chỉnh thẳng.
 */
import type { CropRect } from "@photo-auto/gl-pipeline";

/** Khung `[x, y, rộng, cao]`, toạ độ 0..1, gốc ở góc trên trái. */
export type Box = [number, number, number, number];

/**
 * Khung trên ảnh đã cắt.
 * @param box khung trên ảnh chưa cắt
 * @param crop vùng cắt và góc xoay
 * @param cropped cỡ ảnh sau khi cắt (px), để góc xoay đúng theo tỉ lệ ảnh
 * @returns khung trên ảnh đã cắt; nằm ngoài 0..1 khi mặt đã bị cắt bỏ
 */
export function boxInCrop(
  [x, y, w, h]: Box,
  crop: CropRect,
  cropped: { width: number; height: number },
): Box {
  // Từ tâm vùng cắt tới tâm khung (px), rồi quay ngược lại góc đã chỉnh thẳng.
  const dx = ((x + w / 2 - crop.x - crop.w / 2) / crop.w) * cropped.width;
  const dy = ((y + h / 2 - crop.y - crop.h / 2) / crop.h) * cropped.height;
  const angle = (crop.angle * Math.PI) / 180;
  const cos = Math.cos(angle);
  const sin = Math.sin(angle);
  const width = w / crop.w;
  const height = h / crop.h;
  return [
    0.5 + (cos * dx - sin * dy) / cropped.width - width / 2,
    0.5 + (sin * dx + cos * dy) / cropped.height - height / 2,
    width,
    height,
  ];
}
