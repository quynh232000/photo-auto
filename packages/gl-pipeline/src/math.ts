/**
 * @module gl-pipeline/math
 * Phép toán CPU chuẩn bị uniform cho WebGL2, khớp 1-1 với `crates/pa-color`:
 * - Ma trận gộp WB (Planck/Kim 2002 + Bradford CAT) và Exposure `2^EV` trên Rec.2020, EV gồm nền
 *   phơi sáng của ảnh.
 * - Mức đổi sáng của Highlights / Shadows / Whites / Blacks (bước 4) từ thanh trượt.
 * - Đường cong Tương phản + tone map (bước 5–6) theo engine của recipe.
 * - Bảng đường cong tông màu 1024 mẫu (tham số + spline Fritsch–Carlson đơn điệu), chung và từng kênh.
 */
import type { EditRecipe, ParametricCurve, ToneCurve } from "./types";

/** Số mẫu của bảng đường cong 1D (khớp `pa_color::CURVE_SAMPLES`). */
export const CURVE_SAMPLES = 1024;
/** Kích thước cạnh LUT hiển thị nướng sẵn (khớp `pa_color::BAKED_LUT_SIZE`). */
export const BAKED_LUT_SIZE = 65;

type Mat3 = [[number, number, number], [number, number, number], [number, number, number]];

const REC2020_TO_XYZ: Mat3 = [
  [0.636958, 0.1446169, 0.168881],
  [0.2627002, 0.6779981, 0.0593017],
  [0.0, 0.0280727, 1.0609851],
];

const XYZ_TO_REC2020: Mat3 = [
  [1.7166512, -0.3556708, -0.2533663],
  [-0.6666844, 1.6164812, 0.0157685],
  [0.0176399, -0.0427706, 0.9421031],
];

const BRADFORD: Mat3 = [
  [0.8951, 0.2664, -0.1614],
  [-0.7502, 1.7135, 0.0367],
  [0.0389, -0.0685, 1.0296],
];

const BRADFORD_INV: Mat3 = [
  [0.9869929, -0.1470543, 0.1599627],
  [0.4323053, 0.5183603, 0.0492912],
  [-0.0085287, 0.0400428, 0.9684867],
];

function mulVec(m: Mat3, v: [number, number, number]): [number, number, number] {
  return [
    m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
    m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
    m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
  ];
}

function mulMat(a: Mat3, b: Mat3): Mat3 {
  const row = (r: 0 | 1 | 2): [number, number, number] => [
    a[r][0] * b[0][0] + a[r][1] * b[1][0] + a[r][2] * b[2][0],
    a[r][0] * b[0][1] + a[r][1] * b[1][1] + a[r][2] * b[2][1],
    a[r][0] * b[0][2] + a[r][1] * b[1][2] + a[r][2] * b[2][2],
  ];
  return [row(0), row(1), row(2)];
}

function planckXy(temp: number): [number, number] {
  const t = Math.max(1667, Math.min(25000, temp));
  const invT = 1 / t;
  const invT2 = invT * invT;
  const invT3 = invT2 * invT;

  const x =
    t <= 4000
      ? -0.2661239e9 * invT3 - 0.234358e6 * invT2 + 0.8776956e3 * invT + 0.17991
      : -3.0258469e9 * invT3 + 2.1070379e6 * invT2 + 0.2226347e3 * invT + 0.24039;

  const x2 = x * x;
  const x3 = x2 * x;
  const y =
    t <= 2222
      ? -1.1063814 * x3 - 1.3481102 * x2 + 2.18555832 * x - 0.20219683
      : t <= 4000
        ? -0.9549476 * x3 - 1.37418593 * x2 + 2.09137015 * x - 0.16748867
        : 3.081758 * x3 - 5.8733867 * x2 + 3.75112997 * x - 0.37001483;
  return [x, y];
}

function xyToUv(x: number, y: number): [number, number] {
  const d = -2 * x + 12 * y + 3;
  return [(4 * x) / d, (6 * y) / d];
}

function uvToXyz(u: number, v: number): [number, number, number] {
  const denom = 2 * u - 8 * v + 4;
  const x = (3 * u) / denom;
  const y = (2 * v) / denom;
  return [x / y, 1, (1 - x - y) / y];
}

function tempTintToXyz(temp: number, tint: number): [number, number, number] {
  const [x0, y0] = planckXy(temp);
  const [u0, v0] = xyToUv(x0, y0);
  const dt = Math.max(1, temp * 0.005);
  const [x1, y1] = planckXy(temp + dt);
  const [u1, v1] = xyToUv(x1, y1);
  const du = u1 - u0;
  const dv = v1 - v0;
  const len = Math.max(1e-12, Math.hypot(du, dv));
  const nx = -dv / len;
  const ny = du / len;
  const duv = -tint / 3000;
  return uvToXyz(u0 + nx * duv, v0 + ny * duv);
}

/** Thế hệ engine màu của một recipe (khớp `pa_color::Engine`): 1 = Reinhard, 2 = có nền phơi sáng. */
export type Engine = 1 | 2;

/**
 * Nền phơi sáng (EV) dùng khi chưa đo được ảnh, và của mọi ảnh nguồn JPEG (khớp
 * `pa_color::NOMINAL_BASELINE_EV`).
 */
export const NOMINAL_BASELINE_EV = 1.2;

/**
 * Engine màu của recipe, suy từ số `major` của `engine_version`; bản lạ dùng engine mới nhất.
 * @param recipe công thức chỉnh sửa
 */
export function engineOf(recipe: Pick<EditRecipe, "engine_version">): Engine {
  return recipe.engine_version.split(".")[0] === "1" ? 1 : 2;
}

/**
 * Tổng EV nhân vào ảnh ở bước 3: nền phơi sáng của ảnh + lớp chuẩn hoá + chỉnh tay.
 * @param recipe công thức chỉnh sửa
 * @param baselineEv nền phơi sáng của ảnh (EV); engine 1 không dùng
 */
function totalEv(recipe: EditRecipe, baselineEv: number): number {
  const { normalize, basic } = recipe;
  const base = engineOf(recipe) === 1 ? 0 : baselineEv;
  return base + normalize.ev * normalize.strength + basic.exposure;
}

/** Tham số bước 5–6 cho shader hiển thị (khớp `pa_color::ToneMap`). */
export interface ToneUniforms {
  /** Chọn nhánh công thức trong shader. */
  engine: Engine;
  /** Engine 1: `[k, 0, 0]` với `k` là hệ số tương phản. Engine 2: `[power, gain, knee]`. */
  params: [number, number, number];
}

/**
 * Đường cong engine 2 `y = gain · x^power / (x^power + knee)`: ghim xám 0,18 và điểm trắng.
 * @param exposureEv tổng EV đã nhân vào ảnh, gồm nền phơi sáng
 * @param contrast thanh Tương phản, -100..100
 * @returns `[power, gain, knee]`
 */
export function filmCurve(exposureEv: number, contrast: number): [number, number, number] {
  const power = 1.6 * 2 ** (Math.max(-100, Math.min(100, contrast)) / 160);
  const white = Math.max(2 ** exposureEv, 1.2) ** power;
  const gray = 0.18 ** power;
  const knee = ((1 - 0.18) * gray * white) / (0.18 * white - gray);
  return [power, (white + knee) / white, knee];
}

/**
 * Tham số Tương phản + tone map của một recipe trên một ảnh.
 * @param recipe công thức chỉnh sửa
 * @param baselineEv nền phơi sáng của ảnh (EV)
 */
export function computeToneUniforms(recipe: EditRecipe, baselineEv: number): ToneUniforms {
  const { contrast } = recipe.basic;
  const engine = engineOf(recipe);
  return {
    engine,
    params:
      engine === 1 ? [1 + contrast / 200, 0, 0] : filmCurve(totalEv(recipe, baselineEv), contrast),
  };
}

/**
 * Nhiệt độ màu (Kelvin) do lớp chuẩn hoá đặt, đã tính độ mạnh, trước khi cộng chỉnh tay.
 * @param recipe công thức chỉnh sửa; 6500 khi ảnh chưa được cân
 */
export function normalizedTemp({ normalize }: EditRecipe): number {
  return 6500 + (normalize.temp - 6500) * normalize.strength;
}

/** Tham số bước 4 cho shader hiển thị (khớp `LocalTone` và `Endpoints` trong `pa_color::zones`). */
export interface ZoneUniforms {
  /** Tổng phơi sáng (EV, gồm nền của ảnh), cộng vào nền sáng của mask. */
  ev: number;
  /** Mức đổi sáng của Highlights ở trọng số 1 (EV, có dấu). */
  highlights: number;
  /** Mức đổi sáng của Shadows ở trọng số 1 (EV, có dấu). */
  shadows: number;
  /** Mức đổi sáng của Whites ở trọng số 1 (EV, có dấu). */
  whites: number;
  /** Lượng cộng vào điểm đen, scene-linear (≥ 0). */
  lift: number;
  /** Lượng trừ khỏi điểm đen, scene-linear (≥ 0). */
  crush: number;
}

/**
 * Đổi các thanh trượt của bước 4 (-100..100) sang tham số shader.
 * @param recipe công thức chỉnh sửa
 * @param baselineEv nền phơi sáng của ảnh (EV)
 */
export function computeZoneUniforms(recipe: EditRecipe, baselineEv: number): ZoneUniforms {
  const { highlights, shadows, whites, blacks } = recipe.basic;
  return {
    ev: totalEv(recipe, baselineEv),
    highlights: (highlights / 100) * 1.25,
    shadows: (shadows / 100) * 2,
    whites: (whites / 100) * 1.25,
    lift: Math.max(0, blacks / 100) * (engineOf(recipe) === 1 ? 0.008 : 0.023),
    crush: Math.max(0, -blacks / 100) * 0.015,
  };
}

/**
 * Tính ma trận gộp bước 2 (WB Bradford) + bước 3 (Exposure `2^EV`) dưới dạng mảng 9 phần tử
 * theo thứ tự cột (column-major) để truyền thẳng cho `gl.uniformMatrix3fv(..., false, mat)`.
 * @param recipe công thức chỉnh sửa
 * @param baselineEv nền phơi sáng của ảnh (EV)
 */
export function computeWbExposureMat3ColMajor(
  recipe: EditRecipe,
  baselineEv: number,
): Float32Array {
  const temp = Math.max(2000, Math.min(25000, normalizedTemp(recipe) + recipe.basic.temp_offset));
  const tint = Math.max(
    -150,
    Math.min(150, recipe.normalize.tint * recipe.normalize.strength + recipe.basic.tint_offset),
  );

  const srcLms = mulVec(BRADFORD, tempTintToXyz(temp, tint));
  const dstLms = mulVec(BRADFORD, tempTintToXyz(6500, 0));
  const diag: Mat3 = [
    [dstLms[0] / Math.max(1e-6, srcLms[0]), 0, 0],
    [0, dstLms[1] / Math.max(1e-6, srcLms[1]), 0],
    [0, 0, dstLms[2] / Math.max(1e-6, srcLms[2])],
  ];
  const catXyz = mulMat(BRADFORD_INV, mulMat(diag, BRADFORD));
  const m = mulMat(XYZ_TO_REC2020, mulMat(catXyz, REC2020_TO_XYZ));
  const s = 2 ** totalEv(recipe, baselineEv);

  // Chuyển sang column-major cho GLSL `mat3`.
  return new Float32Array([
    m[0][0] * s,
    m[1][0] * s,
    m[2][0] * s,
    m[0][1] * s,
    m[1][1] * s,
    m[2][1] * s,
    m[0][2] * s,
    m[1][2] * s,
    m[2][2] * s,
  ]);
}

/** Giới hạn của thanh Nhiệt độ (K) và phần chỉnh tay của thanh Ngả màu. */
const TEMP_RANGE = [2000, 25_000] as const;
const TINT_LIMIT = 100;

/**
 * Phần chỉnh tay cân bằng trắng để một màu thành trung tính (phép ngược của ma trận WB ở
 * {@link computeWbExposureMat3ColMajor}).
 * @param recipe công thức đang có, để trừ phần đã cân theo cảnh
 * @param rgb màu Rec.2020 tuyến tính của chỗ phải trắng hoặc xám, trước cân bằng trắng; cả ba kênh > 0
 * @returns `temp_offset` (K, tròn 10) và `tint_offset` (-100..100), đã kẹp vào khoảng của thanh trượt
 */
export function neutralOffsets(
  recipe: EditRecipe,
  rgb: [number, number, number],
): { temp_offset: number; tint_offset: number } {
  const lmsOf = (c: [number, number, number]) => mulVec(BRADFORD, mulVec(REC2020_TO_XYZ, c));
  const pixel = lmsOf(rgb);
  const white = lmsOf([1, 1, 1]);
  const target = mulVec(BRADFORD, tempTintToXyz(6500, 0));
  // Nguồn sáng làm màu này ra đúng trắng Rec.2020.
  const [x, y, z] = mulVec(BRADFORD_INV, [
    (pixel[0] * target[0]) / white[0],
    (pixel[1] * target[1]) / white[1],
    (pixel[2] * target[2]) / white[2],
  ]);
  const [u, v] = xyToUv(x / (x + y + z), y / (x + y + z));
  const locus = (log2Temp: number) => xyToUv(...planckXy(2 ** log2Temp));
  const distance = (log2Temp: number) => {
    const [lu, lv] = locus(log2Temp);
    return Math.hypot(u - lu, v - lv);
  };
  // Khoảng cách tới quỹ tích chỉ có một đáy trong khoảng này.
  let lo = Math.log2(TEMP_RANGE[0]);
  let hi = Math.log2(TEMP_RANGE[1]);
  for (let i = 0; i < 60; i++) {
    const a = lo + (hi - lo) / 3;
    const b = hi - (hi - lo) / 3;
    if (distance(a) < distance(b)) hi = b;
    else lo = a;
  }
  const temp = 2 ** lo;
  // Hướng pháp tuyến lấy như `tempTintToXyz`: dương là phía tint âm.
  const [u0, v0] = locus(lo);
  const [u1, v1] = xyToUv(...planckXy(temp + Math.max(1, temp * 0.005)));
  const len = Math.max(1e-12, Math.hypot(u1 - u0, v1 - v0));
  const duv = ((u - u0) * -(v1 - v0) + (v - v0) * (u1 - u0)) / len;
  const tint = -duv * 3000 - recipe.normalize.tint * recipe.normalize.strength;
  return {
    temp_offset: Math.round(temp / 10) * 10 - Math.round(normalizedTemp(recipe)),
    tint_offset: Math.round(Math.max(-TINT_LIMIT, Math.min(TINT_LIMIT, tint))),
  };
}

function clamp01(v: number): number {
  return Math.max(0, Math.min(1, v));
}

function applyParametric(x: number, p: ParametricCurve): number {
  if (p.s === 0 && p.d === 0 && p.l === 0 && p.h === 0) return x;
  const bump = (center: number, width: number) => {
    const d = (x - center) / width;
    return Math.exp(-d * d) * x * (1 - x) * 4;
  };
  const delta =
    (p.s / 100) * 0.18 * bump(0.18, 0.22) +
    (p.d / 100) * 0.18 * bump(0.38, 0.24) +
    (p.l / 100) * 0.18 * bump(0.62, 0.24) +
    (p.h / 100) * 0.18 * bump(0.82, 0.22);
  return clamp01(x + delta);
}

/**
 * Spline Fritsch–Carlson đơn điệu đi qua các điểm; dưới hai điểm thì là đường chéo.
 * @param points các điểm `[x, y]`, thứ tự nào cũng được
 */
function splineThrough(points: ToneCurve["points_rgb"]): (x: number) => number {
  const raw =
    points.length >= 2
      ? points
          .map(([x, y]): [number, number] => [clamp01(x), clamp01(y)])
          .sort((a, b) => a[0] - b[0])
      : ([
          [0, 0],
          [1, 1],
        ] as Array<[number, number]>);

  const pts: Array<[number, number]> = [];
  for (const p of raw) {
    const last = pts[pts.length - 1];
    if (last && Math.abs(p[0] - last[0]) < 1e-5) {
      pts[pts.length - 1] = p;
    } else {
      pts.push(p);
    }
  }
  if (pts.length < 2) {
    pts.length = 0;
    pts.push([0, 0], [1, 1]);
  }

  const n = pts.length;
  const pt = (i: number): [number, number] => pts[i] ?? [0, 0];
  const at = (arr: Float64Array, i: number): number => arr[i] ?? 0;

  const dx = new Float64Array(n - 1);
  const sec = new Float64Array(n - 1);
  for (let i = 0; i < n - 1; i++) {
    const step = Math.max(1e-6, pt(i + 1)[0] - pt(i)[0]);
    dx[i] = step;
    sec[i] = (pt(i + 1)[1] - pt(i)[1]) / step;
  }

  const slopes = new Float64Array(n);
  slopes[0] = at(sec, 0);
  slopes[n - 1] = at(sec, n - 2);
  for (let i = 1; i < n - 1; i++) {
    const sPrev = at(sec, i - 1);
    const sCurr = at(sec, i);
    if (sPrev * sCurr <= 0) {
      slopes[i] = 0;
    } else {
      const w1 = 2 * at(dx, i) + at(dx, i - 1);
      const w2 = at(dx, i) + 2 * at(dx, i - 1);
      slopes[i] = (w1 + w2) / (w1 / sPrev + w2 / sCurr);
    }
  }
  for (let i = 0; i < n - 1; i++) {
    const s = at(sec, i);
    if (Math.abs(s) < 1e-7) {
      slopes[i] = 0;
      slopes[i + 1] = 0;
    } else {
      const a = at(slopes, i) / s;
      const b = at(slopes, i + 1) / s;
      const r = a * a + b * b;
      if (r > 9) {
        const tau = 3 / Math.sqrt(r);
        slopes[i] = tau * a * s;
        slopes[i + 1] = tau * b * s;
      }
    }
  }

  return (x) => {
    const first = pt(0);
    const last = pt(n - 1);
    if (x <= first[0]) return first[1];
    if (x >= last[0]) return last[1];
    let lo = 0;
    let hi = n - 1;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (pt(mid)[0] <= x) lo = mid;
      else hi = mid;
    }
    const pLo = pt(lo);
    const pHi = pt(hi);
    const h = Math.max(1e-6, pHi[0] - pLo[0]);
    const t = (x - pLo[0]) / h;
    const t2 = t * t;
    const t3 = t2 * t;
    const h00 = 2 * t3 - 3 * t2 + 1;
    const h10 = t3 - 2 * t2 + t;
    const h01 = -2 * t3 + 3 * t2;
    const h11 = t3 - t2;
    return h00 * pLo[1] + h10 * h * at(slopes, lo) + h01 * pHi[1] + h11 * h * at(slopes, hi);
  };
}

/**
 * Lấy mẫu phần chung cho ba kênh của `ToneCurve` thành bảng 1024 điểm `Float32Array` (tham số + spline
 * Fritsch–Carlson), khớp 1-1 với `pa_color::ToneCurveLut::from_curve`.
 * @param curve đường cong tông màu
 */
export function sampleToneCurve1024(curve: ToneCurve): Float32Array {
  const shared = splineThrough(curve.points_rgb);
  const out = new Float32Array(CURVE_SAMPLES);
  const denom = CURVE_SAMPLES - 1;
  for (let i = 0; i < CURVE_SAMPLES; i++) {
    out[i] = clamp01(shared(applyParametric(i / denom, curve.parametric)));
  }
  return out;
}

/**
 * Bảng của kênh đỏ, lục, lam: phần chung, rồi đường cong riêng của kênh. Khớp `pa_color::ToneCurveLut::channels`.
 * @param curve đường cong tông màu
 * @returns `1024 * 4` số xen kẽ `đỏ, lục, lam, 0`, để nạp thẳng vào texture `RGBA32F`
 */
export function sampleCurveChannels(curve: ToneCurve): Float32Array {
  const shared = sampleToneCurve1024(curve);
  const out = new Float32Array(CURVE_SAMPLES * 4);
  for (const [c, points] of [curve.points_red, curve.points_green, curve.points_blue].entries()) {
    const own = points?.length ? splineThrough(points) : null;
    for (const [i, x] of shared.entries()) out[i * 4 + c] = own ? clamp01(own(x)) : x;
  }
  return out;
}
