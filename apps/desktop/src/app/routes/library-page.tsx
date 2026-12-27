/**
 * @module app/routes/library-page
 * Route `/library`: ghép module `library` (W1 Nhập & Thư viện) và nối nút Xuất của nó với hộp
 * thoại Xuất (module `export`).
 */
import { openExportDialog } from "@/modules/export";
import { LibraryWorkspace } from "@/modules/library";

/** Trang thư viện ảnh. */
export function LibraryPage() {
  return (
    <LibraryWorkspace
      onExport={(collectionId) =>
        openExportDialog(
          collectionId === undefined ? { scope: "pick" } : { scope: "collection", collectionId },
        )
      }
    />
  );
}
