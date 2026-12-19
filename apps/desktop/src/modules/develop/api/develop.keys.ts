/**
 * @module modules/develop/api/develop.keys
 * Khoá React Query của module Develop.
 */

/** Nhà máy khoá cache cho React Query của module `develop`. */
export const developKeys = {
  /** Gốc chung của module. */
  all: ["develop"] as const,
  /** Khung ảnh làm việc của một ảnh. */
  frame: (photoId: number) => [...developKeys.all, "frame", photoId] as const,
  /** Recipe hiện tại của một ảnh. */
  recipe: (photoId: number) => [...developKeys.all, "recipe", photoId] as const,
  /** Lịch sử chỉnh sửa của một ảnh. */
  history: (photoId: number) => [...developKeys.all, "history", photoId] as const,
  /** LUT sáng tạo trong kho của dự án, theo hash nội dung `sha256:<hex>`. */
  lut: (hash: string) => [...developKeys.all, "lut", hash] as const,
  /** Danh sách preset của dự án hiện tại. */
  presets: () => [...developKeys.all, "presets"] as const,
  /** Danh sách ảnh trong dự án (dùng cho sidebar trái và filmstrip). */
  photoList: () => [...developKeys.all, "photoList"] as const,
};
