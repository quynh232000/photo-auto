/**
 * @module modules/edited-photo/api/recipe.keys
 * Khoá React Query của recipe và LUT. Nằm dưới gốc `develop`, vì `core/lib/recipe-sync` làm mới recipe theo khoá đó.
 */

/** Nhà máy khoá cho recipe đã lưu và LUT mà chúng dùng. */
export const recipeKeys = {
  /** Gốc của recipe mọi ảnh. */
  all: () => ["develop", "recipe"] as const,
  /** Recipe hiện tại của một ảnh. */
  one: (photoId: number) => [...recipeKeys.all(), photoId] as const,
  /** LUT sáng tạo trong kho của dự án, theo hash nội dung `sha256:<hex>`. */
  lut: (hash: string) => ["develop", "lut", hash] as const,
};
