/**
 * @module modules/culling/lib/shortcuts
 * Phím tắt của màn duyệt nhóm, và các lệnh gắn cờ dùng chung với Thư viện. Xử lý phím nằm ở `components/burst-review`.
 */
import type { Command, ShortcutScreen } from "@/core/hotkeys";

/** Lệnh gắn cờ; Thư viện dùng cùng phím. */
export const FLAG_COMMANDS = {
  pick: { id: "photo.pick", label: "Giữ ảnh đang chọn", keys: [["P"]] },
  reject: { id: "photo.reject", label: "Loại ảnh đang chọn", keys: [["X"]] },
  none: { id: "photo.unflag", label: "Bỏ cờ", keys: [["U"]] },
} satisfies Record<string, Command>;

/** Lệnh của màn duyệt nhóm. */
export const BURST_COMMANDS = {
  ...FLAG_COMMANDS,
  keepOnly: { id: "burst.keepOnly", label: "Chỉ giữ ảnh này, loại ảnh còn lại", keys: [["K"]] },
  single: {
    id: "burst.single",
    label: "Xem riêng một ảnh hoặc cả nhóm",
    keys: [],
    fixed: [["Space"]],
  },
} satisfies Record<string, Command>;

const C = BURST_COMMANDS;

/** Phím tắt của màn duyệt nhóm chụp liên tiếp. */
export const BURST_SHORTCUTS: ShortcutScreen = {
  id: "burst",
  title: "Duyệt nhóm",
  groups: [
    { title: "Chọn ảnh", items: [C.pick, C.reject, C.none, C.keepOnly] },
    {
      title: "Xem và di chuyển",
      items: [
        { keys: [["←"], ["→"]], label: "Chọn ảnh trước, sau" },
        { keys: [["↑"], ["↓"]], label: "Sang nhóm trước, sau" },
        C.single,
        { keys: [["Esc"]], label: "Đóng" },
      ],
    },
  ],
};
