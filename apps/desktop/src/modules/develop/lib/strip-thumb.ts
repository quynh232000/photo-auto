/**
 * @module modules/develop/lib/strip-thumb
 * Recipe để vẽ một ô của dải ảnh (thuần hàm).
 */
import {
  defaultRecipe,
  type EditRecipe,
  effectsOf,
  localOf,
  NO_EFFECTS,
  withEffects,
  withLocal,
} from "@photo-auto/gl-pipeline";
import { deepEqual } from "@/core/lib/deep-equal";

const UNTOUCHED = defaultRecipe();

/**
 * Phần của recipe thấy được ở cỡ một ô. Bỏ những gì phải có thêm dữ liệu của ảnh (da, vật đã xoá, vùng theo người), những
 * gì quá nhỏ để thấy (hạt phim, nhiễu) và nét cọ, vốn tốn công vẽ.
 * @returns `null` khi ô trông y như JPEG của máy
 */
export function thumbRecipe(recipe: EditRecipe): EditRecipe | null {
  const { clarity, vignette } = effectsOf(recipe);
  const areas = localOf(recipe).filter((a) => a.shape.kind !== "person" && a.strokes.length === 0);
  const { preset_ref: _, ...look } = withEffects(withLocal(recipe, areas), {
    ...NO_EFFECTS,
    clarity,
    vignette,
  });
  const { skin, retouch_ops } = UNTOUCHED;
  const shown = { ...look, skin, retouch_ops };
  const { schema_version, engine_version, camera_profile } = recipe;
  const plain = { ...UNTOUCHED, schema_version, engine_version, camera_profile };
  return deepEqual(shown, plain) ? null : shown;
}
