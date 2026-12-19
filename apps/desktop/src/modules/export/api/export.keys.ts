/**
 * @module modules/export/api/export.keys
 * Khoá React Query của module Xuất.
 */

/** Khoá truy vấn của module Xuất. */
export const exportKeys = {
  /** Gốc mọi khoá của module. */
  all: ["export"] as const,
  /** Dự án đang mở. */
  project: () => [...exportKeys.all, "project"] as const,
  /** Danh sách id ảnh theo nhóm. */
  ids: (scope: string) => [...exportKeys.all, "ids", scope] as const,
  /** Báo cáo các lô xuất gần nhất. */
  batches: () => [...exportKeys.all, "batches"] as const,
};
