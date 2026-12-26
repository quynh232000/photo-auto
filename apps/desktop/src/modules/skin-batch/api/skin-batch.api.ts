/**
 * @module modules/skin-batch/api/skin-batch.api
 * Lệnh Rust cho việc áp mức da cho nhiều ảnh.
 */
import type { SkinRetouch } from "@photo-auto/gl-pipeline";
import { command } from "@/core/ipc";
import type { SkinBatchReport, SkinTargets } from "../types";

/**
 * Những ảnh có thể áp và mức da hiện có của chúng.
 * @param photoId ảnh đang mở, để biết cảnh của nó; `null` khi không cần
 */
export const getSkinTargets = (photoId: number | null) =>
  command<SkinTargets>("skin_batch_targets", { photoId });

/**
 * Đặt mức da cho các ảnh (chỉnh sửa khác giữ nguyên) rồi chuẩn bị vùng da ở nền. Recipe đã ghi xong khi lệnh trả về.
 * @param photoIds các ảnh; ảnh đã có đúng mức đó được bỏ qua
 * @param skin mức làm mịn và đều màu (0–100)
 * @returns `null` khi không ảnh nào phải đổi
 */
export const applySkin = (photoIds: number[], skin: SkinRetouch) =>
  command<SkinBatchReport | null>("skin_batch_apply", { photoIds, skin });

/**
 * Trả các ảnh của một lượt về mức trước đó; ảnh đã chỉnh da lại sau lượt đó thì giữ nguyên.
 * @returns số ảnh đã trả về
 */
export const undoSkinBatch = (batchId: number) => command<number>("skin_batch_undo", { batchId });

/** Dừng chuẩn bị vùng da của một lượt; mức da đã áp giữ nguyên. */
export const stopSkinBatch = (batchId: number) => command<void>("skin_batch_cancel", { batchId });

/** Chuẩn bị lại những ảnh bị lỗi của một lượt. */
export const retrySkinBatch = (batchId: number) => command<number>("skin_batch_retry", { batchId });

/** Các lượt áp gần nhất của dự án đang mở, mới nhất trước. */
export const listSkinBatches = () => command<SkinBatchReport[]>("skin_batch_reports");
