/**
 * @module modules/export
 * Public API của module Xuất ảnh hàng loạt (Phase 2).
 * - `ExportWorkspace`: trang `/export`.
 * - `ExportDialog` + `ExportProgressDock`: gắn một lần ở layout gốc; mở hộp thoại bằng
 *   `openExportDialog({ currentPhotoId, currentFileName })` từ bất cứ màn nào.
 */
export { ExportDialog } from "./components/export-dialog";
export { ExportProgressDock } from "./components/export-progress-dock";
export { ExportWorkspace } from "./components/export-workspace";
export { type ExportDialogContext, openExportDialog } from "./store/export.store";
export type {
  ConflictPolicy,
  ExportBatchReport,
  ExportFormat,
  ExportPhotoError,
  ExportProfile,
} from "./types";
