/**
 * @module modules/edited-photo/lib/look
 * Chọn phần của recipe vẽ được từ JPEG của máy (thuần hàm). Da, vật đã xoá, bóp eo và vùng theo người cần dữ liệu riêng
 * của ảnh gốc, nên chỉ thấy ở màn Chỉnh màu; {@link undrawnParts} nói rõ thiếu gì.
 */
import {
  defaultRecipe,
  type EditRecipe,
  effectsOf,
  engineOf,
  hasSkinRetouch,
  localOf,
  needsPersonMask,
  retouchOf,
  withEffects,
  withLocal,
} from "@photo-auto/gl-pipeline";
import { deepEqual } from "@/core/lib/deep-equal";
import type { PhotoSize, PhotoToDraw } from "../types";

const UNTOUCHED = defaultRecipe();

/**
 * Vẽ được ảnh theo recipe này từ JPEG của máy. Engine cũ đọc ảnh nguồn JPEG theo cách khác, dựng từ bản thu nhỏ sẽ sai
 * độ sáng.
 */
export const drawsFromJpeg = (
  { decodeSupport }: Pick<PhotoToDraw, "decodeSupport">,
  recipe: Pick<EditRecipe, "engine_version">,
) => decodeSupport === "full" || engineOf(recipe) !== 1;

/**
 * Recipe để vẽ từ JPEG của máy. Ảnh nhỏ bỏ thêm hạt phim, quá nhỏ để thấy, và nét cọ, vốn tốn công vẽ. Khử nhiễu luôn bỏ,
 * vì máy đã khử nhiễu khi ghi JPEG.
 * @param photo ảnh
 * @param recipe recipe của ảnh; `null` khi ảnh chưa có
 * @param size cỡ hình sẽ vẽ
 * @returns `null` khi dùng thẳng JPEG của máy: hình ra y như nó, hoặc không vẽ được từ nó
 */
export function lookOf(
  photo: Pick<PhotoToDraw, "decodeSupport">,
  recipe: EditRecipe | null,
  size: PhotoSize,
): EditRecipe | null {
  return recipe && drawsFromJpeg(photo, recipe) ? visiblePart(recipe, size) : null;
}

/** Phần của recipe thấy được trên JPEG cỡ này; `null` khi không có gì. */
function visiblePart(recipe: EditRecipe, size: PhotoSize): EditRecipe | null {
  const large = size === "previews";
  const { clarity, vignette, grain } = effectsOf(recipe);
  const areas = localOf(recipe).filter(
    (a) => a.shape.kind !== "person" && (large || a.strokes.length === 0),
  );
  const { preset_ref: _, ...look } = withEffects(withLocal(recipe, areas), {
    clarity,
    vignette,
    grain: large ? grain : 0,
    denoise: 0,
  });
  const { skin, retouch_ops } = UNTOUCHED;
  const shown = { ...look, skin, retouch_ops };
  const { schema_version, engine_version, camera_profile } = recipe;
  const plain = { ...UNTOUCHED, schema_version, engine_version, camera_profile };
  return deepEqual(shown, plain) ? null : shown;
}

/**
 * Tên những chỉnh sửa của ảnh mà hình vẽ từ JPEG không cho thấy, để nói với người xem ảnh lớn.
 * @param photo ảnh
 * @param recipe recipe của ảnh
 * @returns rỗng khi hình đã đủ
 */
export function undrawnParts(
  photo: Pick<PhotoToDraw, "decodeSupport">,
  recipe: EditRecipe,
): readonly string[] {
  const ops = retouchOf(recipe);
  return [
    !drawsFromJpeg(photo, recipe) && visiblePart(recipe, "previews") ? "màu đã chỉnh" : "",
    hasSkinRetouch(recipe) ? "làm mịn da" : "",
    ops.some((op) => op.kind === "inpaint") ? "vật đã xoá" : "",
    ops.some((op) => op.kind === "waist" && op.amount > 0) ? "bóp eo" : "",
    needsPersonMask(recipe) ? "vùng Người và Nền" : "",
  ].filter(Boolean);
}
