/**
 * @module app/routes/delivery-page
 * Route `/delivery`: ghép module `delivery` (soát lỗi trước khi giao) và nối nút Xuất của nó với hộp thoại
 * Xuất (module `export`), chọn sẵn đúng bộ ảnh vừa soát.
 */
import { DeliveryWorkspace } from "@/modules/delivery";
import { openExportDialog } from "@/modules/export";

/** Trang soát lỗi trước khi giao. */
export function DeliveryPage() {
  return <DeliveryWorkspace onExport={openExportDialog} />;
}
