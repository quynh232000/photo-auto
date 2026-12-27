/**
 * @module modules/skin-batch/api/skin-batch.keys
 * Khoá React Query của module Da hàng loạt.
 */

import type { FaceAt } from "../types";

/** Nhà máy khoá cache của module `skin-batch`. */
export const skinBatchKeys = {
  /** Gốc chung của module. */
  all: ["skin-batch"] as const,
  /** Những ảnh có thể áp, nhìn từ một ảnh đang mở. */
  targets: (photoId: number | null) => [...skinBatchKeys.all, "targets", photoId] as const,
  /** Tiến độ nhận diện khuôn mặt. */
  people: () => [...skinBatchKeys.all, "people"] as const,
  /** Các khuôn mặt của một người. */
  person: (of: FaceAt) => [...skinBatchKeys.all, "person", of] as const,
  /** Các lượt áp gần nhất. */
  reports: () => [...skinBatchKeys.all, "reports"] as const,
};
