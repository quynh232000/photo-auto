/**
 * @module app/routes/library-page
 * Route `/library`: ghép module `library` (W1 Nhập & Thư viện).
 */
import { LibraryWorkspace } from "@/modules/library";

/** Trang thư viện ảnh. */
export function LibraryPage() {
  return <LibraryWorkspace />;
}
