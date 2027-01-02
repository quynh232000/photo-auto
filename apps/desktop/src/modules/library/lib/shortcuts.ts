/**
 * @module modules/library/lib/shortcuts
 * Phím tắt của Thư viện. Xử lý phím nằm ở `hooks/use-library-shortcuts` và `hooks/use-hold-original`.
 */
import type { Command, ShortcutScreen } from "@/core/hotkeys";
import { FLAG_COMMANDS } from "@/modules/culling";

/** Lệnh gắn sao, theo số sao. */
export const RATING_COMMANDS = {
  "0": { id: "library.rating0", label: "Bỏ sao", keys: [["0"]] },
  "1": { id: "library.rating1", label: "1 sao", keys: [["1"]] },
  "2": { id: "library.rating2", label: "2 sao", keys: [["2"]] },
  "3": { id: "library.rating3", label: "3 sao", keys: [["3"]] },
  "4": { id: "library.rating4", label: "4 sao", keys: [["4"]] },
  "5": { id: "library.rating5", label: "5 sao", keys: [["5"]] },
} satisfies Record<string, Command>;

/** Lệnh gắn nhãn màu, theo nhãn. */
export const LABEL_COMMANDS = {
  red: { id: "library.labelRed", label: "Nhãn đỏ", keys: [["6"]] },
  yellow: { id: "library.labelYellow", label: "Nhãn vàng", keys: [["7"]] },
  green: { id: "library.labelGreen", label: "Nhãn lục", keys: [["8"]] },
  blue: { id: "library.labelBlue", label: "Nhãn lam", keys: [["9"]] },
  none: { id: "library.labelNone", label: "Bỏ nhãn màu", keys: [["Shift", "0"]] },
} satisfies Record<string, Command>;

/** Lệnh xem và mở ảnh. */
export const LIBRARY_COMMANDS = {
  loupe: {
    id: "library.loupe",
    label: "Xem lớn, bấm lại để về lưới",
    keys: [],
    fixed: [["Space"], ["Enter"]],
  },
  burst: { id: "library.burst", label: "Duyệt nhóm chụp liên tiếp", keys: [["G"]] },
  develop: { id: "library.develop", label: "Mở ảnh để chỉnh màu", keys: [["D"]] },
  original: { id: "library.original", label: "Giữ để xem ảnh gốc", keys: [["\\"]] },
} satisfies Record<string, Command>;

const R = RATING_COMMANDS;
const L = LABEL_COMMANDS;

/** Phím tắt của lưới ảnh và chế độ xem lớn. */
export const LIBRARY_SHORTCUTS: ShortcutScreen = {
  id: "library",
  title: "Thư viện",
  groups: [
    {
      title: "Chọn ảnh",
      items: [
        { ...FLAG_COMMANDS.pick, label: "Giữ ảnh (Pick)" },
        { ...FLAG_COMMANDS.reject, label: "Loại ảnh (Reject)" },
        FLAG_COMMANDS.none,
      ],
    },
    {
      title: "Xem và di chuyển",
      items: [
        { keys: [["←"], ["→"], ["↑"], ["↓"]], label: "Chuyển ảnh đang trỏ" },
        LIBRARY_COMMANDS.loupe,
        LIBRARY_COMMANDS.burst,
        LIBRARY_COMMANDS.develop,
        LIBRARY_COMMANDS.original,
        { keys: [["Esc"]], label: "Đóng ảnh lớn hoặc bỏ chọn" },
        { keys: [["Ctrl", "bấm chuột"]], label: "Chọn thêm từng ảnh" },
        { keys: [["Shift", "bấm chuột"]], label: "Chọn cả dải ảnh" },
      ],
    },
    { title: "Gắn sao", items: [R[1], R[2], R[3], R[4], R[5], R[0]] },
    { title: "Nhãn màu", items: [L.red, L.yellow, L.green, L.blue, L.none] },
  ],
};
