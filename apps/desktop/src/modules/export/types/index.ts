/**
 * @module modules/export/types
 * Kiểu cấu hình và báo cáo xuất hàng loạt, khớp JSON camelCase từ `pa-render` và `pa-desktop`.
 */

/** Định dạng file xuất đầu ra. */
export type ExportFormat = { kind: "jpeg"; quality: number } | { kind: "tiff16" };

/** Chính sách xử lý khi file đích đã tồn tại. */
export type ConflictPolicy = "rename" | "skip" | "overwrite";

/** Cấu hình một lượt xuất hàng loạt. */
export interface ExportProfile {
  /** Định dạng file (JPEG hoặc TIFF 16-bit). */
  format: ExportFormat;
  /** Giới hạn cạnh dài tối đa (px), `null` = giữ nguyên gốc. */
  maxLongEdge: number | null;
  /** Mẫu tên file (`{name}`, `{seq}`). */
  nameTemplate: string;
  /** Xử lý trùng tên. */
  conflict: ConflictPolicy;
}

/** Báo cáo tiến độ và kết quả của lượt xuất gần nhất. */
export interface ExportBatchReport {
  /** Định danh job. */
  jobId: number;
  /** Thư mục đích. */
  destDir: string;
  /** Tổng số ảnh trong lô. */
  total: number;
  /** Số ảnh đã xử lý. */
  completed: number;
  /** Số ảnh xuất thành công. */
  succeeded: number;
  /** Số ảnh bỏ qua. */
  skipped: number;
  /** Số ảnh lỗi. */
  failed: number;
  /** Danh sách thông điệp lỗi. */
  errors: string[];
  /** `true` khi lượt xuất đã kết thúc. */
  finished: boolean;
}
