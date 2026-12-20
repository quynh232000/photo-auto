/**
 * @module core/lib/shortcuts
 * Kiểu mô tả phím tắt để hiện trong bảng phím tắt. Mỗi module khai báo phím của màn mình cạnh
 * chỗ xử lý phím; tầng `app` gom lại. Đây là **mô tả**: việc bắt phím vẫn do từng màn làm, nên
 * đổi phím thì sửa cả hai nơi.
 */

/**
 * Tên phím như in trên bàn phím: chữ hoa (`"P"`), số, `"Ctrl"`, `"Shift"`, `"Space"`, `"Enter"`,
 * `"Esc"`, `"Tab"`, `"F6"`, `"\\"`, `"?"`, `"←"`, `"→"`, `"↑"`, `"↓"`. Thao tác chuột viết thường
 * (vd. `"lăn chuột"`), không hiện trên sơ đồ bàn phím.
 */
export type KeyName = string;

/** Một phím tắt. */
export interface Shortcut {
  /** Các tổ hợp tương đương; mỗi tổ hợp là các phím bấm cùng lúc. */
  keys: ReadonlyArray<ReadonlyArray<KeyName>>;
  /** Việc phím này làm. */
  label: string;
}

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
}
