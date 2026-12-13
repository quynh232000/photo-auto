/**
 * @module app/routes/not-found-page
 * Route dự phòng cho đường dẫn không tồn tại.
 */
import { Link } from "react-router";
import { EmptyState } from "@/core/ui";

/** Trang "không tìm thấy", có liên kết về thư viện. */
export function NotFoundPage() {
  return (
    <EmptyState title="Không tìm thấy trang">
      <Link className="underline" to="/library">
        Về thư viện
      </Link>
    </EmptyState>
  );
}
