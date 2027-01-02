/**
 * @module core/hotkeys/types
 * Kiểu mô tả phím tắt. Mỗi module khai báo lệnh của mình một lần ở `lib/shortcuts.ts`; chỗ bắt phím, gợi ý trên nút và
 * bảng phím tắt đều đọc từ đó.
 */

/**
 * Tên phím như in trên bàn phím: chữ hoa (`"P"`), số, `"Ctrl"`, `"Shift"`, `"Alt"`, `"Space"`, `"Enter"`,
 * `"Esc"`, `"Tab"`, `"Del"`, `"F6"`, `"\\"`, `"?"`, `"←"`, `"→"`, `"↑"`, `"↓"`. Thao tác chuột viết thường
 * (vd. `"lăn chuột"`), không hiện trên sơ đồ bàn phím.
 */
export type KeyName = string;

/** Một tổ hợp: các phím bấm cùng lúc, xếp theo thứ tự `Ctrl`, `Alt`, `Shift`, phím chính. */
export type Combo = ReadonlyArray<KeyName>;

/** Lệnh đổi phím được. */
export interface Command {
  /**
   * Định danh ổn định, vd. `"develop.undo"`: phím người dùng đổi được lưu theo tên này, nên không đổi tên. Hai lệnh
   * cùng `id` ở hai màn là một, đổi phím một lần cho cả hai.
   */
  id: string;
  /** Việc lệnh này làm, nói theo màn đang hiện nó. */
  label: string;
  /** Phím mặc định; các tổ hợp tương đương nhau. */
  keys: ReadonlyArray<Combo>;
  /** Phím luôn chạy lệnh này, người dùng không gỡ được. */
  fixed?: ReadonlyArray<Combo>;
}

/** Phím hoặc thao tác chuột cố định, chỉ để hiện trong bảng phím tắt. */
export interface FixedShortcut {
  /** Các tổ hợp tương đương. */
  keys: ReadonlyArray<Combo>;
  /** Việc phím này làm. */
  label: string;
}

/** Một dòng trong bảng phím tắt. */
export type Shortcut = Command | FixedShortcut;

/** Một nhóm phím cùng mục đích. */
export interface ShortcutGroup {
  /** Tiêu đề nhóm. */
  title: string;
  /** Các phím trong nhóm. */
  items: ReadonlyArray<Shortcut>;
}

/** Mọi phím của một màn hình hoặc chế độ. */
export interface ShortcutScreen {
  /** Định danh ổn định, vd. `"library"`. */
  id: string;
  /** Tên màn hình. */
  title: string;
  /** Các nhóm phím. */
  groups: ReadonlyArray<ShortcutGroup>;
  /** Lệnh của màn bên dưới vẫn chạy khi màn này mở: không hiện trong bảng, nhưng không được trùng phím. */
  background?: ReadonlyArray<Command>;
}

/** Dòng này đổi phím được. */
export const isCommand = (s: Shortcut): s is Command => "id" in s;
