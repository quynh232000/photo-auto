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
  /** Metadata ghi vào file (EXIF/XMP); profile ICC sRGB luôn được nhúng. */
  metadata: ExportMetadataOptions;
}

/** Tuỳ chọn metadata của file xuất (khớp `MetadataOptions` ở `pa-render`). */
export interface ExportMetadataOptions {
  /** Ghi máy ảnh, ống kính, thông số và giờ chụp. */
  camera: boolean;
  /** Tác giả (EXIF Artist, XMP dc:creator); rỗng = không ghi. */
  artist: string;
  /** Bản quyền (EXIF Copyright, XMP dc:rights); rỗng = không ghi. */
  copyright: string;
  /** Tên phần mềm: app (Rust) tự điền khi xếp lô, UI gửi chuỗi rỗng. */
  software: string;
}

/** Lỗi của một ảnh trong lô xuất. */
export interface ExportPhotoError {
  /** Ảnh lỗi (`null` nếu không đọc được payload). */
  photoId: number | null;
  /** Thông điệp lỗi (đã gồm đường dẫn ảnh gốc). */
  message: string;
}

/** Báo cáo một lô xuất, đọc từ `catalog.db` (khớp `ExportBatchReport` ở `pa-desktop`). */
export interface ExportBatchReport {
  /** Định danh lô. */
  batchId: number;
  /** Thư mục đích. */
  destDir: string;
  /** Thời điểm tạo lô (Unix ms). */
  createdAt: number;
  /** Tổng số ảnh trong lô. */
  total: number;
  /** Số ảnh đã kết thúc (thành công + bỏ qua + lỗi + huỷ). */
  completed: number;
  /** Số ảnh đã ghi file. */
  succeeded: number;
  /** Số ảnh bỏ qua (file đã có). */
  skipped: number;
  /** Số ảnh lỗi. */
  failed: number;
  /** Số ảnh bị huỷ. */
  cancelled: number;
  /** Số ảnh đang render. */
  running: number;
  /** Số ảnh đang chờ. */
  queued: number;
  /** `true` khi lô đang tạm dừng (bền qua lần mở app). */
  paused: boolean;
  /** `true` khi không còn ảnh chờ hoặc đang chạy. */
  finished: boolean;
  /** Lỗi từng ảnh (tối đa 200 dòng đầu). */
  errors: ExportPhotoError[];
}
