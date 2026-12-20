/**
 * @module modules/library/types
 * Kiểu dữ liệu domain của module Thư viện, khớp JSON camelCase từ `pa-catalog`, `pa-jobs`
 * và `pa-desktop`.
 */

/** Thông tin dự án đang mở. */
export interface OpenProjectInfo {
  /** Đường dẫn tuyệt đối thư mục dự án. */
  root: string;
  /** Tên dự án. */
  name: string;
  /** Thời điểm tạo (Unix ms). */
  createdAt: number;
}

/** Thư mục nguồn đã nhập vào dự án. */
export interface Source {
  /** Định danh thư mục nguồn. */
  id: number;
  /** Đường dẫn tuyệt đối. */
  path: string;
  /** Thời điểm thêm (Unix ms). */
  addedAt: number;
}

/** Cờ chọn/loại của ảnh. */
export type Flag = "none" | "pick" | "reject";

/** Nguồn đặt cờ: người dùng hay AI. */
export type FlagSource = "user" | "ai";

/** Nhãn màu (như Lightroom). */
export type ColorLabel = "none" | "red" | "yellow" | "green" | "blue" | "purple";

/** Mức hỗ trợ giải mã RAW. */
export type DecodeSupport = "full" | "preview_only";

/** Một ảnh trong catalog. */
export interface Photo {
  /** Định danh ảnh trong catalog. */
  id: number;
  /** Định danh thư mục nguồn chứa ảnh. */
  sourceId: number;
  /** Đường dẫn file gốc. */
  sourcePath: string;
  /** Đường dẫn JPEG đi kèm, nếu có. */
  sidecarJpegPath: string | null;
  /** Mã băm nhận dạng file (hex, dùng làm tên file cache). */
  fileHash: string;
  /** Kích thước file gốc (byte). */
  fileSize: number;
  /** Hãng máy ảnh. */
  cameraMake: string;
  /** Dòng máy ảnh. */
  cameraModel: string;
  /** Tên ống kính. */
  lens: string;
  /** Thời điểm chụp (Unix giây). */
  captureTime: number | null;
  /** ISO. */
  iso: number | null;
  /** Tốc độ màn trập (giây). */
  shutterS: number | null;
  /** Khẩu độ (số f). */
  aperture: number | null;
  /** Tiêu cự (mm). */
  focalMm: number | null;
  /** Chiều rộng ảnh gốc (px). */
  width: number;
  /** Chiều cao ảnh gốc (px). */
  height: number;
  /** EXIF Orientation (1–8). */
  orientation: number;
  /** Cờ Pick/Reject/None. */
  flag: Flag;
  /** Nguồn đặt cờ. */
  flagSource: FlagSource;
  /** Số sao (0–5). */
  rating: number;
  /** Nhãn màu. */
  colorLabel: ColorLabel;
  /** Mức hỗ trợ giải mã. */
  decodeSupport: DecodeSupport;
  /** Thời điểm nhập (Unix ms). */
  importedAt: number;
}

/** Bộ lọc danh sách ảnh. Trường `undefined` = không lọc theo tiêu chí đó. */
export interface PhotoFilter {
  /** Lọc theo cờ. */
  flag?: Flag;
  /** Lọc ảnh có số sao ≥ giá trị này. */
  minRating?: number;
  /** Lọc theo nhãn màu. */
  colorLabel?: ColorLabel;
  /** Lọc theo thư mục nguồn. */
  sourceId?: number;
}

/** Một trang ảnh kèm tổng số ảnh khớp bộ lọc. */
export interface PhotoPage {
  /** Danh sách ảnh. */
  items: Photo[];
  /** Tổng số ảnh khớp bộ lọc. */
  total: number;
}

/** Kết quả xếp hàng job nhập thư mục nguồn. */
export interface ImportQueued {
  /** Định danh thư mục nguồn. */
  sourceId: number;
  /** Định danh job nhập nền. */
  jobId: number;
}

/** Thống kê số job theo trạng thái trong dự án. */
export interface JobCounts {
  /** Đang chờ chạy. */
  queued: number;
  /** Đang chạy. */
  running: number;
  /** Hoàn thành. */
  done: number;
  /** Thất bại. */
  failed: number;
  /** Đã huỷ. */
  cancelled: number;
}

/** Ảnh chưa có recipe trong catalog mà có sidecar `.pa.json` (khớp `SidecarCandidate` ở Rust). */
export interface SidecarCandidate {
  /** Ảnh trong catalog. */
  photoId: number;
  /** Đường dẫn file sidecar. */
  sidecarPath: string;
  /** Thời điểm sidecar được ghi (Unix ms). */
  exportedAt: number;
  /** Engine màu đã tạo recipe trong sidecar. */
  engineVersion: string;
}

/** Kết quả khôi phục recipe từ sidecar (khớp `RestoreReport` ở Rust). */
export interface SidecarRestoreReport {
  /** Số ảnh đã khôi phục. */
  restored: number;
  /** Số ảnh bỏ qua vì đã có recipe trong catalog. */
  skipped: number;
  /** Lỗi từng ảnh (đã gồm đường dẫn sidecar). */
  errors: string[];
}

/** Sự kiện từ `pa-jobs` phát qua Tauri event `"jobs:event"`. */
export type JobEvent =
  | { type: "enqueued"; id: number; kind: string }
  | { type: "started"; id: number; kind: string; attempt: number }
  | { type: "progress"; id: number; progress: number }
  | { type: "ended"; id: number; status: string; error: string | null }
  | { type: "queuePaused"; paused: boolean };
