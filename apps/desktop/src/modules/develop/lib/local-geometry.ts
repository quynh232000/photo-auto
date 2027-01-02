/**
 * @module modules/develop/lib/local-geometry
 * Hình học của công cụ Chỉnh từng vùng (thuần hàm, không phụ thuộc React): vùng mới đặt ở đâu, kéo tay nắm thì hình đổi
 * thế nào, và tên gọi của từng vùng.
 *
 * Hình lưu theo tỉ lệ ảnh **đã xoay theo EXIF, chưa cắt**; các hàm nhận điểm theo px ảnh làm việc.
 */
import {
  type CropRect,
  type EditRecipe,
  isLocalActive,
  type LocalArea,
  type LocalShape,
  localOf,
  MAX_LOCAL_AREAS,
} from "@photo-auto/gl-pipeline";
import type { Size } from "./crop-geometry";
import { type Point, roundShare, viewTransform } from "./retouch-geometry";

/** Cỡ cọ ban đầu (tỉ lệ cạnh dài): to hơn cọ xoá vật, vì thường tô cả mảng. */
export const DEFAULT_LOCAL_BRUSH = 0.04;

/** Phần tan dần của vùng tròn mới. */
export const DEFAULT_FEATHER = 0.6;

/** Bán kính nhỏ nhất của vùng tròn (tỉ lệ cạnh dài). */
const MIN_RADIUS = 0.01;

/** Các loại vùng người dùng thêm được; `background` là vùng người đảo lại. */
export type LocalKind = "person" | "background" | "linear" | "radial" | "brush";

/** Tên hiện cho người dùng của từng loại. */
export const LOCAL_NAMES: Record<LocalKind, string> = {
  person: "Người",
  background: "Nền",
  linear: "Dải chuyển",
  radial: "Vùng tròn",
  brush: "Cọ",
};

/** Loại của một vùng đang có. */
export const kindOf = ({ shape, invert }: LocalArea): LocalKind =>
  shape.kind === "person" && invert ? "background" : shape.kind;

/** Tên của một vùng trong danh sách; từ vùng cùng loại thứ hai trở đi có thêm số. */
export function areaName(area: LocalArea, areas: readonly LocalArea[]): string {
  const kind = kindOf(area);
  const same = areas.filter((a) => kindOf(a) === kind);
  const name = LOCAL_NAMES[kind];
  return same.length > 1 ? `${name} ${same.findIndex((a) => a.id === area.id) + 1}` : name;
}

const toShare = ([x, y]: Point, { width, height }: Size): [number, number] => [
  roundShare(x / width),
  roundShare(y / height),
];
const toPixels = ([x, y]: readonly [number, number], { width, height }: Size): Point => [
  x * width,
  y * height,
];

const newId = () => crypto.randomUUID().slice(0, 8);

/** Hình của vùng mới, đặt trong phần ảnh đang thấy: dải chuyển đậm ở phía trên (trời), vùng tròn ở giữa. */
function newShape(kind: LocalKind, crop: CropRect | null, size: Size): LocalShape {
  const view = viewTransform(crop, size);
  const w = (crop?.w ?? 1) * size.width;
  const h = (crop?.h ?? 1) * size.height;
  const at = (fx: number, fy: number) => toShare(view.toImage([fx * w, fy * h]), size);
  if (kind === "linear") return { kind, from: at(0.5, 0.15), to: at(0.5, 0.55) };
  if (kind === "radial") {
    const r = roundShare((0.25 * Math.min(w, h)) / Math.max(size.width, size.height));
    return { kind, center: at(0.5, 0.5), radius: [r, r], feather: DEFAULT_FEATHER };
  }
  return { kind: kind === "brush" ? "brush" : "person" };
}

/**
 * Một vùng mới, chưa chỉnh gì.
 * @param kind loại vùng
 * @param crop vùng cắt đang có, `null` = cả ảnh
 * @param size kích thước cả ảnh (px)
 */
export const newArea = (kind: LocalKind, crop: CropRect | null, size: Size): LocalArea => ({
  id: newId(),
  shape: newShape(kind, crop, size),
  invert: kind === "background",
  strokes: [],
  exposure: 0,
  contrast: 0,
  warmth: 0,
  saturation: 0,
});

/** Tay nắm của một hình: dời cả hình, hai đầu dải chuyển, hoặc bốn phía của vùng tròn. */
export type ShapePart = "move" | "from" | "to" | "left" | "right" | "top" | "bottom";

/** Vị trí các tay nắm của một hình (px ảnh làm việc); rỗng với hình không kéo được. */
export function handlesOf(shape: LocalShape, size: Size): Array<{ part: ShapePart; at: Point }> {
  if (shape.kind === "linear") {
    const from = toPixels(shape.from, size);
    const to = toPixels(shape.to, size);
    return [
      { part: "move", at: [(from[0] + to[0]) / 2, (from[1] + to[1]) / 2] },
      { part: "from", at: from },
      { part: "to", at: to },
    ];
  }
  if (shape.kind === "radial") {
    const [x, y] = toPixels(shape.center, size);
    const long = Math.max(size.width, size.height);
    const [rx, ry] = [shape.radius[0] * long, shape.radius[1] * long];
    return [
      { part: "move", at: [x, y] },
      { part: "left", at: [x - rx, y] },
      { part: "right", at: [x + rx, y] },
      { part: "top", at: [x, y - ry] },
      { part: "bottom", at: [x, y + ry] },
    ];
  }
  return [];
}

/**
 * Hình sau khi kéo một tay nắm.
 * @param shape hình lúc bắt đầu kéo
 * @param part tay nắm đang kéo
 * @param start con trỏ lúc bắt đầu (px ảnh làm việc)
 * @param now con trỏ hiện tại (px ảnh làm việc)
 * @param size kích thước cả ảnh (px)
 * @param even giữ vùng tròn đều hai chiều, hoặc dải chuyển thẳng theo ngang hay dọc
 */
export function dragShape(
  shape: LocalShape,
  part: ShapePart,
  start: Point,
  now: Point,
  size: Size,
  even: boolean,
): LocalShape {
  const dx = now[0] - start[0];
  const dy = now[1] - start[1];
  const shift = (p: readonly [number, number], sx = dx, sy = dy) => {
    const [x, y] = toPixels(p, size);
    return toShare([x + sx, y + sy], size);
  };
  if (shape.kind === "linear") {
    if (part === "move") return { ...shape, from: shift(shape.from), to: shift(shape.to) };
    const end = part === "from" ? "from" : "to";
    const moved = toPixels(shift(shape[end]), size);
    const fixed = toPixels(shape[end === "from" ? "to" : "from"], size);
    const wide = Math.abs(moved[0] - fixed[0]) > Math.abs(moved[1] - fixed[1]);
    const at: Point = !even ? moved : wide ? [moved[0], fixed[1]] : [fixed[0], moved[1]];
    return { ...shape, [end]: toShare(at, size) };
  }
  if (shape.kind === "radial") {
    if (part === "move") return { ...shape, center: shift(shape.center) };
    const long = Math.max(size.width, size.height);
    const across = part === "left" || part === "right";
    const grow = (across ? dx : dy) * (part === "left" || part === "top" ? -1 : 1);
    const r = roundShare(Math.max(MIN_RADIUS, shape.radius[across ? 0 : 1] + grow / long));
    const radius: [number, number] = even
      ? [r, r]
      : across
        ? [r, shape.radius[1]]
        : [shape.radius[0], r];
    return { ...shape, radius };
  }
  return shape;
}

/** Vùng dùng được cho ảnh khác: Người hoặc Nền chưa tô cọ, vì mỗi ảnh tự tìm người của nó. */
const portable = ({ shape, strokes }: LocalArea) => shape.kind === "person" && strokes.length === 0;

/**
 * Các vùng của một ảnh sau khi dán chỉnh sửa từ ảnh khác; cùng quy tắc với `EditRecipe::apply_preset` ở Rust (dán cho
 * nhiều ảnh): các vùng Người, Nền đang chỉnh của ảnh nguồn thay cho vùng cùng loại, mọi vùng khác giữ nguyên.
 * @param copied recipe đã sao chép
 * @param own recipe của ảnh nhận
 */
export function pasteAreas(
  copied: Pick<EditRecipe, "local">,
  own: Pick<EditRecipe, "local">,
): LocalArea[] {
  const carried = localOf(copied).filter((a) => portable(a) && isLocalActive(a));
  if (carried.length === 0) return [...localOf(own)];
  return [
    ...localOf(own)
      .filter((a) => !portable(a))
      .slice(0, MAX_LOCAL_AREAS - carried.length),
    ...carried.map((a) => ({ ...a, id: newId() })),
  ];
}
