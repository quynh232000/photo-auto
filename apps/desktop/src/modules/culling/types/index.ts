/**
 * @module modules/culling/types
 * Kiểu dữ liệu của module Culling, khớp JSON camelCase từ `pa-catalog`, `pa-culling` và
 * `pa-desktop`.
 */

/** Cờ của ảnh, cũng là giá trị đề xuất của AI. */
export type CullingFlag = "none" | "pick" | "reject";

/** Lý do của đề xuất (khớp `Reason` ở `pa-culling`). */
export type CullingReason =
  | "best_in_burst"
  | "better_in_burst"
  | "eyes_closed"
  | "good_single"
  | "low_score"
  | "blurry"
  | "overexposed"
  | "underexposed";

/** Điểm thành phần 0..1, 1 = tốt (khớp `QualityScore` ở `pa-culling`). */
export interface ScoreParts {
  /** Điểm tổng. */
  overall: number;
  /** Độ nét. */
  sharpness: number;
  /** Độ nét đo trên khuôn mặt (`true`) hay toàn ảnh. */
  sharpnessFromFace: boolean;
  /** Mở mắt so với chính người đó ở tấm khác cùng nhóm; `null` với ảnh lẻ hoặc khi không khớp được mặt. */
  eyesOpen: number | null;
  /** Không mờ chuyển động. */
  steadiness: number;
  /** Phơi sáng không mất chi tiết. */
  exposure: number;
  /** Mặt nhìn thẳng; `null` khi không có mặt. */
  frontalness: number | null;
}

/** Điểm, đề xuất và nhóm của một ảnh (khớp `StoredScore` ở `pa-catalog`). */
export interface PhotoScore {
  /** Id ảnh. */
  photoId: number;
  /** Nhóm chụp liên tiếp; `null` = ảnh lẻ. */
  burstId: number | null;
  /** Số ảnh trong nhóm (0 với ảnh lẻ). */
  burstSize: number;
  /** Là ảnh tốt nhất nhóm. */
  isBest: boolean;
  /** Điểm tổng 0..1. */
  overall: number;
  /** AI đề xuất gì (có thể khác cờ hiện tại khi người dùng đã tự quyết định). */
  suggestion: CullingFlag;
  /** Điểm thành phần và lý do. */
  detail: { parts: ScoreParts; reasons: CullingReason[] };
}

/** Kết quả culling của dự án (khớp `CullingOverview` ở Rust). */
export interface CullingOverview {
  /** Độ nghiêm 0..1 của lần lọc gần nhất. */
  strictness: number;
  /** Điểm của từng ảnh; rỗng khi chưa lọc lần nào. */
  scores: PhotoScore[];
}

/** Kết quả một lần lọc (khớp `CullingSummary` ở Rust). */
export interface CullingSummary {
  /** Số ảnh đã chấm. */
  scored: number;
  /** Số ảnh bỏ qua vì chưa phân tích. */
  skipped: number;
  /** Số nhóm chụp liên tiếp. */
  bursts: number;
  /** Số ảnh AI đặt Pick. */
  picked: number;
  /** Số ảnh AI đặt Reject. */
  rejected: number;
}

/** Phần thông tin ảnh mà màn duyệt nhóm cần (tập con của `Photo`). */
export interface BurstPhoto {
  /** Id ảnh. */
  id: number;
  /** Đường dẫn file gốc. */
  sourcePath: string;
  /** Mã băm, dùng làm tên file cache. */
  fileHash: string;
  /** Cờ hiện tại. */
  flag: CullingFlag;
  /** Ai quyết định cờ. */
  flagSource: "user" | "ai";
}
