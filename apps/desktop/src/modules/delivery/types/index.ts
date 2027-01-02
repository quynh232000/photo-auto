/**
 * @module modules/delivery/types
 * Kiểu dữ liệu của module Soát lỗi, khớp JSON camelCase từ `pa-desktop` (`delivery.rs`, `delivery_tone.rs`).
 */
import type { ScenePhotoView } from "@/modules/normalize";

/** Bộ ảnh sắp giao; cùng tên với nhóm ảnh của màn Xuất. */
export type DeliveryTarget =
  /** Ảnh đã giữ (Pick). */
  | { scope: "pick" }
  /** Ảnh có từ 1 sao. */
  | { scope: "rated" }
  /** Ảnh của một bộ sưu tập. */
  | { scope: "collection"; collectionId: number };

/** Cờ giữ/loại của ảnh. */
export type DeliveryFlag = "none" | "pick" | "reject";

/** Phần thông tin ảnh mà màn này cần (tập con của `Photo`). */
export interface DeliveryPhoto {
  /** Id ảnh. */
  id: number;
  /** Đường dẫn file gốc. */
  sourcePath: string;
  /** Băm file, để lấy ảnh thu nhỏ. */
  fileHash: string;
  /** Giải mã được file gốc hay chỉ có JPEG của máy. */
  decodeSupport: "full" | "preview_only";
  /** Cờ hiện tại. */
  flag: DeliveryFlag;
}

/** Ảnh lệch cảnh ở điểm nào (khớp `ToneIssue`). */
export type ToneIssue =
  | "brighter"
  | "darker"
  | "warmer"
  | "cooler"
  | "pinker"
  | "greener"
  | "stronger"
  | "duller"
  | "other_color"
  | "contrast";

/** Ảnh sáng hoặc màu khác các ảnh cùng cảnh. */
export interface ToneFinding {
  kind: "tone";
  /** Ảnh lệch. */
  photo: ScenePhotoView;
  /** Ảnh cùng cảnh để so. */
  reference: ScenePhotoView;
  /** Lệch ở điểm nào. */
  issues: ToneIssue[];
}

/** Các ảnh gần như y hệt cùng được giao. */
export interface DuplicateFinding {
  kind: "duplicate";
  /** Từ 2 ảnh, theo thứ tự chụp. */
  photos: DeliveryPhoto[];
}

/** Ảnh trong bộ sưu tập nhưng không có trong bộ giao. */
export interface ForgottenFinding {
  kind: "forgotten";
  /** Ảnh bị thiếu. */
  photo: DeliveryPhoto;
  /** Tên bộ sưu tập chứa nó. */
  collection: string;
}

/** Một mục đáng nghi (khớp `Finding`). */
export type Finding = ToneFinding | DuplicateFinding | ForgottenFinding;

/** Kết quả soát (khớp `DeliveryReport`). */
export interface DeliveryReport {
  /** Số ảnh của bộ giao. */
  checked: number;
  /** Số ảnh đã được so sáng và màu với cảnh. */
  toneJudged: number;
  /** Số ảnh có dữ liệu Phân tích AI để tìm ảnh gần trùng. */
  compared: number;
  /** Số mục không báo vì đã đánh dấu "cố ý". */
  ignored: number;
  /** Các mục đáng nghi. */
  findings: Finding[];
}

/** Bộ sưu tập để chọn (tập con của `Collection`). */
export interface DeliveryCollection {
  /** Định danh. */
  id: number;
  /** Tên. */
  name: string;
}
