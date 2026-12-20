/**
 * @module modules/library/api/library.keys
 * Khoá React Query của module Thư viện. Mọi query/invalidation đều đi qua đây.
 */
import type { PhotoFilter } from "../types";

/** Nhà máy khoá cache cho React Query của module `library`. */
export const libraryKeys = {
  /** Gốc chung của module. */
  all: ["library"] as const,
  /** Thông tin dự án đang mở. */
  project: () => [...libraryKeys.all, "project"] as const,
  /** Danh sách thư mục nguồn của dự án hiện tại. */
  sources: () => [...libraryKeys.all, "sources"] as const,
  /** Tất cả các truy vấn danh sách ảnh. */
  photosRoot: () => [...libraryKeys.all, "photos"] as const,
  /** Danh sách ảnh theo bộ lọc cụ thể. */
  photos: (filter: PhotoFilter) => [...libraryKeys.photosRoot(), filter] as const,
  /** Ảnh có thể khôi phục recipe từ sidecar `.pa.json`. */
  sidecarCandidates: () => [...libraryKeys.all, "sidecar-candidates"] as const,
  /** Thống kê hàng đợi job nền. */
  jobCounts: () => [...libraryKeys.all, "job-counts"] as const,
};
