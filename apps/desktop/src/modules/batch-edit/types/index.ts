/**
 * @module modules/batch-edit/types
 * Kiểu dữ liệu IPC của module Áp hàng loạt, khớp JSON từ `pa-desktop` (`batch_edit.rs`).
 */

/** Một phần chỉnh sửa mang được sang ảnh khác; khớp `pa_color::EditPart`. */
export type EditPart =
  | "exposure"
  | "white_balance"
  | "tone"
  | "color"
  | "effects"
  | "skin"
  | "areas"
  | "crop";

/** Kết quả một lượt áp. */
export interface BatchEditResult {
  /** Số ảnh đã đổi; ảnh vốn đã như vậy thì không tính. */
  changed: number;
  /** Số ảnh giữ khung cắt của nó vì khác chiều hoặc khác tỉ lệ với ảnh nguồn. */
  keptCrop: number;
}

/** Một lượt áp đã ghi, hoàn tác được. */
export interface BatchEditReport extends BatchEditResult {
  /** Định danh lượt, đánh số lại ở mỗi dự án. */
  batchId: number;
  /** Lúc áp (Unix ms). */
  createdAt: number;
  /** Việc đã làm, vd. `Dán chỉnh sửa`. */
  label: string;
  /** Những phần đã mang theo. */
  parts: EditPart[];
}

/** Kết quả hoàn tác một lượt. */
export interface BatchEditUndone {
  /** Số ảnh đã trả về như trước lượt áp. */
  restored: number;
  /** Số ảnh giữ nguyên vì đã được chỉnh lại sau lượt áp. */
  kept: number;
}
