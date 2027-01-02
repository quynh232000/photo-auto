/**
 * @module modules/develop/lib/retouch-geometry
 * Hình học của cọ xoá vật thể (thuần hàm, không phụ thuộc React): cỡ cọ, làm gọn nét vẽ, nhận ra nét khoanh kín, và
 * đường SVG để vẽ lại nét trên ảnh.
 *
 * Nét cọ lưu theo tỉ lệ ảnh **đã xoay theo EXIF, chưa cắt**, nên không đổi khi cắt, xoay hay phóng to. Các hàm ở đây
 * làm việc với điểm ảnh của ảnh làm việc (gốc trên-trái, trục y hướng xuống).
 */
import type { BrushStroke, CropRect } from "@photo-auto/gl-pipeline";
import type { Size } from "./crop-geometry";

/** Một điểm trên ảnh làm việc (px). */
export type Point = readonly [number, number];

/** Bán kính cọ nhỏ nhất và lớn nhất, theo tỉ lệ cạnh dài. */
const MIN_BRUSH = 0.001;
const MAX_BRUSH = 0.1;
/** Cỡ cọ ban đầu: vừa một vật nhỏ trên ảnh chụp đủ người. */
export const DEFAULT_BRUSH = 0.012;
/** Mỗi lần bấm `[` hoặc `]` đổi cỡ cọ chừng này lần. */
export const BRUSH_STEP = 1.15;

/** Điểm mới cách điểm trước ít nhất chừng này lần bán kính cọ mới được ghi lại. */
const MIN_STEP = 0.1;
/** Làm gọn nét: đường mới lệch đường cũ tối đa chừng này lần bán kính cọ. */
const SIMPLIFY = 0.06;
/** Điểm cuối cách điểm đầu trong chừng này lần bán kính cọ là nét khoanh kín. */
const CLOSE_WITHIN = 2.5;
/** Khoanh kín phải ôm ít nhất chừng này lần diện tích đầu cọ, để tô qua tô lại một chỗ không bị coi là khoanh. */
const MIN_LOOP_AREA = 3;

/** Giới hạn bán kính cọ trong khoảng cho phép. */
export const clampBrush = (radius: number) => Math.min(MAX_BRUSH, Math.max(MIN_BRUSH, radius));

/** Vị trí 0..100 trên thanh Cỡ cọ của một bán kính; chia theo tỉ lệ nhân để cọ nhỏ vẫn chỉnh được kỹ. */
export const brushToSlider = (radius: number) =>
  Math.round((100 * Math.log(radius / MIN_BRUSH)) / Math.log(MAX_BRUSH / MIN_BRUSH));

/** Bán kính cọ ở vị trí 0..100 của thanh Cỡ cọ. */
export const sliderToBrush = (position: number) =>
  MIN_BRUSH * (MAX_BRUSH / MIN_BRUSH) ** (position / 100);

const distance = (a: Point, b: Point) => Math.hypot(a[0] - b[0], a[1] - b[1]);

/** Nối thêm `next` vào nét đang vẽ (sửa `points`); bỏ qua khi gần như chưa đi. Trả `true` nếu đã thêm. */
export function extendStroke(points: Point[], next: Point, radius: number): boolean {
  const last = points.at(-1);
  if (last && distance(last, next) < Math.max(0.5, MIN_STEP * radius)) return false;
  points.push(next);
  return true;
}

/**
 * Nét khoanh kín quanh một vật: điểm cuối về gần điểm đầu và phần ôm bên trong đủ lớn.
 * @param points các điểm (px)
 * @param radius bán kính cọ (px)
 */
export function isLoop(points: readonly Point[], radius: number): boolean {
  const [first] = points;
  const last = points.at(-1);
  if (!first || !last || points.length < 8 || distance(first, last) > CLOSE_WITHIN * radius) {
    return false;
  }
  let twice = 0;
  let from = last;
  for (const to of points) {
    twice += from[0] * to[1] - to[0] * from[1];
    from = to;
  }
  return Math.abs(twice) / 2 > MIN_LOOP_AREA * Math.PI * radius * radius;
}

/** Khoảng cách từ `p` tới đoạn `a`–`b`. */
function toSegment(p: Point, a: Point, b: Point): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const length = dx * dx + dy * dy;
  const t =
    length === 0 ? 0 : Math.min(1, Math.max(0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length));
  return Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
}

/** Bỏ bớt điểm mà đường không lệch quá `tolerance` (Ramer–Douglas–Peucker, không đệ quy). */
function simplify(points: readonly Point[], tolerance: number): Point[] {
  const keep = new Set([0, points.length - 1]);
  const spans: Array<[number, number]> = [[0, points.length - 1]];
  for (let span = spans.pop(); span; span = spans.pop()) {
    const [from, to] = span;
    const a = points[from];
    const b = points[to];
    if (!a || !b) continue;
    let worst = tolerance;
    let at = -1;
    for (let i = from + 1; i < to; i++) {
      const p = points[i];
      const d = p ? toSegment(p, a, b) : 0;
      if (d > worst) {
        worst = d;
        at = i;
      }
    }
    if (at < 0) continue;
    keep.add(at);
    spans.push([from, at], [at, to]);
  }
  return points.filter((_, i) => keep.has(i));
}

/**
 * Năm chữ số lẻ: sai số dưới 1/10 điểm ảnh ở ảnh 10 000 px, và vừa khít `f32` của Rust. Số dài hơn đọc lại từ catalog sẽ
 * khác đi chút ít, màn Chỉnh màu tưởng recipe đã đổi và nạp lại, mất Hoàn tác. Cộng 0 để không bao giờ ra `-0`.
 */
export const roundShare = (v: number) => Math.round(v * 1e5) / 1e5 + 0;

/**
 * Nét vừa vẽ xong ở dạng lưu trong recipe.
 * @param points các điểm (px ảnh làm việc), ít nhất một
 * @param radius bán kính cọ, theo tỉ lệ cạnh dài
 * @param size kích thước ảnh làm việc (px)
 */
export function toStroke(points: readonly Point[], radius: number, size: Size): BrushStroke {
  const px = radius * Math.max(size.width, size.height);
  const fill = isLoop(points, px);
  return {
    radius: roundShare(radius),
    fill,
    points: simplify(points, SIMPLIFY * px).map(([x, y]) => [
      roundShare(x / size.width),
      roundShare(y / size.height),
    ]),
  };
}

/** Đường SVG đi qua các điểm; một điểm đứng yên thành một chấm tròn nhờ đầu nét tròn. */
export function pathOf(points: readonly Point[], closed: boolean): string {
  const [first, ...rest] = points;
  if (!first) return "";
  const line = rest.map(([x, y]) => `L${x.toFixed(1)} ${y.toFixed(1)}`).join("");
  return `M${first[0].toFixed(1)} ${first[1].toFixed(1)}${line || "h0"}${closed ? "Z" : ""}`;
}

/** Các điểm của một nét đã lưu, đổi về px ảnh làm việc. */
export const strokePoints = ({ points }: BrushStroke, { width, height }: Size): Point[] =>
  points.map(([x, y]) => [x * width, y * height]);

/** Hộp bao các nét, kể cả bề dày cọ (px ảnh làm việc). */
export function strokesBounds(strokes: readonly BrushStroke[], size: Size) {
  const long = Math.max(size.width, size.height);
  const box = {
    left: Number.POSITIVE_INFINITY,
    top: Number.POSITIVE_INFINITY,
    right: Number.NEGATIVE_INFINITY,
    bottom: Number.NEGATIVE_INFINITY,
  };
  for (const stroke of strokes) {
    const r = stroke.radius * long;
    for (const [x, y] of strokePoints(stroke, size)) {
      box.left = Math.min(box.left, x - r);
      box.top = Math.min(box.top, y - r);
      box.right = Math.max(box.right, x + r);
      box.bottom = Math.max(box.bottom, y + r);
    }
  }
  return box;
}

/**
 * Phép đổi giữa ảnh làm việc và khung đang hiện (vùng đã cắt, đã xoay). Hai bên cùng đơn vị px ảnh làm việc.
 * @param crop vùng cắt, `null` = cả ảnh
 * @param size kích thước cả ảnh
 */
export function viewTransform(crop: CropRect | null, { width, height }: Size) {
  const { x, y, w, h, angle } = crop ?? { x: 0, y: 0, w: 1, h: 1, angle: 0 };
  const rad = (angle * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const center: Point = [(x + w / 2) * width, (y + h / 2) * height];
  const half: Point = [(w * width) / 2, (h * height) / 2];
  return {
    /** Thuộc tính `transform` của SVG đưa ảnh vào khung. */
    svg: `translate(${half[0]} ${half[1]}) rotate(${angle}) translate(${-center[0]} ${-center[1]})`,
    /** Điểm của khung ứng với một điểm ảnh. */
    toView: ([px, py]: Point): Point => {
      const dx = px - center[0];
      const dy = py - center[1];
      return [half[0] + cos * dx - sin * dy, half[1] + sin * dx + cos * dy];
    },
    /** Điểm ảnh ứng với một điểm của khung. */
    toImage: ([vx, vy]: Point): Point => {
      const dx = vx - half[0];
      const dy = vy - half[1];
      return [center[0] + cos * dx + sin * dy, center[1] - sin * dx + cos * dy];
    },
  };
}
