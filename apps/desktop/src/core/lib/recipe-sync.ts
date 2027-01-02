/**
 * @module core/lib/recipe-sync
 * Phối hợp các màn khi recipe của nhiều ảnh được ghi một lượt (áp hàng loạt, hoàn tác cả lượt): trước khi ghi thì lưu
 * chỉnh sửa đang dở ở màn đang mở, ghi xong thì mọi màn đọc lại. Thiếu bước đầu, bản đang dở được lưu sau và đè mất
 * kết quả vừa áp.
 */
import type { QueryClient } from "@tanstack/react-query";

let saveEdits: (() => Promise<void>) | null = null;

/**
 * Màn đang giữ chỉnh sửa chưa lưu cho biết cách lưu ngay.
 * @param save lưu mọi thứ đang chờ; ném lỗi khi không lưu được
 * @returns hàm huỷ đăng ký, gọi khi rời màn
 */
export function onSaveEdits(save: () => Promise<void>): () => void {
  saveEdits = save;
  return () => {
    if (saveEdits === save) saveEdits = null;
  };
}

/** Lưu chỉnh sửa đang dở, nếu có. Gọi trước mọi lệnh ghi recipe của nhiều ảnh. */
export const savePendingEdits = async () => saveEdits?.();

/** Khoá React Query của những dữ liệu phụ thuộc recipe. Viết thẳng ra đây, vì `core` không import module. */
const RECIPE_DATA = [
  ["develop", "recipe"],
  ["develop", "history"],
  ["normalize", "results"],
] as const;

/** Các danh sách ảnh của Thư viện: dấu "đã chỉnh" và bộ lọc của nó theo recipe. */
const PHOTO_LISTS = ["library", "photos"] as const;

/** Recipe của nhiều ảnh vừa đổi: bỏ bản đang giữ của ảnh không mở, đọc lại phần đang hiện. */
export function recipesChanged(qc: QueryClient): void {
  for (const queryKey of RECIPE_DATA) {
    qc.removeQueries({ queryKey, type: "inactive" });
    void qc.invalidateQueries({ queryKey });
  }
  editedMarksChanged(qc);
}

/**
 * Có ảnh vừa thành "đã chỉnh", hoặc trở về chưa chỉnh. Danh sách ảnh không bị bỏ: về Thư viện là thấy lưới ngay, dấu cập
 * nhật sau.
 */
export function editedMarksChanged(qc: QueryClient): void {
  void qc.invalidateQueries({ queryKey: PHOTO_LISTS });
}
