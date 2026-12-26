/**
 * @module modules/skin-batch/types
 * Kiểu dữ liệu của việc áp mức da cho nhiều ảnh, khớp JSON camelCase từ `skin_batch.rs` và `people.rs`.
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
  /** Áp cho một người thay vì cả ảnh. */
  person: boolean;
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

/** Một khuôn mặt, chỉ bằng ảnh và tâm. */
export interface FaceAt {
  /** Định danh ảnh. */
  photoId: number;
  /** Tâm khuôn mặt, 0–1 theo chiều rộng và chiều cao ảnh đã xoay đúng chiều. */
  at: [number, number];
}

/** Tiến độ nhận diện khuôn mặt của dự án. */
export interface PeopleStatus {
  /** Số ảnh cần nhận diện. */
  total: number;
  /** Số ảnh đã xong. */
  ready: number;
  /** Số ảnh đang chờ hoặc đang làm. */
  pending: number;
  /** Số ảnh lỗi ở lượt gần nhất. */
  failed: number;
  /** Một lỗi của lượt gần nhất. */
  error: string | null;
}

/** Một khuôn mặt trong kết quả tìm. */
export interface FoundFace extends FaceAt {
  /** Tên ảnh nhỏ của khuôn mặt, cho `paAssetUrl("faces", …)`. */
  chip: string;
  /** Tên file ảnh. */
  fileName: string;
  /** Độ giống người cần tìm. */
  score: number;
}

/** Kết quả tìm một người. */
export interface PersonFound {
  /** Khuôn mặt đem hỏi. */
  face: FoundFace;
  /** Các mặt được coi là cùng người, kém chắc nhất trước. */
  sure: FoundFace[];
  /** Các mặt hơi giống, giống nhất trước. */
  maybe: FoundFace[];
}
