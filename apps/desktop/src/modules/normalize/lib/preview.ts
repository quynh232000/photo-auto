/**
 * @module modules/normalize/lib/preview
 * Đổi lớp `normalize` của recipe ở phía UI để vẽ thử ngay khi người dùng kéo thanh trượt. Giá trị
 * thật do Rust tính và ghi khi thả tay; công thức ở đây khớp `combine` trong `normalize.rs`.
 */
import { defaultRecipe, type EditRecipe } from "@photo-auto/gl-pipeline";
import type { SceneOffsets } from "../types";

/** Khoảng nhiệt độ màu của `normalize.temp` (khớp `NEUTRAL_TEMP_RANGE` ở `pa-color`, Kelvin). */
const TEMP_RANGE = { min: 2000, max: 24_000 };
/** Biên của tint. */
const MAX_TINT = 150;

const NOT_NORMALIZED = defaultRecipe().normalize;

/** Kẹp `v` vào `[min, max]`. */
const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));

/**
 * Recipe của ảnh khi phần chỉnh của cảnh đổi từ `from` sang `to`.
 * @param recipe recipe đã gồm phần chỉnh `from`
 * @param from phần chỉnh đang nằm trong `recipe`
 * @param to phần chỉnh muốn xem thử
 * @returns chính `recipe` khi không có gì đổi
 */
export function shiftRecipe(recipe: EditRecipe, from: SceneOffsets, to: SceneOffsets): EditRecipe {
  const ev = to.userEv - from.userEv;
  const warmth = to.userWarmth - from.userWarmth;
  const tint = to.userTint - from.userTint;
  if (ev === 0 && warmth === 0 && tint === 0) return recipe;
  const { normalize } = recipe;
  // Mired nhỏ hơn là ấm hơn.
  const mired = clamp(1e6 / normalize.temp - warmth, 1e6 / TEMP_RANGE.max, 1e6 / TEMP_RANGE.min);
  return {
    ...recipe,
    normalize: {
      ...normalize,
      ev: normalize.ev + ev,
      temp: 1e6 / mired,
      tint: clamp(normalize.tint + tint, -MAX_TINT, MAX_TINT),
    },
  };
}

/** Ảnh có độ mạnh đặt riêng, khác `strength` chung của dự án. */
export function hasOwnStrength({ normalize }: EditRecipe, strength: number): boolean {
  return Math.abs(normalize.strength - strength) > 0.005;
}

/**
 * Recipe của ảnh khi độ mạnh chung của dự án đổi từ `from` sang `to`; ảnh đặt độ mạnh riêng giữ
 * nguyên.
 */
export function restrengthRecipe(recipe: EditRecipe, from: number, to: number): EditRecipe {
  if (from === to || hasOwnStrength(recipe, from)) return recipe;
  return { ...recipe, normalize: { ...recipe.normalize, strength: to } };
}

/** Recipe như khi ảnh chưa được cân; mọi chỉnh tay và preset giữ nguyên. */
export function withoutNormalize(recipe: EditRecipe): EditRecipe {
  return { ...recipe, normalize: NOT_NORMALIZED };
}

/** Ảnh có phơi sáng hoặc màu chỉnh tay, cộng thêm lên kết quả cân. */
export function hasOwnAdjust({ basic }: EditRecipe): boolean {
  return basic.exposure !== 0 || basic.temp_offset !== 0 || basic.tint_offset !== 0;
}
