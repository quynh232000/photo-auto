/**
 * @module modules/develop/lib/crop-geometry
 * Hình học tương tác của công cụ Cắt & Xoay (thuần hàm, không phụ thuộc React).
 *
 * Hai hệ toạ độ (đơn vị pixel ảnh làm việc, trục y hướng xuống):
 * - **Ảnh**: gốc trên-trái của ảnh làm việc `W × H` (đã xoay theo EXIF).
 * - **Khung** (`CropBox`): ảnh quay `angle` theo chiều kim đồng hồ quanh tâm ảnh, gốc tại tâm
 *   ảnh. Khung cắt luôn thẳng trục trong hệ này, nên vẽ lên màn hình chỉ cần nhân tỉ lệ.
 *
 * Đổi hệ: `q = R(θ)·(p − O)` và `p = O + R(−θ)·q`, `R(θ) = [[cos, −sin], [sin, cos]]`.
 * `CropRect` lưu trong recipe theo quy ước của `@photo-auto/gl-pipeline/crop`.
 */
import { type CropRect, FULL_CROP } from "@photo-auto/gl-pipeline";

/** Kích thước ảnh làm việc (px). */
export interface Size {
  /** Chiều rộng. */
  width: number;
  /** Chiều cao. */
  height: number;
}

/** Khung cắt thẳng trục trong hệ toạ độ Khung (px, gốc tại tâm ảnh). */
export interface CropBox {
  /** Tâm x. */
  cx: number;
  /** Tâm y. */
  cy: number;
  /** Chiều rộng. */
  w: number;
  /** Chiều cao. */
  h: number;
}

/** Tay nắm đổi kích thước: hướng theo trục x và y (−1, 0, 1). */
export interface Handle {
  /** −1 = cạnh trái, 1 = cạnh phải, 0 = không đổi chiều rộng. */
  hx: -1 | 0 | 1;
  /** −1 = cạnh trên, 1 = cạnh dưới, 0 = không đổi chiều cao. */
  hy: -1 | 0 | 1;
}

/** Góc lẻ tối đa của thanh Căn thẳng (độ). */
export const MAX_STRAIGHTEN = 45;

const toRad = (deg: number) => (deg * Math.PI) / 180;

/** Đổi `CropRect` (recipe) sang `CropBox` (hệ Khung). */
export function cropToBox(crop: CropRect, size: Size): CropBox {
  const { width: W, height: H } = size;
  const t = toRad(crop.angle);
  const c = Math.cos(t);
  const s = Math.sin(t);
  const dx = (crop.x + crop.w / 2) * W - W / 2;
  const dy = (crop.y + crop.h / 2) * H - H / 2;
  return { cx: c * dx - s * dy, cy: s * dx + c * dy, w: crop.w * W, h: crop.h * H };
}

/** Đổi `CropBox` (hệ Khung, góc `angle`) về `CropRect` lưu trong recipe. */
export function boxToCrop(box: CropBox, angle: number, size: Size): CropRect {
  const { width: W, height: H } = size;
  const t = toRad(angle);
  const c = Math.cos(t);
  const s = Math.sin(t);
  const pcx = W / 2 + c * box.cx + s * box.cy;
  const pcy = H / 2 - s * box.cx + c * box.cy;
  return {
    x: pcx / W - box.w / (2 * W),
    y: pcy / H - box.h / (2 * H),
    w: box.w / W,
    h: box.h / H,
    angle,
  };
}

/** Nửa kích thước theo trục ảnh của khung `w × h` quay `angle`. */
function halfExtents(w: number, h: number, angle: number): { mx: number; my: number } {
  const t = toRad(angle);
  const c = Math.abs(Math.cos(t));
  const s = Math.abs(Math.sin(t));
  return { mx: (c * w + s * h) / 2, my: (s * w + c * h) / 2 };
}

/** Tâm khung trong hệ Ảnh. */
function boxCenterInImage(box: CropBox, angle: number, size: Size): { x: number; y: number } {
  const t = toRad(angle);
  const c = Math.cos(t);
  const s = Math.sin(t);
  return {
    x: size.width / 2 + c * box.cx + s * box.cy,
    y: size.height / 2 - s * box.cx + c * box.cy,
  };
}

/** Đổi tâm trong hệ Ảnh về hệ Khung. */
function imageToFrame(x: number, y: number, angle: number, size: Size): { cx: number; cy: number } {
  const t = toRad(angle);
  const c = Math.cos(t);
  const s = Math.sin(t);
  const dx = x - size.width / 2;
  const dy = y - size.height / 2;
  return { cx: c * dx - s * dy, cy: s * dx + c * dy };
}

/** `true` nếu cả 4 góc khung nằm trong ảnh (sai số `eps` px). */
export function boxFits(box: CropBox, angle: number, size: Size, eps = 0.5): boolean {
  const p = boxCenterInImage(box, angle, size);
  const { mx, my } = halfExtents(box.w, box.h, angle);
  return (
    Math.abs(p.x - size.width / 2) <= size.width / 2 - mx + eps &&
    Math.abs(p.y - size.height / 2) <= size.height / 2 - my + eps
  );
}

/**
 * Hệ số phóng lớn nhất (giữ tâm) để khung `w × h` quay `angle` tại tâm ảnh `(x, y)` còn nằm
 * trong ảnh. Âm nếu tâm nằm ngoài ảnh.
 */
function maxScaleAt(x: number, y: number, w: number, h: number, angle: number, size: Size): number {
  const { mx, my } = halfExtents(w, h, angle);
  const kx =
    mx > 0 ? (size.width / 2 - Math.abs(x - size.width / 2)) / mx : Number.POSITIVE_INFINITY;
  const ky =
    my > 0 ? (size.height / 2 - Math.abs(y - size.height / 2)) / my : Number.POSITIVE_INFINITY;
  return Math.min(kx, ky);
}

/**
 * Ép khung vào trong ảnh: thu nhỏ (giữ tỉ lệ) nếu quá lớn, rồi dời tâm vào vùng hợp lệ.
 * Dời theo trục ảnh là phép chiếu gần nhất, nên khi kéo khung chạm mép thì khung trượt dọc mép.
 */
export function constrainBox(box: CropBox, angle: number, size: Size): CropBox {
  let { w, h } = box;
  const ext = halfExtents(w, h, angle);
  const k = Math.min(1, size.width / 2 / ext.mx, size.height / 2 / ext.my);
  w *= k;
  h *= k;
  const { mx, my } = halfExtents(w, h, angle);
  const p = boxCenterInImage(box, angle, size);
  const x = Math.min(size.width - mx, Math.max(mx, p.x));
  const y = Math.min(size.height - my, Math.max(my, p.y));
  return { ...imageToFrame(x, y, angle, size), w, h };
}

/**
 * Xoay vùng cắt `base` sang góc `angle`, giữ nguyên tâm trên ảnh; thu nhỏ vừa đủ để không lộ
 * góc trống. Luôn tính từ `base` (kích thước người dùng chọn), nên khi xoay về lại thì khung
 * nở ra như cũ.
 */
export function rotateCrop(base: CropRect, angle: number, size: Size): CropRect {
  const { width: W, height: H } = size;
  const x = (base.x + base.w / 2) * W;
  const y = (base.y + base.h / 2) * H;
  const k = Math.min(1, maxScaleAt(x, y, base.w * W, base.h * H, angle, size));
  if (!(k > 0.02)) {
    return boxToCrop(constrainBox(cropToBox({ ...base, angle }, size), angle, size), angle, size);
  }
  const w = base.w * k;
  const h = base.h * k;
  return { x: x / W - w / 2, y: y / H - h / 2, w, h, angle };
}

/**
 * Xoay vuông góc 90° (`dir = 1` theo chiều kim đồng hồ): đổi trục khung, giữ vùng ảnh đang chọn.
 */
export function quarterTurn(crop: CropRect, dir: 1 | -1, size: Size): CropRect {
  const { width: W, height: H } = size;
  const x = (crop.x + crop.w / 2) * W;
  const y = (crop.y + crop.h / 2) * H;
  let angle = crop.angle + 90 * dir;
  angle = ((((angle + 180) % 360) + 360) % 360) - 180;
  const w = (crop.h * H) / W;
  const h = (crop.w * W) / H;
  const turned: CropRect = { x: x / W - w / 2, y: y / H - h / 2, w, h, angle };
  return boxToCrop(constrainBox(cropToBox(turned, size), angle, size), angle, size);
}

/**
 * Khung lớn nhất có tỉ lệ `ratio` (rộng/cao) nằm trong ảnh: ưu tiên giữ tâm hiện tại, chuyển về
 * tâm ảnh nếu khung tại tâm hiện tại nhỏ hơn hẳn.
 */
export function fitAspect(box: CropBox, angle: number, size: Size, ratio: number): CropBox {
  const p = boxCenterInImage(box, angle, size);
  const atCurrent = Math.max(0, maxScaleAt(p.x, p.y, ratio, 1, angle, size));
  const atCenter = maxScaleAt(size.width / 2, size.height / 2, ratio, 1, angle, size);
  if (atCurrent >= atCenter * 0.8) {
    return { cx: box.cx, cy: box.cy, w: ratio * atCurrent, h: atCurrent };
  }
  return { cx: 0, cy: 0, w: ratio * atCenter, h: atCenter };
}

const lerpBox = (a: CropBox, b: CropBox, t: number): CropBox => ({
  cx: a.cx + (b.cx - a.cx) * t,
  cy: a.cy + (b.cy - a.cy) * t,
  w: a.w + (b.w - a.w) * t,
  h: a.h + (b.h - a.h) * t,
});

/** Đi từ `from` (hợp lệ) tới `to` xa nhất có thể mà khung còn nằm trong ảnh (chia đôi). */
function approach(from: CropBox, to: CropBox, angle: number, size: Size): CropBox {
  if (boxFits(to, angle, size)) return to;
  let lo = 0;
  let hi = 1;
  for (let i = 0; i < 20; i++) {
    const mid = (lo + hi) / 2;
    if (boxFits(lerpBox(from, to, mid), angle, size)) lo = mid;
    else hi = mid;
  }
  return lerpBox(from, to, lo);
}

/** Tuỳ chọn khi kéo tay nắm. */
export interface ResizeOptions {
  /** Khoá tỉ lệ rộng/cao (`null` = tự do). */
  ratio: number | null;
  /** Đổi kích thước đối xứng quanh tâm (giữ `Alt`). */
  symmetric: boolean;
  /** Cạnh nhỏ nhất (px ảnh làm việc). */
  minSize: number;
}

/**
 * Kéo tay nắm `handle` từ khung `start` tới điểm `p` (hệ Khung), giữ khung trong ảnh.
 * Cạnh đối diện đứng yên (hoặc tâm khi `symmetric`).
 */
export function resizeBox(
  start: CropBox,
  handle: Handle,
  p: { x: number; y: number },
  opts: ResizeOptions,
  angle: number,
  size: Size,
): CropBox {
  const { hx, hy } = handle;
  const { ratio, symmetric, minSize } = opts;
  const left = start.cx - start.w / 2;
  const right = start.cx + start.w / 2;
  const top = start.cy - start.h / 2;
  const bottom = start.cy + start.h / 2;

  const spanX = (): number => {
    if (symmetric) return 2 * hx * (p.x - start.cx);
    return hx > 0 ? p.x - left : right - p.x;
  };
  const spanY = (): number => {
    if (symmetric) return 2 * hy * (p.y - start.cy);
    return hy > 0 ? p.y - top : bottom - p.y;
  };

  let w = hx !== 0 ? spanX() : start.w;
  let h = hy !== 0 ? spanY() : start.h;
  w = Math.max(minSize, w);
  h = Math.max(minSize, h);

  if (ratio) {
    if (hx !== 0 && hy !== 0) {
      if (w / h > ratio) h = w / ratio;
      else w = h * ratio;
    } else if (hx !== 0) {
      h = w / ratio;
    } else {
      w = h * ratio;
    }
    const k = Math.max(1, minSize / w, minSize / h);
    w *= k;
    h *= k;
  }

  const place = (nw: number, nh: number): CropBox => ({
    cx: hx === 0 || symmetric ? start.cx : hx > 0 ? left + nw / 2 : right - nw / 2,
    cy: hy === 0 || symmetric ? start.cy : hy > 0 ? top + nh / 2 : bottom - nh / 2,
    w: nw,
    h: nh,
  });

  // Tự do + góc: đi riêng từng trục để khung vẫn theo chuột dọc mép ảnh.
  if (!ratio && hx !== 0 && hy !== 0) {
    const afterX = approach(start, place(w, start.h), angle, size);
    return approach(afterX, place(afterX.w, h), angle, size);
  }
  return approach(start, place(w, h), angle, size);
}

/** Dời khung theo `(dx, dy)` (hệ Khung), trượt dọc mép ảnh khi chạm. */
export function moveBox(
  start: CropBox,
  dx: number,
  dy: number,
  angle: number,
  size: Size,
): CropBox {
  return constrainBox({ ...start, cx: start.cx + dx, cy: start.cy + dy }, angle, size);
}

/** Góc lẻ (căn thẳng) của `angle` so với bội 90° `quarter`. */
export function fineAngle(angle: number, quarter: number): number {
  return angle - 90 * quarter;
}

/** Kích thước khung trên ảnh xuất gốc (px) từ vùng cắt chuẩn hoá. */
export function cropPixelSize(crop: CropRect, source: Size): Size {
  return {
    width: Math.max(1, Math.round(crop.w * source.width)),
    height: Math.max(1, Math.round(crop.h * source.height)),
  };
}

const NAMED_RATIOS: ReadonlyArray<[number, number]> = [
  [1, 1],
  [5, 4],
  [4, 3],
  [3, 2],
  [7, 5],
  [16, 9],
  [16, 10],
  [2, 1],
  [21, 9],
];

/** Nhãn tỉ lệ gần đúng: `3 : 2`, `4 : 5`, hoặc `1.62 : 1` nếu không khớp tỉ lệ thông dụng. */
export function ratioLabel(width: number, height: number): string {
  const r = width / height;
  for (const [a, b] of NAMED_RATIOS) {
    if (Math.abs(r - a / b) / (a / b) < 0.006) return `${a} : ${b}`;
    if (Math.abs(r - b / a) / (b / a) < 0.006) return `${b} : ${a}`;
  }
  return r >= 1 ? `${r.toFixed(2)} : 1` : `1 : ${(1 / r).toFixed(2)}`;
}

/** Vùng cắt mặc định (toàn ảnh) dạng bản sao có thể sửa. */
export function fullCrop(): CropRect {
  return { ...FULL_CROP };
}

/** Số lần xoay vuông góc (bội 90°) gần nhất của `angle`. */
export function quarterOf(angle: number): number {
  return Math.round(angle / 90);
}

/** Kích thước (px) hình chữ nhật bao ảnh `size` khi quay `angle`. */
export function rotatedBounds(angle: number, size: Size): Size {
  const { mx, my } = halfExtents(size.width, size.height, angle);
  return { width: 2 * mx, height: 2 * my };
}

/**
 * Vùng "cắt" phủ trọn ảnh quay `angle` (hình bao, gốc tại tâm ảnh): dùng để vẽ toàn bộ ảnh
 * đã xoay khi đang ở công cụ Cắt, rồi chồng khung cắt lên trên.
 */
export function viewCrop(angle: number, size: Size): CropRect {
  const b = rotatedBounds(angle, size);
  return boxToCrop({ cx: 0, cy: 0, w: b.width, h: b.height }, angle, size);
}

/** Lựa chọn tỉ lệ khung cắt. */
export type AspectId = "free" | "original" | "1:1" | "5:4" | "4:3" | "3:2" | "7:5" | "16:9";

/** Danh sách tỉ lệ cho công cụ Cắt (nhãn theo hướng ngang; hướng thực theo khung hiện tại). */
export const ASPECTS: ReadonlyArray<{ id: AspectId; label: string; ratio: number | null }> = [
  { id: "free", label: "Tự do", ratio: null },
  { id: "original", label: "Gốc", ratio: null },
  { id: "1:1", label: "1 : 1", ratio: 1 },
  { id: "5:4", label: "5 : 4", ratio: 5 / 4 },
  { id: "4:3", label: "4 : 3", ratio: 4 / 3 },
  { id: "3:2", label: "3 : 2", ratio: 3 / 2 },
  { id: "7:5", label: "7 : 5", ratio: 7 / 5 },
  { id: "16:9", label: "16 : 9", ratio: 16 / 9 },
];

/**
 * Tỉ lệ rộng/cao cần khoá cho khung `box`, theo hướng (dọc/ngang) hiện tại của khung; `null`
 * nếu tự do. "Gốc" là tỉ lệ cạnh dài/cạnh ngắn của ảnh.
 */
export function lockedRatio(aspect: AspectId, box: CropBox, size: Size): number | null {
  const base =
    aspect === "original"
      ? Math.max(size.width, size.height) / Math.min(size.width, size.height)
      : (ASPECTS.find((a) => a.id === aspect)?.ratio ?? null);
  if (base === null) return null;
  return box.h > box.w ? 1 / base : base;
}

/** Đổi hướng khung (dọc ↔ ngang) quanh tâm hiện tại, rồi ép vào ảnh. */
export function swapOrientation(box: CropBox, angle: number, size: Size): CropBox {
  const ratio = box.h / box.w;
  const swapped = fitAspect(box, angle, size, ratio);
  // Giữ diện tích gần như cũ nếu còn chỗ: không phóng to hơn kích thước ban đầu.
  const k = Math.min(1, Math.sqrt((box.w * box.h) / (swapped.w * swapped.h)));
  return constrainBox({ ...swapped, w: swapped.w * k, h: swapped.h * k }, angle, size);
}

/** Áp tỉ lệ `ratio`: khung lớn nhất có tỉ lệ đó nằm gọn trong khung hiện tại, giữ tâm. */
export function applyRatio(box: CropBox, angle: number, size: Size, ratio: number): CropBox {
  const w = Math.min(box.w, box.h * ratio);
  return constrainBox({ cx: box.cx, cy: box.cy, w, h: w / ratio }, angle, size);
}

/** `null` nếu vùng cắt là toàn ảnh không xoay (lưu recipe gọn), ngược lại chính nó. */
export function normalizeCrop(crop: CropRect | null): CropRect | null {
  if (!crop) return null;
  const turns = crop.angle / 360;
  const full =
    Math.abs(crop.x) < 1e-5 &&
    Math.abs(crop.y) < 1e-5 &&
    Math.abs(crop.w - 1) < 1e-5 &&
    Math.abs(crop.h - 1) < 1e-5 &&
    Math.abs(turns - Math.round(turns)) < 1e-7;
  return full ? null : crop;
}
