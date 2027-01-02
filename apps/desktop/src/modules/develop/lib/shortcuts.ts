/**
 * @module modules/develop/lib/shortcuts
 * Phím tắt của màn Chỉnh màu và các công cụ Cắt, Xoá vật thể, Bóp eo, Chỉnh từng vùng. Xử lý phím nằm ở
 * `components/develop-workspace`, `components/develop-canvas`, `components/white-picker`, `hooks/use-crop-keys` và
 * `hooks/use-retouch-keys`; phím của thanh trượt ở `core/ui/slider-row`.
 */
import type { Command, FixedShortcut, ShortcutScreen } from "@/core/hotkeys";

/** Lệnh của màn Chỉnh màu. */
export const DEVELOP_COMMANDS = {
  undo: { id: "develop.undo", label: "Hoàn tác", keys: [["Ctrl", "Z"]] },
  redo: {
    id: "develop.redo",
    label: "Làm lại",
    keys: [
      ["Ctrl", "Y"],
      ["Ctrl", "Shift", "Z"],
    ],
  },
  copy: { id: "develop.copy", label: "Sao chép chỉnh sửa", keys: [["Ctrl", "Shift", "C"]] },
  paste: { id: "develop.paste", label: "Dán chỉnh sửa", keys: [["Ctrl", "Shift", "V"]] },
  reset: { id: "develop.reset", label: "Đặt lại tất cả", keys: [["Ctrl", "Shift", "R"]] },
  selectAll: { id: "develop.selectAll", label: "Chọn mọi ảnh ở dải ảnh", keys: [["Ctrl", "A"]] },
  apply: {
    id: "develop.apply",
    label: "Áp chỉnh sửa cho các ảnh đang chọn",
    keys: [["Ctrl", "Shift", "S"]],
  },
  live: {
    id: "develop.live",
    label: "Bật hoặc tắt Chỉnh cùng lúc",
    keys: [["Ctrl", "Shift", "A"]],
  },
  autoTone: { id: "develop.autoTone", label: "Tự động chỉnh sáng", keys: [["A"]] },
  white: { id: "develop.white", label: "Hút màu trắng để cân bằng trắng", keys: [["I"]] },
  crop: { id: "develop.crop", label: "Mở công cụ Cắt và xoay", keys: [["R"]] },
  retouch: { id: "develop.retouch", label: "Mở công cụ Xoá vật thể", keys: [["Q"]] },
  waist: { id: "develop.waist", label: "Mở công cụ Bóp eo", keys: [["W"]] },
  local: { id: "develop.local", label: "Mở công cụ Chỉnh từng vùng", keys: [["M"]] },
  export: { id: "develop.export", label: "Xuất ảnh", keys: [["Ctrl", "Shift", "E"]] },
  before: { id: "develop.before", label: "Xem ảnh trước khi chỉnh", keys: [["\\"]] },
  split: { id: "develop.split", label: "Thanh quét so sánh trước và sau", keys: [["Y"]] },
  zoom: { id: "develop.zoom", label: "Vừa khung hoặc 100%", keys: [["Z"]] },
  panels: { id: "develop.panels", label: "Ẩn hoặc hiện hai bảng bên", keys: [["Tab"]] },
  filmstrip: { id: "develop.filmstrip", label: "Dải ảnh dưới", keys: [["F6"]] },
  leftPanel: { id: "develop.leftPanel", label: "Bảng trái", keys: [["F7"]] },
  rightPanel: { id: "develop.rightPanel", label: "Bảng phải", keys: [["F8"]] },
} satisfies Record<string, Command>;

const C = DEVELOP_COMMANDS;

/** Lệnh của màn vẫn chạy khi công cụ Cắt đang mở. */
export const WHILE_CROPPING = {
  undo: C.undo,
  redo: C.redo,
  copy: C.copy,
  paste: C.paste,
  reset: C.reset,
  export: C.export,
} satisfies Record<string, Command>;

/** Lệnh đóng một công cụ: cùng phím với lệnh mở nó, nên đổi phím là đổi cả hai. */
const finish = (open: Command, fixed: Command["fixed"] = [["Enter"]]): Command => ({
  ...open,
  label: "Xong (cũng là phím mở công cụ)",
  fixed,
});

/** Lệnh của công cụ Cắt. */
export const CROP_COMMANDS = {
  finish: finish(C.crop),
  swap: { id: "crop.swap", label: "Đổi khung dọc, ngang", keys: [["X"]] },
  guide: { id: "crop.guide", label: "Đổi lưới hướng dẫn", keys: [["O"]] },
} satisfies Record<string, Command>;

/** Lệnh chung của các công cụ vẽ lên ảnh. */
export const TOOL_COMMANDS = {
  undo: C.undo,
  smaller: { id: "tool.smaller", label: "Cọ nhỏ hơn", keys: [["["]] },
  larger: { id: "tool.larger", label: "Cọ lớn hơn", keys: [["]"]] },
  remove: { id: "tool.remove", label: "Bỏ vùng đang chọn", keys: [["Del"], ["Backspace"]] },
  marks: { id: "tool.marks", label: "Ẩn hoặc hiện ghim", keys: [["H"]] },
} satisfies Record<string, Command>;

/** Lệnh đóng từng công cụ vẽ. */
export const FINISH_COMMANDS = {
  retouch: finish(C.retouch),
  waist: finish(C.waist, [["Enter"], ["Esc"]]),
  local: finish(C.local),
} satisfies Record<string, Command>;

const T = TOOL_COMMANDS;
const EVERY_COMMAND = Object.values(C);

/** Thao tác xem ảnh khi đang mở một công cụ vẽ. */
const TOOL_VIEW: ReadonlyArray<Command | FixedShortcut> = [
  { keys: [["Space", "kéo"]], label: "Di chuyển ảnh khi phóng to" },
  { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
  C.before,
  { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau (công cụ vẫn mở)" },
];

/** Phím tắt của màn Chỉnh màu. */
export const DEVELOP_SHORTCUTS: ShortcutScreen = {
  id: "develop",
  title: "Chỉnh màu",
  groups: [
    {
      title: "Chỉnh sửa",
      items: [
        C.undo,
        C.redo,
        C.copy,
        C.paste,
        C.reset,
        C.autoTone,
        C.white,
        C.crop,
        C.retouch,
        C.waist,
        C.local,
        C.export,
      ],
    },
    {
      title: "Nhiều ảnh cùng lúc",
      items: [
        { keys: [["Ctrl", "nhấp"]], label: "Thêm hoặc bớt một ảnh ở dải ảnh" },
        { keys: [["Shift", "nhấp"]], label: "Chọn từ ảnh đang mở tới ảnh đó" },
        C.selectAll,
        C.apply,
        C.live,
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau trong nhóm" },
        { keys: [["Esc"]], label: "Bỏ chọn nhóm" },
      ],
    },
    {
      title: "Xem",
      items: [
        { keys: [["←"], ["→"]], label: "Ảnh trước, ảnh sau" },
        C.before,
        C.split,
        C.zoom,
        { keys: [["Ctrl", "lăn chuột"]], label: "Phóng to quanh con trỏ" },
        C.panels,
        C.filmstrip,
        C.leftPanel,
        C.rightPanel,
        { keys: [["Esc"]], label: "Thôi chỉnh da từng người, bỏ chọn nhóm, rồi về màn trước" },
      ],
    },
    {
      title: "Thanh trượt",
      items: [
        { keys: [["nhấp vào số"]], label: "Gõ giá trị" },
        { keys: [["Tab"]], label: "Nhận số, sang thanh kế tiếp" },
        { keys: [["↑"], ["↓"]], label: "Tăng, giảm một bước (giữ Shift: mười bước)" },
        { keys: [["nhấp đúp"]], label: "Đặt lại về mặc định" },
      ],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Xoá vật thể. */
export const RETOUCH_SHORTCUTS: ShortcutScreen = {
  id: "retouch",
  title: "Xoá vật thể",
  background: EVERY_COMMAND,
  groups: [
    {
      title: "Cọ",
      items: [
        T.smaller,
        T.larger,
        { keys: [["lăn chuột"]], label: "Đổi cỡ cọ" },
        { keys: [["Shift", "tô"]], label: "Tô nhiều nét, nhả Shift mới xoá" },
        { ...T.undo, label: "Bỏ nét vừa tô, hoặc hoàn tác" },
      ],
    },
    {
      title: "Vùng đã xoá",
      items: [{ ...T.remove, label: "Khôi phục vùng đang chọn" }, T.marks],
    },
    { title: "Xem", items: TOOL_VIEW },
    {
      title: "Kết thúc",
      items: [
        FINISH_COMMANDS.retouch,
        { keys: [["Esc"]], label: "Bỏ nét đang tô, rồi đóng công cụ" },
      ],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Cắt. */
export const CROP_SHORTCUTS: ShortcutScreen = {
  id: "crop",
  title: "Cắt và xoay",
  background: Object.values(WHILE_CROPPING),
  groups: [
    {
      title: "Khung cắt",
      items: [
        { keys: [["←"], ["→"], ["↑"], ["↓"]], label: "Dịch khung 1 điểm ảnh" },
        { keys: [["Shift", "←"]], label: "Dịch 10 điểm ảnh (với mọi mũi tên)" },
        CROP_COMMANDS.swap,
        CROP_COMMANDS.guide,
        { keys: [["Shift", "kéo góc"]], label: "Giữ tỉ lệ khung" },
        { keys: [["Alt", "kéo góc"]], label: "Đối xứng quanh tâm" },
      ],
    },
    {
      title: "Kết thúc",
      items: [CROP_COMMANDS.finish, { keys: [["Esc"]], label: "Huỷ, về khung cũ" }],
    },
  ],
};

/** Phím tắt khi đang mở công cụ Bóp eo. */
export const WAIST_SHORTCUTS: ShortcutScreen = {
  id: "waist",
  title: "Bóp eo",
  background: EVERY_COMMAND,
  groups: [
    {
      title: "Đường eo",
      items: [
        { keys: [["kéo"]], label: "Kẻ từ mép eo này sang mép eo kia" },
        { ...T.remove, label: "Bỏ đường đang chọn" },
        { ...T.marks, label: "Ẩn hoặc hiện các đường" },
        T.undo,
      ],
    },
    { title: "Xem", items: TOOL_VIEW },
    { title: "Đóng công cụ", items: [FINISH_COMMANDS.waist] },
  ],
};

/** Phím tắt khi đang mở công cụ Chỉnh từng vùng. */
export const LOCAL_SHORTCUTS: ShortcutScreen = {
  id: "local",
  title: "Chỉnh từng vùng",
  background: EVERY_COMMAND,
  groups: [
    {
      title: "Vùng",
      items: [
        { ...T.marks, label: "Tô đỏ vùng đang chọn để xem nó phủ tới đâu" },
        T.remove,
        { keys: [["Shift", "kéo"]], label: "Giữ hình tròn đều, hoặc dải chuyển thẳng ngang, dọc" },
        { ...T.undo, label: "Bỏ nét đang tô, hoặc hoàn tác" },
      ],
    },
    {
      title: "Cọ",
      items: [
        T.smaller,
        T.larger,
        { keys: [["lăn chuột"]], label: "Đổi cỡ cọ khi đang cầm cọ" },
        { keys: [["Alt", "tô"]], label: "Tạm đổi giữa tô thêm và bớt đi" },
      ],
    },
    { title: "Xem", items: TOOL_VIEW },
    {
      title: "Kết thúc",
      items: [
        FINISH_COMMANDS.local,
        { keys: [["Esc"]], label: "Bỏ nét đang tô, buông cọ, rồi đóng công cụ" },
      ],
    },
  ],
};
