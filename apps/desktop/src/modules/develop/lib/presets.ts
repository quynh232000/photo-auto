/**
 * @module modules/develop/lib/presets
 * Áp preset lên recipe và nhận ra preset đang áp. Cùng quy tắc với `EditRecipe::apply_preset` ở Rust
 * (05-pipeline-spec §3).
 */
import {
  defaultRecipe,
  type EditRecipe,
  effectsOf,
  mergeEffects,
  NO_EFFECTS,
  withEffects,
} from "@photo-auto/gl-pipeline";
import type { PresetItem } from "../types";

/** Phần của preset quyết định màu. */
type PresetLook = Pick<PresetItem, "recipe" | "includeWbExposure">;

/**
 * Recipe sau khi áp preset. Phơi sáng, cân bằng trắng và khử nhiễu là của từng ảnh nên giữ nguyên, trừ khi preset có
 * mang theo phơi sáng và cân bằng trắng; vùng cắt, da, vật đã xoá và vùng chỉnh riêng không đổi.
 * @param recipe recipe của ảnh
 * @param preset preset cần áp
 */
export function applyPreset(recipe: EditRecipe, preset: PresetLook): EditRecipe {
  const { basic, tone_curve, hsl, lut_ref } = preset.recipe;
  const { exposure, temp_offset, tint_offset } = recipe.basic;
  return {
    ...withEffects(recipe, mergeEffects(preset.recipe, recipe)),
    basic: preset.includeWbExposure
      ? { ...basic }
      : { ...basic, exposure, temp_offset, tint_offset },
    tone_curve: structuredClone(tone_curve),
    hsl: structuredClone(hsl),
    lut_ref: lut_ref ? { ...lut_ref } : null,
  };
}

/**
 * So hai phần của recipe theo giá trị `f32`: recipe do Rust ghi (áp hàng loạt ở Thư viện) lưu 0,03 thành
 * 0,0299999993…, vẫn phải coi là bằng 0,03 của preset.
 */
function sameValues(a: unknown, b: unknown): boolean {
  if (typeof a === "number" && typeof b === "number") return Math.fround(a) === Math.fround(b);
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return a === b;
  const right = b as Record<string, unknown>;
  const entries = Object.entries(a);
  return (
    entries.length === Object.keys(right).length &&
    entries.every(([key, value]) => sameValues(value, right[key]))
  );
}

/** `true` khi áp preset này không làm ảnh đổi gì: nó đang được áp, và chưa chỉnh thêm gì mà preset quản. */
export function isPresetApplied(recipe: EditRecipe, preset: PresetLook): boolean {
  const { basic, tone_curve, hsl, lut_ref } = preset.recipe;
  const { exposure, temp_offset, tint_offset } = recipe.basic;
  const own = preset.includeWbExposure ? {} : { exposure, temp_offset, tint_offset };
  return (
    sameValues({ ...basic, ...own }, recipe.basic) &&
    sameValues(hsl, recipe.hsl) &&
    sameValues(tone_curve, recipe.tone_curve) &&
    sameValues(lut_ref, recipe.lut_ref) &&
    sameValues(mergeEffects(preset.recipe, recipe), effectsOf(recipe))
  );
}

/**
 * Phần của recipe còn lại sau khi áp một preset bất kỳ, để biết lúc nào các ô xem trước phải vẽ lại: kéo Tương phản thì
 * không, đổi Phơi sáng hay vùng cắt thì có. Bỏ khử nhiễu, vì ở cỡ ô không thấy được mà GPU phải làm thêm nhiều.
 */
export function thumbBase(recipe: EditRecipe): EditRecipe {
  const bare = applyPreset(recipe, { recipe: defaultRecipe(), includeWbExposure: false });
  return withEffects(bare, NO_EFFECTS);
}
