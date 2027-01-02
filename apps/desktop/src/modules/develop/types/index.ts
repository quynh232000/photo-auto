/**
 * @module modules/develop/types
 * Kiểu dữ liệu IPC của module Develop, khớp JSON camelCase từ `pa-desktop` và `pa-catalog`.
 */
import type { EditRecipe, SkinFace, TileRegion } from "@photo-auto/gl-pipeline";

/** Phần thông tin của `Photo` mà màn này cần. */
export interface DevelopPhoto {
  /** Định danh ảnh. */
  id: number;
  /** Đường dẫn file gốc. */
  sourcePath: string;
  /** Mã băm hex của file (tên của thumbnail và ảnh xem trước trong cache). */
  fileHash: string;
  /** Số sao (0–5). */
  rating: number;
  /** Cờ Pick/Reject/None. */
  flag: string;
  /** Nhãn màu. */
  colorLabel: string;
  /** Dòng máy ảnh. */
  cameraModel: string;
  /** Ống kính. */
  lens: string;
  /** ISO. */
  iso: number | null;
  /** Khẩu độ. */
  aperture: number | null;
  /** Tốc độ màn trập (giây). */
  shutterS: number | null;
  /** Tiêu cự (mm). */
  focalMm: number | null;
  /** Chiều rộng ảnh gốc (px, trước khi xoay theo EXIF). */
  width: number;
  /** Chiều cao ảnh gốc (px, trước khi xoay theo EXIF). */
  height: number;
  /** Mã hướng EXIF (1 = thường, 5–8 = xoay 90°). */
  orientation: number;
  /** `preview_only`: ảnh vẽ từ file JPEG vì không có RAW hoặc máy ảnh chưa được hỗ trợ. */
  decodeSupport: "full" | "preview_only";
}

/** Một mảng dữ liệu nhị phân tải từ `FrameServer` (ADR-09). */
export interface ArrayLink {
  /** Số cột. */
  width: number;
  /** Số hàng. */
  height: number;
  /** URL HTTP loopback có token phiên. */
  url: string;
}

/** Bản đồ làm mịn da của một ảnh. */
export interface SkinMapReply {
  /** Nơi tải bản đồ (`RGBA8`). */
  map: ArrayLink;
  /** Các khuôn mặt, mặt lớn trước. */
  faces: SkinFace[];
}

/** Mask người của một ảnh; khớp `commands::PersonMaskReply` ở Rust. */
export interface PersonMaskReply {
  /** Nơi tải mask (`R8`, 255 = người). */
  mask: ArrayLink;
  /** Trong ảnh có người. Không có ai thì mask gần như trống: Nền là cả ảnh. */
  found: boolean;
}

/** Mô tả khung ảnh làm việc `RGBA16F` sẵn sàng tải từ `FrameServer` (kích thước tính bằng px). */
export interface FrameDescriptor extends ArrayLink {
  /** Thông tin ảnh. */
  photo: DevelopPhoto;
  /** Nền phơi sáng của ảnh (EV), xem `SourceImage.baselineEv` của `@photo-auto/gl-pipeline`. */
  baselineEv: number;
  /** Mask Highlights / Shadows của ảnh (`RG32F`, 05-pipeline-spec §2 bước 4). */
  mask: ArrayLink;
}

/** Kết quả xoá vật thể trên ảnh làm việc; khớp `commands::RetouchReply` ở Rust. */
export interface RetouchReply {
  /** Các vùng đã thay đổi (px ảnh làm việc). */
  regions: TileRegion[];
  /** `RGBA16F` của mọi vùng khi chưa xoá, rồi của mọi vùng sau khi xoá; `null` khi không có vùng nào. */
  pixels: ArrayLink | null;
  /** Mask Highlights / Shadows của ảnh đã xoá (`RG32F`). */
  mask: ArrayLink | null;
  /** Lần xoá không dựng được (vị trí trong danh sách) và lý do; những lần sau nó cũng chưa có trong kết quả. */
  failed: { op: number; message: string } | null;
  /** Vị trí những lần bóp eo có mép người không rõ, nên xem kỹ. */
  unclear: number[];
}

/** Recipe đã lưu trong `pa-catalog`. */
export interface StoredRecipe {
  /** Phiên bản schema. */
  schemaVersion: number;
  /** Phiên bản engine màu. */
  engineVersion: string;
  /** Nội dung `EditRecipe`. */
  recipe: EditRecipe;
  /** Thời điểm cập nhật (Unix ms). */
  updatedAt: number;
}

/** Một mục trong lịch sử chỉnh sửa của ảnh. */
export interface HistoryEntry {
  /** Thứ tự (từ 1). */
  seq: number;
  /** Nhãn thao tác. */
  label: string;
  /** Thời điểm lưu (Unix ms). */
  createdAt: number;
}

/** LUT 3D `.cube` đã đọc từ đĩa qua Rust. */
export interface LoadedCubeLut {
  /** Hash nội dung `sha256:<hex>` trong kho LUT của dự án (giá trị của `lut_ref.hash`). */
  hash: string;
  /** Tên hiển thị. */
  name: string;
  /** Kích thước mỗi cạnh (2..65). */
  size: number;
  /** Mảng float phẳng dài `size³ * 3`. */
  data: number[];
}

/** Phần của preset Lightroom mà app chưa làm được (`pa_color::XmpGap`). */
export type XmpGap =
  | "profile"
  | "calibration"
  | "dehaze"
  | "texture"
  | "point_color"
  | "masking"
  | "old_process"
  | "other";

/** Kết quả một lượt nhập preset Lightroom (`presets::XmpImport`). */
export interface XmpImport {
  /** Số preset mới. */
  added: number;
  /** Số preset nhập từ trước, nay đọc được đủ hơn nên thay các số bên trong. */
  updated: number;
  /** Số preset đã có sẵn, y như trong file. */
  unchanged: number;
  /** Tên các file không đọc được. */
  failed: string[];
  /** Những phần app chưa làm được và số preset có phần đó, nhiều nhất trước. */
  gaps: Array<[XmpGap, number]>;
}

/** Một preset: đã lưu trong thư mục dự án (`presets/<id>.json`), hoặc có sẵn trong app. */
export interface PresetItem {
  /** Định danh duy nhất. */
  id: string;
  /** Tên hiển thị. */
  name: string;
  /** Có ghi đè WB/Exposure của ảnh đích khi áp hay không. */
  includeWbExposure: boolean;
  /** Công thức chỉnh màu. */
  recipe: EditRecipe;
  /** Những phần của file `.xmp` mà app chưa làm được; thiếu khi đọc đủ hoặc preset không từ `.xmp`. */
  gaps?: XmpGap[];
  /** Thời điểm tạo (Unix ms); 0 với preset có sẵn. */
  createdAt: number;
  /** Có sẵn trong app: không xoá được. */
  builtin: boolean;
}

/** Kết quả một lượt gửi file preset lên server (event `preset-upload:done`). */
export interface PresetUploadReport {
  /** Số file server đã lưu. */
  sent: number;
  /** Tổng số file cần gửi. */
  total: number;
  /** Lỗi đầu tiên; `null` khi gửi đủ. */
  error: string | null;
}
