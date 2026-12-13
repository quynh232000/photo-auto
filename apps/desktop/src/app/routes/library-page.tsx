/**
 * @module app/routes/library-page
 * Route `/library`. Sẽ ghép module `library` + `jobs` (01-architecture); hiện là trạng thái trống.
 */
import { EmptyState, Page } from "@/core/ui";

/** Trang thư viện ảnh. */
export function LibraryPage() {
  return (
    <Page title="Thư viện">
      <EmptyState title="Chưa có dự án nào">Tính năng nhập thư mục ảnh sẽ có ở Phase 1.</EmptyState>
    </Page>
  );
}
