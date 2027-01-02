/**
 * @module gl-pipeline/effects
 * Hiệu ứng cả ảnh (05-pipeline-spec §2.2): đổi Độ trong, viền ảnh, hạt phim, khử nhiễu của recipe thành uniform cho
 * `ZONES_GLSL`, `LOCAL_GLSL` và `EFFECTS_GLSL`. Cùng công thức với `crates/pa-color/src/{effects,zones,local}.rs`; đổi
 * một bên là phải đổi bên kia.
 */
import { isIdentityCrop } from "./crop";
import { DENOISE_TAPS } from "./shaders";
import type { EditRecipe, Effects } from "./types";

/** Không có hiệu ứng nào. */
export const NO_EFFECTS: Readonly<Effects> = Object.freeze({
  clarity: 0,
  vignette: 0,
  grain: 0,
  denoise: 0,
});

/** Các hiệu ứng của một recipe; mọi số bằng 0 khi recipe không có. */
export function effectsOf(recipe: Pick<EditRecipe, "effects">): Readonly<Effects> {
  return recipe.effects ?? NO_EFFECTS;
}

/**
 * Recipe với các hiệu ứng này. Mọi số bằng 0 thì bỏ hẳn trường `effects`, như Rust lưu, để bản đọc lại so ra vẫn bằng.
 */
export function withEffects(
  { effects: _, ...rest }: EditRecipe,
  effects: Readonly<Effects>,
): EditRecipe {
  return Object.values(effects).some((v) => v !== 0) ? { ...rest, effects: { ...effects } } : rest;
}

/**
 * Hiệu ứng của một ảnh sau khi nhận preset hay bản sao chép. Khử nhiễu tuỳ từng ảnh chụp: nguồn không có thì ảnh giữ
 * mức của mình. Cùng quy tắc với `EditRecipe::apply_preset` ở Rust.
 */
export function mergeEffects(
  source: Pick<EditRecipe, "effects">,
  own: Pick<EditRecipe, "effects">,
): Effects {
  const next = effectsOf(source);
  return { ...next, denoise: next.denoise || effectsOf(own).denoise };
}

/** Recipe cần mask sáng tối của ảnh (Vùng sáng, Vùng tối, Độ trong). */
export const needsToneMask = (recipe: Pick<EditRecipe, "basic" | "effects">) =>
  recipe.basic.highlights !== 0 || recipe.basic.shadows !== 0 || effectsOf(recipe).clarity !== 0;

/** Độ trong cho shader: phần chi tiết cộng thêm (dương) hoặc bớt đi (âm). */
export function clarityGain(recipe: Pick<EditRecipe, "effects">): number {
  const { clarity } = effectsOf(recipe);
  return (clarity / 100) * (clarity < 0 ? 0.6 : 0.7);
}

/** Uniform của viền ảnh. */
export interface VignetteUniforms {
  /** `(mức đổi sáng ở góc khung EV, tâm khung)`; mức 0 là tắt. Tâm theo đơn vị cạnh dài. */
  place: [number, number, number];
  /** Ma trận 2×2 theo cột, đổi độ lệch khỏi tâm sang toạ độ khung, dài 1 ở góc khung. */
  frame: Float32Array;
}

/**
 * Viền ảnh theo khung đã cắt.
 * @param recipe công thức chỉnh sửa
 * @param aspect cỡ ảnh chưa cắt theo đơn vị cạnh dài
 */
export function computeVignette(
  recipe: EditRecipe,
  aspect: readonly [number, number],
): VignetteUniforms {
  const crop = recipe.crop && !isIdentityCrop(recipe.crop) ? recipe.crop : null;
  const { x, y, w, h, angle } = crop ?? { x: 0, y: 0, w: 1, h: 1, angle: 0 };
  const rad = (angle * Math.PI) / 180;
  const [cos, sin] = [Math.cos(rad), Math.sin(rad)];
  const sx = Math.SQRT2 / Math.max(w * aspect[0], 1e-4);
  const sy = Math.SQRT2 / Math.max(h * aspect[1], 1e-4);
  const share = Math.min(1, Math.max(-1, effectsOf(recipe).vignette / 100));
  return {
    place: [share * 2, (x + w / 2) * aspect[0], (y + h / 2) * aspect[1]],
    frame: new Float32Array([cos * sx, sin * sy, -sin * sx, cos * sy]),
  };
}

/** Uniform của phép khử nhiễu. */
export interface DenoiseUniforms {
  /** Nghịch đảo bình phương ngưỡng của phần sáng và phần màu; `(0, 0)` là tắt. */
  inverse: [number, number];
  /** Khoảng cách giữa các điểm lấy mẫu, theo UV. */
  step: [number, number];
}

/** Các điểm lấy mẫu `(x, y, trọng số)`: 24 điểm đầu cho cả sáng và màu, 16 điểm sau chỉ cho màu. */
export const DENOISE_OFFSETS: Float32Array = (() => {
  const taps: number[] = [];
  for (let y = -2; y <= 2; y++) {
    for (let x = -2; x <= 2; x++) {
      if (x !== 0 || y !== 0) taps.push(x, y, Math.exp(-(x * x + y * y) / 6));
    }
  }
  const far = [
    [6, 0],
    [4, 4],
    [6, 3],
    [3, 6],
  ] as const;
  for (const [x, y] of far) {
    taps.push(x, y, 0.35, -y, x, 0.35, -x, -y, 0.35, y, -x, 0.35);
  }
  if (taps.length !== DENOISE_TAPS * 3) throw new Error("Sai số điểm lấy mẫu khử nhiễu");
  return new Float32Array(taps);
})();

/**
 * Khử nhiễu.
 * @param recipe công thức chỉnh sửa
 * @param width số cột của ảnh trên GPU (px)
 * @param height số hàng của ảnh trên GPU (px)
 */
export function computeDenoise(recipe: EditRecipe, width: number, height: number): DenoiseUniforms {
  const strength = Math.min(1, effectsOf(recipe).denoise / 100);
  if (!(strength > 0)) return { inverse: [0, 0], step: [0, 0] };
  const step = Math.max(1, Math.round(Math.max(width, height) / 3400));
  const luma = strength * Math.sqrt(strength) * 0.16 * (1 + 0.4 * (step - 1));
  const color = luma * 2.5;
  return {
    inverse: [1 / (luma * luma), 1 / (color * color)],
    step: [step / width, step / height],
  };
}

/** Số ô hạt phim dọc theo cạnh dài của ảnh. */
const GRAIN_CELLS = 2000;

/**
 * Hạt phim cho shader: `(biên độ, đổi UV sang ô hạt)`; biên độ 0 là tắt.
 * @param recipe công thức chỉnh sửa
 * @param width số cột của ảnh (px)
 * @param height số hàng của ảnh (px)
 * @param zoom số điểm ảnh nguồn trên mỗi điểm vẽ ra: ảnh vẽ nhỏ lại thì hạt nhạt đi, như khi thu nhỏ ảnh thật
 */
export function computeGrain(
  recipe: EditRecipe,
  width: number,
  height: number,
  zoom: number,
): [number, number, number] {
  const strength = Math.min(1, effectsOf(recipe).grain / 100);
  if (!(strength > 0)) return [0, 0, 0];
  const perPx = GRAIN_CELLS / Math.max(width, height);
  return [(strength * 0.11) / Math.max(1, perPx * zoom), width * perPx, height * perPx];
}
