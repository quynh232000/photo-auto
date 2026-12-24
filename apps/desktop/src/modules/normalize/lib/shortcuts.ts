/**
 * @module modules/normalize/lib/shortcuts
 * Mô tả phím tắt của màn Cảnh cho bảng phím tắt. Xử lý phím nằm ở `hooks/use-scene-shortcuts`.
 */
import type { ShortcutScreen } from "@/core/lib/shortcuts";

/** Phím tắt của màn Cảnh. */
export const NORMALIZE_SHORTCUTS: ShortcutScreen = {
  id: "normalize",
  title: "Cảnh",
  groups: [
    {
      title: "Duyệt cảnh",
      items: [
        { keys: [["↑"], ["↓"]], label: "Cảnh trước, cảnh sau" },
        { keys: [["\\"]], label: "Xem ảnh trước khi cân" },
        { keys: [["L"]], label: "Khoá hoặc mở khoá cảnh" },
      ],
    },
    {
      title: "Ảnh trong cảnh",
      items: [
        { keys: [["←"], ["→"]], label: "Chuyển ảnh đang trỏ" },
        { keys: [["Shift", "bấm chuột"]], label: "Chọn cả dải ảnh" },
        { keys: [["Ctrl", "bấm chuột"]], label: "Chọn thêm từng ảnh" },
        { keys: [["S"]], label: "Tách cảnh từ ảnh đang trỏ" },
        { keys: [["R"]], label: "Lấy ảnh đang trỏ làm màu da chuẩn" },
        { keys: [["D"], ["Enter"]], label: "Mở ảnh để chỉnh màu" },
        { keys: [["Esc"]], label: "Bỏ chọn" },
      ],
    },
  ],
};
