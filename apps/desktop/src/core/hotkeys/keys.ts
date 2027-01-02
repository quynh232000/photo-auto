/**
 * @module core/hotkeys/keys
 * Đọc sự kiện bàn phím thành tên phím và tổ hợp. Hàm thuần, không biết phím nào làm việc gì.
 */
import type { Combo, KeyName } from "./types";

/** `event.key` của các phím có tên riêng. */
const BY_KEY: Record<string, KeyName> = {
  " ": "Space",
  Escape: "Esc",
  Delete: "Del",
  Control: "Ctrl",
  Meta: "Win",
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
};

/** `event.code` của các phím ký hiệu. */
const BY_CODE: Record<string, KeyName> = {
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  IntlBackslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "?",
  Space: "Space",
};

/** Các phím giữ kèm, không tự làm phím tắt được. */
const MODIFIERS: ReadonlySet<KeyName> = new Set([
  "Ctrl",
  "Alt",
  "AltGraph",
  "Shift",
  "Win",
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "Fn",
  "Dead",
  "Process",
  "Unidentified",
]);

/** Phím giữ cố định ở mọi màn: đổi đi thì dễ kẹt trong một màn hoặc mất cách di chuyển. */
const RESERVED: ReadonlySet<KeyName> = new Set([
  "Esc",
  "Enter",
  "Space",
  "←",
  "→",
  "↑",
  "↓",
  "?",
  "F1",
]);

/** Phím mà thanh trượt đang được chọn tự dùng (`event.key`). */
const SLIDER_KEYS: ReadonlySet<string> = new Set([
  "Tab",
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "ArrowDown",
  "Home",
  "End",
  "PageUp",
  "PageDown",
]);

/**
 * Tên phím ứng với một sự kiện bàn phím, không phụ thuộc `Shift`.
 *
 * Chữ cái lấy theo ký tự, để đúng với bàn phím xếp chữ khác QWERTY. Số và ký hiệu lấy theo vị trí phím, vì bố cục
 * tiếng Việt của Windows gõ hàng số ra `ă â ê ô`, và `Shift` đổi `1` thành `!`.
 */
export function keyName(e: KeyboardEvent): KeyName {
  if (/^[a-z]$/i.test(e.key)) return e.key.toUpperCase();
  const digit = /^Digit(\d)$/.exec(e.code)?.[1];
  if (digit) return digit;
  const physical = BY_CODE[e.code] ?? /^Key([A-Z])$/.exec(e.code)?.[1];
  if (physical) return physical;
  return BY_KEY[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
}

/** Đang giữ `Ctrl` (trên Mac là `Cmd`) hoặc `Alt`. */
export const hasModifier = (e: KeyboardEvent): boolean => e.ctrlKey || e.metaKey || e.altKey;

/** Tổ hợp đang bấm, hoặc `null` khi mới chỉ giữ phím kèm. */
export function comboOf(e: KeyboardEvent): Combo | null {
  const name = keyName(e);
  if (MODIFIERS.has(name)) return null;
  const combo: KeyName[] = [];
  if (e.ctrlKey || e.metaKey) combo.push("Ctrl");
  if (e.altKey) combo.push("Alt");
  if (e.shiftKey) combo.push("Shift");
  combo.push(name);
  return combo;
}

/** Hai tổ hợp là một. */
export const sameCombo = (a: Combo, b: Combo): boolean =>
  a.length === b.length && a.every((key, i) => key === b[i]);

/** Chữ của một tổ hợp, vd. `Ctrl+Z`. */
export const comboText = (combo: Combo): string => combo.join("+");

/**
 * Vì sao không gán được tổ hợp này, hoặc `null` nếu gán được.
 * @param combo tổ hợp người dùng vừa bấm
 */
export function refusal(combo: Combo): string | null {
  const key = combo.at(-1) ?? "";
  if (RESERVED.has(key)) return `Phím ${key} có việc cố định trong app, hãy chọn phím khác.`;
  if (combo.includes("Alt") && (key === "F4" || key === "Tab")) {
    return `${comboText(combo)} là phím của Windows, hãy chọn phím khác.`;
  }
  return null;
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

/** Thanh trượt đang được chọn và phím này là của nó: mũi tên chỉnh giá trị, `Tab` sang ô kế. */
export const sliderOwns = (e: KeyboardEvent): boolean =>
  e.target instanceof HTMLInputElement && e.target.type === "range" && SLIDER_KEYS.has(e.key);
