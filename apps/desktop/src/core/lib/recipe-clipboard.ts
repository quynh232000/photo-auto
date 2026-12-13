/**
 * @module core/lib/recipe-clipboard
 * Bộ nhớ tạm dùng chung để Copy/Paste `EditRecipe` giữa màn hình Develop và Thư viện
 * mà không cần các module domain import chéo nhau.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";

let copiedRecipe: EditRecipe | null = null;
const listeners = new Set<() => void>();

/** Lưu bản sao sâu của một `EditRecipe` vào bộ nhớ tạm. */
export function copyRecipeToClipboard(recipe: EditRecipe): void {
  copiedRecipe = structuredClone(recipe);
  for (const fn of listeners) fn();
}

/** Lấy bản sao `EditRecipe` đang lưu trong bộ nhớ tạm (`null` nếu chưa copy). */
export function getCopiedRecipe(): EditRecipe | null {
  return copiedRecipe ? structuredClone(copiedRecipe) : null;
}

/** Đăng ký lắng nghe khi bộ nhớ tạm recipe thay đổi. */
export function subscribeRecipeClipboard(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
