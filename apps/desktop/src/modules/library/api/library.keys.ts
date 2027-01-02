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
  /** Danh sách bộ sưu tập. */
  collections: () => [...libraryKeys.all, "collections"] as const,
  /** Tất cả các truy vấn danh sách ảnh. */
  photosRoot: () => [...libraryKeys.all, "photos"] as const,
  /** Danh sách ảnh theo bộ lọc cụ thể. */
  photos: (filter: PhotoFilter) => [...libraryKeys.photosRoot(), filter] as const,
  /** Các thân máy. Nằm dưới `photosRoot` để cùng làm mới khi có ảnh mới. */
  cameras: () => [...libraryKeys.photosRoot(), "cameras"] as const,
  /** Số ảnh theo từng cờ, với các điều kiện lọc khác giữ nguyên. Nằm dưới `photosRoot` để cùng làm mới. */
  flagCounts: (filter: PhotoFilter) =>
    [...libraryKeys.photosRoot(), "flag-counts", filter] as const,
  /** Số ảnh đã chỉnh và chưa chỉnh, với các điều kiện lọc khác giữ nguyên. */
  editedCounts: (filter: PhotoFilter) =>
    [...libraryKeys.photosRoot(), "edited-counts", filter] as const,
  /** Ảnh có thể khôi phục recipe từ sidecar `.pa.json`. */
  sidecarCandidates: () => [...libraryKeys.all, "sidecar-candidates"] as const,
  /** Gốc của mọi khoá phân tích AI. */
  analysisRoot: () => [...libraryKeys.all, "analysis"] as const,
  /** Tiến độ phân tích AI của dự án. */
  analysisProgress: () => [...libraryKeys.analysisRoot(), "progress"] as const,
  /** Kết quả phân tích của một ảnh. */
  photoAnalysis: (photoId: number) => [...libraryKeys.analysisRoot(), "photo", photoId] as const,
};
