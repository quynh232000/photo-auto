/**
 * @module core/lib/back-target
 * Nơi quay về của một màn mở được từ nhiều nơi (vd. Chỉnh màu mở từ Thư viện hoặc từ Cảnh). Màn gọi
 * gửi kèm khi chuyển trang: `navigate("/develop/12", { state })`; màn được mở đọc qua `useLocation()`.
 */

/** Một màn để quay về. */
export interface BackTarget {
  /** Đường dẫn route. */
  path: string;
  /** Tên màn như trên thanh điều hướng, để ghi trên nút quay lại. */
  label: string;
}

/** Nội dung `location.state`. */
export interface BackState {
  /** Màn đã mở màn hiện tại. */
  from: BackTarget;
}
