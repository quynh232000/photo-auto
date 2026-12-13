/**
 * @module app/routes/export-page
 * Route `/export`: ghép module `export` (Phase 2 Xuất ảnh hàng loạt).
 */
import { ExportWorkspace } from "@/modules/export";

/** Trang xuất ảnh hàng loạt. */
export function ExportPage() {
  return <ExportWorkspace />;
}
