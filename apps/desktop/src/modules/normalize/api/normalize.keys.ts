/**
 * @module modules/normalize/api/normalize.keys
 * Khoá React Query của module Cân theo cảnh.
 */

/** Nhà máy khoá cache của module `normalize`. */
export const normalizeKeys = {
  /** Gốc chung của module. */
  all: ["normalize"] as const,
  /** Dự án đang mở. */
  project: () => [...normalizeKeys.all, "project"] as const,
  /** Tiến độ đo ảnh. */
  progress: () => [...normalizeKeys.all, "progress"] as const,
  /** Gốc của mọi thứ đổi theo kết quả cân. */
  results: () => [...normalizeKeys.all, "results"] as const,
  /** Danh sách cảnh và thiết lập. */
  overview: () => [...normalizeKeys.results(), "overview"] as const,
  /** Phần lễ của các cảnh và số ảnh từng phần. */
  ceremonies: () => [...normalizeKeys.results(), "ceremonies"] as const,
  /** Ảnh của một cảnh. */
  scene: (sceneId: number) => [...normalizeKeys.results(), "scene", sceneId] as const,
};
