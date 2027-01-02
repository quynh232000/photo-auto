/**
 * @module modules/batch-edit/api/batch-edit.keys
 * Khoá React Query của module Áp hàng loạt.
 */

/** Nhà máy khoá cache của module `batch-edit`. */
export const batchEditKeys = {
  /** Gốc chung của module. */
  all: ["batch-edit"] as const,
  /** Các lượt áp gần nhất. */
  reports: () => [...batchEditKeys.all, "reports"] as const,
};
