/**
 * @module modules/batch-edit/api/batch-edit.api
 * Lệnh Rust áp chỉnh sửa cho nhiều ảnh và hoàn tác cả lượt. Mỗi lệnh ghi mọi ảnh trong một giao dịch: lỗi thì không ảnh
 * nào đổi.
 */
import { command } from "@/core/ipc";
import type { CopiedEdits } from "@/core/lib/recipe-clipboard";
import type { BatchEditReport, BatchEditResult, BatchEditUndone, EditPart } from "../types";

/**
 * Mang các phần đã chọn của một ảnh sang các ảnh khác (05-pipeline-spec §3.1).
 * @param photoIds các ảnh nhận
 * @param source chỉnh sửa của ảnh nguồn
 * @param parts những phần mang theo
 * @param label việc đang làm, ghi vào lịch sử của từng ảnh
 */
export const applyEdits = (
  photoIds: readonly number[],
  source: CopiedEdits,
  parts: readonly EditPart[],
  label: string,
) => command<BatchEditResult>("batch_edit_apply", { photoIds, source, parts, label });

/**
 * Áp một preset cho các ảnh.
 * @param photoIds các ảnh nhận
 * @param id định danh preset
 */
export const applyPreset = (photoIds: readonly number[], id: string) =>
  command<BatchEditResult>("presets_apply", { photoIds, id });

/** Trả các ảnh của một lượt về như trước lượt đó, chỉ ở những phần đã mang theo. */
export const undoBatchEdit = (batchId: number) =>
  command<BatchEditUndone>("batch_edit_undo", { batchId });

/** Các lượt áp gần nhất của dự án đang mở, mới nhất trước. */
export const listBatchEdits = () => command<BatchEditReport[]>("batch_edit_reports");
