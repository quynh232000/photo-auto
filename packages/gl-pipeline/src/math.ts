/**
 * @module gl-pipeline/math
 * Phép toán CPU chuẩn bị uniform cho WebGL2, khớp 1-1 với `crates/pa-color`:
 * - Ma trận gộp WB (Planck/Kim 2002 + Bradford CAT) và Exposure `2^EV` trên Rec.2020.
 * - Mức đổi sáng của Highlights / Shadows / Whites / Blacks (bước 4) từ thanh trượt.
 * - Bảng đường cong tông màu 1024 mẫu (tham số + spline Fritsch–Carlson đơn điệu).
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

/** Phơi sáng hiệu dụng của bước 3 (EV): lớp chuẩn hoá cộng chỉnh tay. */
function effectiveEv(recipe: EditRecipe): number {
  return recipe.normalize.ev * recipe.normalize.strength + recipe.basic.exposure;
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
  /** Phơi sáng hiệu dụng (EV), cộng vào nền sáng của mask. */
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
 */
export function computeZoneUniforms(recipe: EditRecipe): ZoneUniforms {
  const { highlights, shadows, whites, blacks } = recipe.basic;
  return {
    ev: effectiveEv(recipe),
    highlights: (highlights / 100) * 1.25,
    shadows: (shadows / 100) * 2,
    whites: (whites / 100) * 1.25,
    lift: Math.max(0, blacks / 100) * 0.008,
    crush: Math.max(0, -blacks / 100) * 0.015,
  };
}

/**
 * Tính ma trận gộp bước 2 (WB Bradford) + bước 3 (Exposure `2^EV`) dưới dạng mảng 9 phần tử
 * theo thứ tự cột (column-major) để truyền thẳng cho `gl.uniformMatrix3fv(..., false, mat)`.
 * @param recipe công thức chỉnh sửa
 */
export function computeWbExposureMat3ColMajor(recipe: EditRecipe): Float32Array {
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
  const s = 2 ** effectiveEv(recipe);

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
 * Lấy mẫu `ToneCurve` thành bảng 1024 điểm `Float32Array` (tham số + spline Fritsch–Carlson),
 * khớp 1-1 với `pa_color::ToneCurveLut`.
 * @param curve đường cong tông màu
 */
export function sampleToneCurve1024(curve: ToneCurve): Float32Array {
  const raw =
    curve.points_rgb.length >= 2
      ? curve.points_rgb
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

  const evalSpline = (x: number) => {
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

  const out = new Float32Array(CURVE_SAMPLES);
  const denom = CURVE_SAMPLES - 1;
  for (let i = 0; i < CURVE_SAMPLES; i++) {
    const x = i / denom;
    out[i] = clamp01(evalSpline(applyParametric(x, curve.parametric)));
  }
  return out;
}
