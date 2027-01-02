/**
 * @module modules/edited-photo/types
 * Kiểu của module Ảnh đã chỉnh; `StoredRecipe` và `LoadedCubeLut` khớp JSON camelCase từ `pa-desktop`.
 */
import type { EditRecipe, Lut3DData } from "@photo-auto/gl-pipeline";

/** Recipe lưu trong catalog. */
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

/** LUT `.cube` 3D đọc từ kho của dự án. */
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

/** LUT sáng tạo sẵn sàng đưa lên GPU. */
export interface CreativeLut {
  /** Hash nội dung `sha256:<hex>` (giá trị của `lut_ref.hash`). */
  hash: string;
  /** Tên hiển thị. */
  name: string;
  /** Dữ liệu LUT phẳng cho `GlColorPipeline`. */
  lut: Lut3DData;
}

/** Ảnh cần vẽ (tập con của `Photo`). */
export interface PhotoToDraw {
  /** Định danh ảnh. */
  id: number;
  /** Mã băm hex của file: tên của ảnh thu nhỏ và ảnh xem trước trong cache. */
  fileHash: string;
  /** `preview_only`: ảnh không có RAW, hoặc máy ảnh chưa được hỗ trợ. */
  decodeSupport: "full" | "preview_only";
}

/** Cỡ hình: `thumbs` là ảnh thu nhỏ 320 px cho lưới và dải ảnh, `previews` là ảnh xem trước 2048 px cho ảnh xem lớn. */
export type PhotoSize = "thumbs" | "previews";

/** Hình đang hiện của một ảnh. */
export interface ShownPicture {
  /** Bề rộng sau khi cắt (px của JPEG); 0 khi mất file ảnh. */
  width: number;
  /** Chiều cao sau khi cắt (px của JPEG); 0 khi mất file ảnh. */
  height: number;
  /** Là JPEG của máy: chưa chỉnh, chưa cắt. */
  original: boolean;
}

/** Recipe đang chỉnh dở ở màn đang mở, mới hơn bản đã lưu. */
export interface LiveRecipes {
  /**
   * Recipe hiện tại của một ảnh.
   * @returns `undefined` khi ảnh đó không đang được chỉnh
   */
  now: (photoId: number) => EditRecipe | undefined;
  /**
   * Báo mỗi khi có recipe đổi.
   * @returns hàm huỷ đăng ký
   */
  subscribe: (onChange: () => void) => () => void;
}
