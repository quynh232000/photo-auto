/**
 * @module modules/normalize/lib/shortcuts
 * Phím tắt của màn Cảnh. Xử lý phím nằm ở `hooks/use-scene-shortcuts`.
 */
import type { Command, ShortcutScreen } from "@/core/hotkeys";

/** Lệnh của màn Cảnh. */
export const SCENE_COMMANDS = {
  before: { id: "normalize.before", label: "Xem ảnh trước khi cân", keys: [["\\"]] },
  lock: { id: "normalize.lock", label: "Khoá hoặc mở khoá cảnh", keys: [["L"]] },
  split: { id: "normalize.split", label: "Tách cảnh từ ảnh đang trỏ", keys: [["S"]] },
  reference: {
    id: "normalize.reference",
    label: "Lấy ảnh đang trỏ làm màu da chuẩn",
    keys: [["R"]],
  },
  develop: {
    id: "normalize.develop",
    label: "Mở ảnh để chỉnh màu",
    keys: [["D"]],
    fixed: [["Enter"]],
  },
} satisfies Record<string, Command>;

const C = SCENE_COMMANDS;

/** Phím tắt của màn Cảnh. */
export const NORMALIZE_SHORTCUTS: ShortcutScreen = {
  id: "normalize",
  title: "Cảnh",
  groups: [
    {
      title: "Duyệt cảnh",
      items: [{ keys: [["↑"], ["↓"]], label: "Cảnh trước, cảnh sau" }, C.before, C.lock],
    },
    {
      title: "Ảnh trong cảnh",
      items: [
        { keys: [["←"], ["→"]], label: "Chuyển ảnh đang trỏ" },
        { keys: [["Shift", "bấm chuột"]], label: "Chọn cả dải ảnh" },
        { keys: [["Ctrl", "bấm chuột"]], label: "Chọn thêm từng ảnh" },
        C.split,
        C.reference,
        C.develop,
        { keys: [["Esc"]], label: "Bỏ chọn" },
      ],
    },
  ],
};
