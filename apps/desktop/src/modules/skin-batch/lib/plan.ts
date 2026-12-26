/**
 * @module modules/skin-batch/lib/plan
 * Tính trước một lượt áp sẽ đổi những ảnh nào, để nút bấm và lời nhắc nói đúng con số.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import type { PhotoSkin } from "../types";

/** Mức gợi ý khi chưa có gì để dựa vào: thấy được mà da vẫn tự nhiên. */
export const SUGGESTED: SkinLevel = { smooth: 40, even: 30 };

/** Mức của ảnh chưa chỉnh da. */
const OFF: SkinLevel = { smooth: 0, even: 0 };

/** Kết quả của {@link planSkin}. */
export interface SkinPlan {
  /** Những ảnh sẽ đổi mức. */
  changing: number[];
  /** Trong đó, số ảnh đang có mức da khác 0 và sẽ bị thay. */
  replaced: number;
}

/** Hai mức da có như nhau không. */
export const sameSkin = (a: SkinLevel, b: SkinLevel) => a.smooth === b.smooth && a.even === b.even;

/** Mức da có làm gì không. */
export const isOn = (skin: SkinLevel) => skin.smooth > 0 || skin.even > 0;

/**
 * Áp `skin` cho `photoIds` thì những ảnh nào đổi.
 * @param edited những ảnh đang có chỉnh da
 */
export function planSkin(
  photoIds: readonly number[],
  edited: readonly PhotoSkin[],
  skin: SkinLevel,
): SkinPlan {
  const levels = new Map(edited.map((e) => [e.photoId, e.skin]));
  const changing = photoIds.filter((id) => !sameSkin(levels.get(id) ?? OFF, skin));
  return { changing, replaced: changing.filter((id) => levels.has(id)).length };
}

/**
 * Mức da chung của các ảnh.
 * @returns `null` khi các ảnh khác mức nhau, hoặc đều chưa chỉnh
 */
export function commonSkin(
  photoIds: readonly number[],
  edited: readonly PhotoSkin[],
): SkinLevel | null {
  const levels = new Map(edited.map((e) => [e.photoId, e.skin]));
  const first = levels.get(photoIds[0] ?? -1);
  if (!first) return null;
  return photoIds.every((id) => sameSkin(levels.get(id) ?? OFF, first)) ? first : null;
}
