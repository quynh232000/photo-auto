/**
 * @module core/lib/shortcuts
 * Kiểu mô tả phím tắt để hiện trong bảng phím tắt. Mỗi module khai báo phím của màn mình cạnh
 * chỗ xử lý phím; tầng `app` gom lại. Đây là **mô tả**: việc bắt phím vẫn do từng màn làm, nên
 * đổi phím thì sửa cả hai nơi. Kèm {@link isTyping} cho chỗ bắt phím.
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

/**
 * Người dùng đang gõ chữ trong một ô nhập liệu, nên phím chữ không phải phím tắt. Thanh trượt và ô đánh dấu
 * không tính: vừa kéo thanh trượt xong thì phím tắt vẫn phải chạy.
 * @param target `event.target` của sự kiện bàn phím
 */
export function isTyping(target: EventTarget | null): boolean {
  if (target instanceof HTMLInputElement) return !["range", "checkbox"].includes(target.type);
  return target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement;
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
