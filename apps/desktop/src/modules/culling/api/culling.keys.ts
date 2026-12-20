/**
 * @module modules/culling/api/culling.keys
 * Khoá React Query của module Culling.
 */

/** Nhà máy khoá cache của module `culling`. */
export const cullingKeys = {
  /** Gốc chung của module. */
  all: ["culling"] as const,
  /** Điểm, đề xuất và nhóm của cả dự án. */
  overview: () => [...cullingKeys.all, "overview"] as const,
  /** Gốc của mọi nhóm. */
  burstsRoot: () => [...cullingKeys.all, "burst"] as const,
  /** Ảnh của một nhóm. */
  burst: (burstId: number) => [...cullingKeys.burstsRoot(), burstId] as const,
};
