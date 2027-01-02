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

/** Ai quyết định cờ: `user` = người dùng (kể cả bỏ cờ), `ai` = người dùng chưa quyết định. */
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
  /** Serial thân máy; `""` nếu file không ghi, `null` nếu chưa đọc. */
  bodySerial: string | null;
  /** Tên ống kính. */
  lens: string;
  /** Thời điểm chụp (Unix giây), đã cộng độ lệch giờ của máy. */
  captureTime: number | null;
  /** Độ lệch giờ (giây) đang nằm trong `captureTime`. */
  clockOffsetS: number;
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
  /** Người dùng đã chỉnh ảnh này. Chỉ được cân theo cảnh thì chưa tính. */
  edited: boolean;
}

/** Độ lệch giờ của một thân máy. */
export interface CameraClock {
  /** Hãng máy. */
  make: string;
  /** Dòng máy. */
  model: string;
  /** Serial thân máy; `""` khi không biết. */
  serial: string;
  /** Số giây cộng vào giờ ghi trong file; dương = đồng hồ máy chạy chậm. */
  offsetS: number;
}

/** Một thân máy trong dự án. */
export interface CameraBody extends CameraClock {
  /** Số ảnh có giờ chụp. */
  photoCount: number;
  /** Giờ chụp ảnh đầu (Unix giây, đã chỉnh). */
  firstTime: number;
  /** Giờ chụp ảnh cuối (Unix giây, đã chỉnh). */
  lastTime: number;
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
  /** Lọc ảnh có điểm AI ≥ giá trị này (0..1). */
  minScore?: number;
  /** Lọc theo bộ sưu tập. */
  collectionId?: number;
  /** `true` chỉ lấy ảnh đã chỉnh, `false` chỉ lấy ảnh chưa chỉnh. */
  edited?: boolean;
  /**
   * Thu gọn nhóm chụp liên tiếp: chỉ hiện ảnh tốt nhất và ảnh đã Pick (bỏ qua khi lọc theo cờ hoặc bộ
   * sưu tập).
   */
  collapseBursts?: boolean;
}

/** Bộ sưu tập: nhóm ảnh có tên do người dùng lập (khớp `Collection` ở `pa-catalog`). */
export interface Collection {
  /** Định danh. */
  id: number;
  /** Tên, duy nhất trong dự án. */
  name: string;
  /** Thời điểm tạo (Unix ms). */
  createdAt: number;
  /** Số ảnh. */
  photoCount: number;
}

/** Mức chắc chắn của một mã hoặc một ảnh khách gửi: chắc chắn, cần người dùng chọn, không có ảnh. */
export type MatchStatus = "found" | "review" | "missing";

/** Kết quả tìm của một mã trong danh sách khách gửi (khớp `CodeMatch` ở Rust). */
export interface CodeMatch {
  /** Mã như khách viết. */
  code: string;
  /** Mức chắc chắn. */
  status: MatchStatus;
  /** Các ảnh khớp. */
  photos: Photo[];
  /** Số ảnh khách muốn: 1, hoặc độ dài của khoảng số. */
  expected: number;
}

/** Kết quả tìm của cả danh sách (khớp `CodeReport` ở Rust). */
export interface CodeReport {
  /** Từng mã theo thứ tự khách viết, không lặp. */
  matches: CodeMatch[];
  /** Các chữ không phải mã ảnh, bị bỏ qua. */
  ignored: string[];
}

/** Các file khách gửi đã tách ra ảnh đọc được (khớp `ClientFiles` ở Rust). */
export interface ClientFiles {
  /** Đường dẫn ảnh đọc được; thư mục đã được mở ra. */
  photos: string[];
  /** Tên các file bị bỏ qua (HEIC, video…). */
  skipped: string[];
}

/** Kết quả tìm ảnh gốc của một ảnh khách gửi (khớp `ImageMatch` ở Rust). */
export interface ImageMatch {
  /** Đường dẫn ảnh khách gửi. */
  path: string;
  /** Ảnh nhỏ của ảnh khách gửi (URL `data:`), rỗng khi không đọc được. */
  thumb: string;
  /** Mức chắc chắn. */
  status: MatchStatus;
  /** Một ảnh khi chắc chắn, hoặc các ảnh để chọn, giống nhất trước. */
  photos: Photo[];
  /** Lý do riêng ảnh này không tìm được. */
  error: string | null;
  /** Số ảnh của dự án đã Phân tích AI nên tìm được. */
  searchable: number;
  /** Tổng số ảnh của dự án. */
  total: number;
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

/** Kết quả lệnh `analysis_start` (khớp `AnalysisStarted` ở Rust). */
export interface AnalysisStarted {
  /** Số ảnh còn thiếu kết quả, kể cả ảnh đã chờ sẵn (0 = đã phân tích hết). */
  queued: number;
}

/** Tiến độ phân tích AI của dự án (khớp `AnalysisProgress` ở Rust). */
export interface AnalysisProgress {
  /** Số ảnh đã đủ kết quả. */
  analyzed: number;
  /** Số ảnh đã phân tích bằng bản AI cũ, chỉ cần cập nhật phần so ảnh giống nhau (nhanh). */
  outdated: number;
  /** Tổng số ảnh. */
  total: number;
  /** Số ảnh đang chờ hoặc đang phân tích. */
  pending: number;
  /** Số ảnh phân tích lỗi. */
  failed: number;
  /** Một lỗi gần nhất (khi `failed > 0`). */
  error: string | null;
}

/** Một khuôn mặt (khớp `Face` ở `pa-ai`); toạ độ 0..1 theo ảnh đã xoay đúng chiều. */
export interface Face {
  /** Độ tin cậy 0..1. */
  score: number;
  /** Khung `[x, y, rộng, cao]`, gốc ở góc trên trái. */
  bbox: [number, number, number, number];
  /** 5 điểm mốc, mỗi điểm hai số `(x, y)`. */
  landmarks: number[];
  /** Độ nét trên mặt (số đo thô); không có khi mặt quá nhỏ. */
  sharpness?: number;
  /** Trạng thái mắt (Face Landmarker v2); không có khi mặt quá nhỏ hoặc là khách ở nền. */
  eyes?: Eyes;
}

/**
 * Trạng thái mắt của một mặt (khớp `Eyes` ở `pa-ai`). Các cặp `[trái, phải]` theo tên blendshape
 * của MediaPipe, mọi hệ số 0..1.
 */
export interface Eyes {
  /** Xác suất vùng cắt là mặt nhìn thấy được; thấp thì các hệ số khác vô nghĩa. */
  presence: number;
  /** Mi khép (nhắm, nhưng cũng cao khi nhìn xuống hoặc cười híp). */
  blink: [number, number];
  /** Nhìn xuống. */
  lookDown: [number, number];
  /** Nheo mắt. */
  squint: [number, number];
  /** Cười. */
  smile: number;
  /** Má nhô khi cười. */
  cheekSquint: number;
  /** Góc nghiêng đầu (độ). */
  roll: number;
}

/** Chỉ số chất lượng thô của ảnh (khớp `GlobalQuality` ở `pa-ai`). */
export interface GlobalQuality {
  /** Độ nét toàn ảnh (số đo thô, cao = nét). */
  sharpness: number;
  /** Độ nét từng ô của lưới 4×4, theo hàng. */
  sharpnessCells: number[];
  /** Độ đồng hướng gradient 0..1 (cao = nghi mờ chuyển động). */
  motionBlur: number;
  /** Tỉ lệ điểm ảnh cháy sáng 0..1. */
  highlightClip: number;
  /** Tỉ lệ điểm ảnh tối đen 0..1. */
  shadowClip: number;
}

/** Kết quả phân tích một ảnh; trường `null` khi chưa phân tích. */
export interface PhotoAnalysis {
  /** Các khuôn mặt, tin cậy nhất trước. */
  faces: Face[] | null;
  /** Chỉ số chất lượng. */
  quality: GlobalQuality | null;
}

/** Sự kiện từ `pa-jobs` phát qua Tauri event `"jobs:event"`. */
export type JobEvent =
  | { type: "enqueued"; id: number; kind: string }
  | { type: "started"; id: number; kind: string; attempt: number }
  | { type: "progress"; id: number; kind: string; progress: number }
  | { type: "ended"; id: number; kind: string; status: string; error: string | null }
  | { type: "queuePaused"; paused: boolean };
