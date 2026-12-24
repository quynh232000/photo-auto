/**
 * @module modules/engine/api/engine.keys
 * Khoá React Query của module Nền màu.
 */

/** Nhà máy khoá cache của module `engine`. */
export const engineKeys = {
  /** Gốc chung của module. */
  all: ["engine"] as const,
  /** Tình trạng nền màu của dự án đang mở; làm mới sau khi recipe của ảnh nào đó đổi engine. */
  status: () => [...engineKeys.all, "status"] as const,
};
