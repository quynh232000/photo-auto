/**
 * @module modules/culling/lib/shortcuts
 * Mô tả phím tắt của màn duyệt nhóm cho bảng phím tắt. Xử lý phím nằm ở
 * `components/burst-review`.
 */
import type { ShortcutScreen } from "@/core/lib/shortcuts";

/** Phím tắt của màn duyệt nhóm chụp liên tiếp. */
export const BURST_SHORTCUTS: ShortcutScreen = {
  id: "burst",
  title: "Duyệt nhóm",
  groups: [
    {
      title: "Chọn ảnh",
      items: [
        { keys: [["P"]], label: "Giữ ảnh đang chọn" },
        { keys: [["X"]], label: "Loại ảnh đang chọn" },
        { keys: [["U"]], label: "Bỏ cờ" },
        { keys: [["K"]], label: "Chỉ giữ ảnh này, loại ảnh còn lại" },
      ],
    },
    {
      title: "Xem và di chuyển",
      items: [
        { keys: [["←"], ["→"]], label: "Chọn ảnh trước, sau" },
        { keys: [["↑"], ["↓"]], label: "Sang nhóm trước, sau" },
        { keys: [["Space"]], label: "Xem riêng một ảnh hoặc cả nhóm" },
        { keys: [["Esc"]], label: "Đóng" },
      ],
    },
  ],
};
