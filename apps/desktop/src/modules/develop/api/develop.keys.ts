/**
 * @module modules/develop/api/develop.keys
 * Khoá React Query của module Develop.
 */
import { recipeKeys } from "@/modules/edited-photo";

/** Nhà máy khoá cache cho React Query của module `develop`. */
export const developKeys = {
  /** Gốc chung của module. */
  all: ["develop"] as const,
  /** Recipe của ảnh đang mở và các ảnh đi cùng nó. Nằm dưới gốc của recipe để cùng làm mới. */
  companions: (photoIds: readonly number[]) =>
    [...recipeKeys.all(), "companions", photoIds] as const,
  /** Việc lưu recipe (khoá mutation). */
  saving: () => [...developKeys.all, "saving"] as const,
  /** Gốc của lịch sử mọi ảnh. */
  histories: () => [...developKeys.all, "history"] as const,
  /** Lịch sử chỉnh sửa của một ảnh. */
  history: (photoId: number) => [...developKeys.histories(), photoId] as const,
  /** Các ảnh cùng cảnh với một ảnh. */
  scene: (photoId: number) => [...developKeys.all, "scene", photoId] as const,
  /** Danh sách preset của dự án hiện tại. */
  presets: () => [...developKeys.all, "presets"] as const,
  /** Danh sách ảnh trong dự án. */
  photoList: () => [...developKeys.all, "photoList"] as const,
};
