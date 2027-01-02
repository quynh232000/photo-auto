/**
 * @module modules/batch-edit/lib/messages
 * Câu báo kết quả một lượt áp, dùng chung cho thẻ kết quả và các màn.
 */
import type { BatchEditResult, BatchEditUndone } from "../types";

const count = (n: number) => n.toLocaleString("vi-VN");

/** Báo số ảnh không nhận khung cắt; rỗng khi không có ảnh nào như vậy. */
export const keptCropText = ({ keptCrop }: BatchEditResult) =>
  keptCrop > 0 ? `${count(keptCrop)} ảnh giữ khung cắt của nó vì khác chiều hoặc khác tỉ lệ.` : "";

/** Câu báo khi áp xong mà không ảnh nào đổi, vì lúc đó không có thẻ kết quả. */
export const unchangedText = (result: BatchEditResult) =>
  `Không ảnh nào đổi. ${keptCropText(result) || "Các ảnh này vốn đã như vậy."}`;

/** Kết quả hoàn tác một lượt. */
export function undoneText({ restored, kept }: BatchEditUndone): string {
  const rest = kept > 0 ? `${count(kept)} ảnh giữ nguyên vì bạn đã chỉnh lại sau đó.` : "";
  if (restored > 0) return `Đã trả ${count(restored)} ảnh về như trước. ${rest}`;
  return rest || "Các ảnh đã như trước lượt này rồi.";
}
