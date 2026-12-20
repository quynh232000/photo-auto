/**
 * @module modules/library/lib/shortcuts
 * Mô tả phím tắt của Thư viện cho bảng phím tắt. Xử lý phím nằm ở `hooks/use-library-shortcuts`.
 */
import type { ShortcutScreen } from "@/core/lib/shortcuts";

/** Phím tắt của lưới ảnh và chế độ xem lớn. */
export const LIBRARY_SHORTCUTS: ShortcutScreen = {
  id: "library",
  title: "Thư viện",
  groups: [
    {
      title: "Chọn ảnh",
      items: [
        { keys: [["P"]], label: "Giữ ảnh (Pick)" },
        { keys: [["X"]], label: "Loại ảnh (Reject)" },
        { keys: [["U"]], label: "Bỏ cờ" },
        { keys: [["1"], ["2"], ["3"], ["4"], ["5"]], label: "Gắn 1–5 sao" },
        { keys: [["0"]], label: "Bỏ sao" },
        { keys: [["6"], ["7"], ["8"], ["9"]], label: "Nhãn đỏ, vàng, lục, lam" },
        { keys: [["Shift", "0"]], label: "Bỏ nhãn màu" },
      ],
    },
    {
      title: "Xem và di chuyển",
      items: [
        { keys: [["←"], ["→"], ["↑"], ["↓"]], label: "Chuyển ảnh đang trỏ" },
        { keys: [["Space"], ["Enter"]], label: "Xem lớn, bấm lại để về lưới" },
        { keys: [["G"]], label: "Duyệt nhóm chụp liên tiếp" },
        { keys: [["D"]], label: "Mở ảnh để chỉnh màu" },
        { keys: [["Esc"]], label: "Đóng ảnh lớn hoặc bỏ chọn" },
        { keys: [["Ctrl", "bấm chuột"]], label: "Chọn thêm từng ảnh" },
        { keys: [["Shift", "bấm chuột"]], label: "Chọn cả dải ảnh" },
      ],
    },
  ],
};
