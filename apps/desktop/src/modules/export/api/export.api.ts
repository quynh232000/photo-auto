/**
 * @module modules/export/api/export.api
 * Lệnh IPC phục vụ màn hình Xuất ảnh hàng loạt.
 */
import { command } from "@/core/ipc";
import type { CeremonyFolder, ExportBatchReport, ExportCollection, ExportProfile } from "../types";

/** Mở hộp thoại chọn thư mục đích. */
export const pickExportFolder = () =>
  command<string | null>("pick_folder", { title: "Chọn thư mục lưu ảnh xuất" });

/**
 * Lấy danh sách id ảnh của dự án theo nhóm.
 * @param scope `"pick"` ảnh đã Pick, `"rated"` ảnh có từ 1 sao, `"all"` toàn bộ
 * @returns id ảnh (tối đa 5000, giới hạn trang của `pa-catalog`)
 */
export async function fetchPhotoIds(scope: "pick" | "rated" | "all"): Promise<number[]> {
  const filter = scope === "pick" ? { flag: "pick" } : scope === "rated" ? { minRating: 1 } : {};
  return listPhotoIds(filter);
}

/** Id các ảnh khớp bộ lọc của `library_list_photos` (tối đa 5000). */
async function listPhotoIds(filter: Record<string, unknown>): Promise<number[]> {
  const page = await command<{ items: Array<{ id: number }>; total: number }>(
    "library_list_photos",
    { filter, page: { offset: 0, limit: 5000 } },
  );
  return page.items.map((p) => p.id);
}

/**
 * Id ảnh của một bộ sưu tập, theo thứ tự chụp.
 * @param collectionId bộ sưu tập
 */
export const fetchCollectionPhotoIds = (collectionId: number) => listPhotoIds({ collectionId });

/** Các bộ sưu tập của dự án, cũ nhất trước. */
export const listExportCollections = () => command<ExportCollection[]>("library_collections");

/** Kiểm tra dự án đang mở (`null` nếu chưa mở). */
export const getOpenProject = () =>
  command<{ root: string; name: string } | null>("project_current");

/**
 * Xếp một lô xuất hàng loạt (mỗi ảnh một job trên `pa-jobs`, tên file chốt ngay lúc xếp).
 * @param byCeremony chia ảnh vào thư mục con theo phần lễ
 * @returns id lô (`batchId`)
 */
export const startExportBatch = (
  photoIds: number[],
  destDir: string,
  profile: ExportProfile,
  byCeremony: boolean,
) => command<number>("export_start_batch", { photoIds, destDir, profile, byCeremony });

/**
 * Các thư mục con sẽ có khi xuất `photoIds` chia theo phần lễ, kèm số ảnh. Không tạo thư mục nào.
 * @param photoIds ảnh sẽ xuất
 */
export const previewCeremonyFolders = (photoIds: number[]) =>
  command<CeremonyFolder[]>("export_ceremony_folders", { photoIds });

/**
 * Tạm dừng một lô xuất: ảnh đang render chạy nốt, ảnh còn lại chờ (bền qua lần mở app).
 * @param batchId id lô trả từ {@link startExportBatch}
 */
export const pauseExport = (batchId: number) => command<void>("export_pause", { batchId });

/**
 * Chạy tiếp một lô xuất đã tạm dừng.
 * @param batchId id lô
 */
export const resumeExport = (batchId: number) => command<void>("export_resume", { batchId });

/**
 * Huỷ một lô xuất; file đã xuất được giữ nguyên.
 * @param batchId id lô
 */
export const cancelExport = (batchId: number) => command<void>("export_cancel", { batchId });

/**
 * Xếp lại các ảnh lỗi của một lô.
 * @param batchId id lô
 * @returns số ảnh được xếp lại
 */
export const retryFailedExport = (batchId: number) =>
  command<number>("export_retry_failed", { batchId });

/** Báo cáo các lô xuất gần nhất (tối đa 20), mới nhất trước. */
export const listExportBatches = () => command<ExportBatchReport[]>("export_batches");

/** Xoá các lô đã kết thúc khỏi lịch sử (không xoá file); trả số lô đã xoá. */
export const clearFinishedExports = () => command<number>("export_clear_finished");

/** Mở thư mục `path` trong trình quản lý file của hệ điều hành. */
export const revealFolder = (path: string) => command<void>("reveal_folder", { path });
