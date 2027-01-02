/**
 * @module gl-pipeline/local
 * Chỉnh từng vùng (05-pipeline-spec §2.1): đổi các vùng của recipe thành uniform cho `LOCAL_GLSL`, và vẽ nét cọ ra lưới.
 * Cùng công thức với `crates/pa-color/src/local.rs`; đổi một bên là phải đổi bên kia.
 */
import { computeZoneUniforms, engineOf } from "./math";
import { MAX_LOCAL_AREAS } from "./shaders";
import type { EditRecipe, LocalArea, LocalStroke } from "./types";

/** Cạnh dài của lưới nét cọ (điểm). */
const STROKE_EDGE = 1024;
/** Nét cọ đậm hoàn toàn tới chừng này phần bán kính, rồi tan dần ra mép. */
const STROKE_CORE = 0.5;

const NO_AREAS: readonly LocalArea[] = [];

/** Các vùng chỉnh riêng của một recipe. Trả cùng một mảng rỗng khi không có, nên so được bằng tham chiếu. */
export function localOf(recipe: Pick<EditRecipe, "local">): readonly LocalArea[] {
  return recipe.local ?? NO_AREAS;
}

/** Recipe với các vùng chỉnh này. Hết vùng thì bỏ hẳn trường `local`, như Rust lưu, để bản đọc lại so ra vẫn bằng. */
export function withLocal(
  { local: _, ...rest }: EditRecipe,
  local: readonly LocalArea[],
): EditRecipe {
  return local.length > 0 ? { ...rest, local: [...local] } : rest;
}

/** Vùng có làm đổi ảnh hay không. */
export const isLocalActive = (a: LocalArea) =>
  a.exposure !== 0 || a.contrast !== 0 || a.warmth !== 0 || a.saturation !== 0;

/** Recipe có vùng đang chỉnh theo người hoặc nền, tức cần mask người của ảnh. */
export const needsPersonMask = (recipe: Pick<EditRecipe, "local">) =>
  localOf(recipe)
    .slice(0, MAX_LOCAL_AREAS)
    .some((a) => a.shape.kind === "person" && isLocalActive(a));

/** Cỡ lưới nét cọ của một ảnh. */
export function strokeGridSize(width: number, height: number): [number, number] {
  const scale = STROKE_EDGE / Math.max(width, height);
  const cells = (v: number) => Math.max(1, Math.round(v * scale));
  return [cells(width), cells(height)];
}

/** Độ phủ (0..1) của một nét, ghi vào `cover` trong khung chữ nhật trả về `[x0, y0, x1, y1)`. */
function coverStroke(
  { radius, points }: LocalStroke,
  w: number,
  h: number,
  cover: Float32Array,
): [number, number, number, number] {
  const r = radius * Math.max(w, h);
  if (!(r > 0) || points.length === 0) return [0, 0, 0, 0];
  const clampTo = (v: number, max: number) => Math.min(max, Math.max(0, v));
  const box = (ax: number, ay: number, bx: number, by: number) =>
    [
      clampTo(Math.floor(Math.min(ax, bx) - r), w),
      clampTo(Math.floor(Math.min(ay, by) - r), h),
      clampTo(Math.ceil(Math.max(ax, bx) + r), w),
      clampTo(Math.ceil(Math.max(ay, by) + r), h),
    ] as const;
  const all: [number, number, number, number] = [w, h, 0, 0];
  points.forEach(([px, py], i) => {
    const [bx, by] = [px * w, py * h];
    // Nét một điểm là một chấm.
    const [qx, qy] = points[Math.max(0, i - 1)] ?? [px, py];
    const [ax, ay] = [qx * w, qy * h];
    const [x0, y0, x1, y1] = box(ax, ay, bx, by);
    all[0] = Math.min(all[0], x0);
    all[1] = Math.min(all[1], y0);
    all[2] = Math.max(all[2], x1);
    all[3] = Math.max(all[3], y1);
    const [dx, dy] = [bx - ax, by - ay];
    const len2 = dx * dx + dy * dy;
    for (let y = y0; y < y1; y++) {
      const vy = y + 0.5 - ay;
      for (let x = x0; x < x1; x++) {
        const vx = x + 0.5 - ax;
        const t = len2 > 0 ? clampTo((vx * dx + vy * dy) / len2, 1) : 0;
        const ex = vx - t * dx;
        const ey = vy - t * dy;
        const d2 = ex * ex + ey * ey;
        if (d2 >= r * r) continue;
        const d = Math.sqrt(d2) / r;
        const s = clampTo((d - STROKE_CORE) / (1 - STROKE_CORE), 1);
        const c = 1 - s * s * (3 - 2 * s);
        const at = y * w + x;
        if (c > (cover[at] ?? 0)) cover[at] = c;
      }
    }
  });
  return all;
}

/**
 * Nét cọ của một vùng trên lưới, mỗi điểm là (giữ, thêm): trọng số cuối là `max(hình · giữ, thêm)`. Nối thêm nét thì
 * chỉ phải vẽ nét mới.
 */
export class StrokeLayer {
  /** Dữ liệu `RG8`, hàng trên cùng trước. */
  readonly data: Uint8Array;
  private readonly keep: Float32Array;
  private readonly add: Float32Array;
  private readonly cover: Float32Array;
  private drawn: readonly LocalStroke[] = [];

  /**
   * @param width số cột của lưới
   * @param height số hàng của lưới
   */
  constructor(
    readonly width: number,
    readonly height: number,
  ) {
    const count = width * height;
    this.data = new Uint8Array(count * 2);
    this.keep = new Float32Array(count);
    this.add = new Float32Array(count);
    this.cover = new Float32Array(count);
    this.clear();
  }

  private clear(): void {
    this.keep.fill(1);
    this.add.fill(0);
    for (let i = 0; i < this.data.length; i += 2) {
      this.data[i] = 255;
      this.data[i + 1] = 0;
    }
    this.drawn = [];
  }

  /**
   * Đưa lưới về đúng các nét `strokes` (so từng nét bằng tham chiếu).
   * @returns `false` khi lưới vốn đã đúng
   */
  sync(strokes: readonly LocalStroke[]): boolean {
    const grown =
      strokes.length >= this.drawn.length && this.drawn.every((s, i) => strokes[i] === s);
    if (grown && strokes.length === this.drawn.length) return false;
    if (!grown) this.clear();
    for (const stroke of strokes.slice(this.drawn.length)) this.draw(stroke);
    this.drawn = strokes;
    return true;
  }

  private draw(stroke: LocalStroke): void {
    const { width, keep, add, cover, data } = this;
    const [x0, y0, x1, y1] = coverStroke(stroke, width, this.height, cover);
    for (let y = y0; y < y1; y++) {
      for (let i = y * width + x0; i < y * width + x1; i++) {
        const s = cover[i] ?? 0;
        if (s === 0) continue;
        cover[i] = 0;
        if (stroke.erase) {
          keep[i] = (keep[i] ?? 0) * (1 - s);
          add[i] = (add[i] ?? 0) * (1 - s);
        } else if (s > (add[i] ?? 0)) {
          add[i] = s;
        }
        data[i * 2] = (keep[i] ?? 0) * 255 + 0.5;
        data[i * 2 + 1] = (add[i] ?? 0) * 255 + 0.5;
      }
    }
  }
}

/** Uniform của `LOCAL_GLSL`. */
export interface LocalUniforms {
  /** Số vùng shader phải tính. */
  count: number;
  /** Mỗi vùng `(loại, đảo, tầng nét cọ hoặc -1, chỗ bắt đầu tan)`. */
  kind: Float32Array;
  /** Mỗi vùng 4 số mô tả hình, đơn vị cạnh dài của ảnh. */
  shape: Float32Array;
  /** Mỗi vùng `(phơi sáng EV, tương phản, ấm/lạnh, độ màu)`. */
  amount: Float32Array;
  /** Đổi UV sang đơn vị cạnh dài. */
  aspect: [number, number];
  /** Mức sáng mà phép làm sáng không đẩy quá. */
  white: number;
  /** Vị trí trong các mảng trên của vùng cần tô màu cho người dùng thấy; -1 = không tô. */
  shown: number;
  /** Nét cọ của từng tầng. */
  strokes: Array<{ id: string; strokes: readonly LocalStroke[] }>;
}

/** Số hiệu hình trong shader. */
const KINDS = { brush: 0, person: 1, linear: 2, radial: 3 } as const;

/** Bốn số mô tả hình của một vùng, và chỗ bắt đầu tan của hình tròn. */
function shapeOf({ shape }: LocalArea, [ax, ay]: [number, number]): [number[], number] {
  if (shape.kind === "linear") {
    const from = [shape.from[0] * ax, shape.from[1] * ay] as const;
    const d = [shape.to[0] * ax - from[0], shape.to[1] * ay - from[1]] as const;
    const len2 = Math.max(d[0] * d[0] + d[1] * d[1], 1e-8);
    return [[...from, d[0] / len2, d[1] / len2], 0];
  }
  if (shape.kind === "radial") {
    const inverse = shape.radius.map((r) => 1 / Math.max(r, 1e-4));
    return [
      [shape.center[0] * ax, shape.center[1] * ay, ...inverse],
      1 - Math.min(1, Math.max(0.01, shape.feather)),
    ];
  }
  return [[0, 0, 0, 0], 0];
}

/**
 * Uniform chỉnh từng vùng của một recipe trên một ảnh.
 * @param recipe công thức chỉnh sửa
 * @param image kích thước và nền phơi sáng của ảnh; `person` = đã có mask người (chưa có thì vùng người và nền bị bỏ qua)
 * @param shownId vùng cần tô màu cho người dùng thấy, kể cả khi nó chưa chỉnh gì; `null` = không tô
 */
export function computeLocalUniforms(
  recipe: EditRecipe,
  image: { width: number; height: number; baselineEv: number; person: boolean },
  shownId: string | null,
): LocalUniforms {
  const long = Math.max(image.width, image.height);
  const aspect: [number, number] = [image.width / long, image.height / long];
  const used = localOf(recipe)
    .slice(0, MAX_LOCAL_AREAS)
    .filter((a) => isLocalActive(a) || a.id === shownId)
    .filter((a) => a.shape.kind !== "person" || image.person);
  const out: LocalUniforms = {
    count: used.length,
    kind: new Float32Array(MAX_LOCAL_AREAS * 4),
    shape: new Float32Array(MAX_LOCAL_AREAS * 4),
    amount: new Float32Array(MAX_LOCAL_AREAS * 4),
    aspect,
    white:
      engineOf(recipe) === 1
        ? 16
        : Math.max(1.2, 2 ** computeZoneUniforms(recipe, image.baselineEv).ev),
    shown: shownId === null ? -1 : used.findIndex((a) => a.id === shownId),
    strokes: [],
  };
  const share = (v: number) => Math.min(1, Math.max(-1, v / 100));
  used.forEach((area, i) => {
    const [shape, inner] = shapeOf(area, aspect);
    const layer = area.strokes.length > 0 ? out.strokes.length : -1;
    if (layer >= 0) out.strokes.push({ id: area.id, strokes: area.strokes });
    out.kind.set([KINDS[area.shape.kind], area.invert ? 1 : 0, layer, inner], i * 4);
    out.shape.set(shape, i * 4);
    out.amount.set(
      [
        Math.min(4, Math.max(-4, area.exposure)),
        share(area.contrast),
        share(area.warmth),
        share(area.saturation),
      ],
      i * 4,
    );
  });
  return out;
}
