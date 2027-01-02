/**
 * @module core/hotkeys
 * Phím tắt đổi được: module khai báo lệnh, chỗ bắt phím hỏi {@link pressed}, nút ghi phím bằng {@link useKeyHints}.
 */
export {
  type KeyHints,
  keysOf,
  type Overrides,
  pressed,
  useKeyHints,
  useKeymap,
} from "./keymap.store";
export {
  comboOf,
  comboText,
  hasModifier,
  isTyping,
  keyName,
  refusal,
  sameCombo,
  sliderOwns,
} from "./keys";
export {
  type Combo,
  type Command,
  type FixedShortcut,
  isCommand,
  type KeyName,
  type Shortcut,
  type ShortcutGroup,
  type ShortcutScreen,
} from "./types";
