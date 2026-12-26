/**
 * @module modules/skin-batch/types
 * Kiểu dữ liệu của việc áp mức da cho nhiều ảnh, khớp JSON camelCase từ `skin_batch.rs`.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";

/** Mức da chung của một ảnh. */
export interface PhotoSkin {
  /** Định danh ảnh. */
  photoId: number;
  /** Mức làm mịn và đều màu (0–100). */
  skin: SkinLevel;
}

/** Những ảnh có thể áp. */
export interface SkinTargets {
  /** Ảnh cùng cảnh với ảnh đang mở, gồm cả nó, trừ ảnh đã loại; rỗng khi ảnh chưa thuộc cảnh nào. */
  scene: number[];
  /** Ảnh gắn cờ Giữ. */
  picked: number[];
  /** Mọi ảnh trừ ảnh đã loại. */
  all: number[];
  /** Những ảnh có mức chung khác 0; ảnh không có ở đây là mức 0. */
  edited: PhotoSkin[];
  /** Những ảnh có người mang mức riêng; áp hàng loạt không đổi các mức đó. */
  personal: number[];
}

/** Một lượt áp. */
export interface SkinBatchReport {
  /** Định danh lượt, chỉ duy nhất trong một dự án. */
  batchId: number;
  /** Lúc áp (Unix ms). */
  createdAt: number;
  /** Mức đã áp. */
  skin: SkinLevel;
  /** Số ảnh đã đổi mức. */
  changed: number;
  /** Số ảnh cần chuẩn bị vùng da. */
  total: number;
  /** Số ảnh đã kết thúc, kể cả lỗi và dừng. */
  completed: number;
  /** Số ảnh không có khuôn mặt: mức da không làm đổi gì. */
  noFace: number;
  /** Số ảnh không chuẩn bị được. */
  failed: number;
  /** Số ảnh bị dừng trước khi chuẩn bị. */
  cancelled: number;
  /** Không còn ảnh nào chờ hay đang chuẩn bị. */
  finished: boolean;
  /** Một lỗi (khi `failed > 0`). */
  error: string | null;
}
