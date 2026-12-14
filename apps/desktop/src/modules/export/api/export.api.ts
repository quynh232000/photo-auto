/**
 * @module modules/export/api/export.api
 * Lệnh IPC phục vụ màn hình Xuất ảnh hàng loạt.
 */
import { command } from "@/core/ipc";
import type { ExportBatchReport, ExportProfile } from "../types";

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
  const page = await command<{ items: Array<{ id: number }>; total: number }>(
    "library_list_photos",
    { filter, page: { offset: 0, limit: 5000 } },
  );
  return page.items.map((p) => p.id);
}

/** Kiểm tra dự án đang mở (`null` nếu chưa mở). */
export const getOpenProject = () =>
  command<{ root: string; name: string } | null>("project_current");

/** Bắt đầu một lô xuất hàng loạt trên `pa-jobs`; trả `jobId`. */
export const startExportBatch = (photoIds: number[], destDir: string, profile: ExportProfile) =>
  command<number>("export_start_batch", { photoIds, destDir, profile });

/** Tạm dừng hàng đợi xuất. */
export const pauseExport = () => command<void>("export_pause");

/** Tiếp tục hàng đợi xuất. */
export const resumeExport = () => command<void>("export_resume");

/** Huỷ job xuất theo `jobId`. */
export const cancelExport = (jobId: number) => command<void>("export_cancel", { jobId });

/** Lấy báo cáo tiến độ/kết quả lượt xuất gần nhất. */
export const getExportReport = () => command<ExportBatchReport | null>("export_report");

/** Mở thư mục `path` trong trình quản lý file của hệ điều hành. */
export const revealFolder = (path: string) => command<void>("reveal_folder", { path });
