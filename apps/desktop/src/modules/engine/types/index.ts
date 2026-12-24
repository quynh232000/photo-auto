/**
 * @module modules/engine/types
 * Kiểu dữ liệu của module Nền màu, khớp JSON camelCase từ `pa-desktop` (`engine.rs`).
 */

/** Dự án đang mở còn bao nhiêu ảnh dùng nền màu cũ. */
export interface EngineStatus {
  /** Thư mục dự án, để nhớ người dùng đã trả lời cho dự án nào. */
  root: string;
  /** Số ảnh có recipe của engine màu cũ. */
  outdated: number;
}
