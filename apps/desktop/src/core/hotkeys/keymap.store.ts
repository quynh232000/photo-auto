/**
 * @module core/hotkeys/keymap.store
 * Phím người dùng đã đổi, và phép tra "phím vừa bấm là lệnh nào".
 *
 * Chỉ lưu những lệnh khác mặc định (`localStorage`, `pa.hotkeys.v1`), nên khi bản mới của app đổi phím mặc định thì lệnh
 * người dùng chưa đụng tới vẫn được cập nhật.
 */
import { create } from "zustand";
import { comboOf, comboText, sameCombo } from "./keys";
import type { Combo, Command } from "./types";

const STORAGE_KEY = "pa.hotkeys.v1";

/** Phím đã đổi theo `id` của lệnh; danh sách rỗng là người dùng đã gỡ hết phím. */
export type Overrides = Readonly<Record<string, ReadonlyArray<Combo>>>;

/** State của bộ phím. */
interface KeymapState {
  /** Các lệnh đã đổi phím. */
  overrides: Overrides;
  /** Đặt phím cho vài lệnh cùng lúc; lệnh trở về đúng mặc định thì thôi lưu. */
  setKeys: (changes: ReadonlyArray<readonly [Command, ReadonlyArray<Combo>]>) => void;
  /** Đưa mọi lệnh về mặc định. */
  resetAll: () => void;
}

/** Đọc bộ phím đã lưu; phần hỏng thì bỏ qua. */
function load(): Overrides {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    if (typeof saved !== "object" || saved === null) return {};
    const isCombo = (c: unknown): c is Combo =>
      Array.isArray(c) && c.length > 0 && c.every((k) => typeof k === "string");
    return Object.fromEntries(
      Object.entries(saved).filter(([, keys]) => Array.isArray(keys) && keys.every(isCombo)),
    );
  } catch {
    return {};
  }
}

/** Ghi bộ phím; không ghi được thì phím vẫn dùng được tới khi tắt app. */
function save(overrides: Overrides): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(overrides));
  } catch {
    // Hết chỗ lưu.
  }
}

const sameKeys = (a: ReadonlyArray<Combo>, b: ReadonlyArray<Combo>) =>
  a.length === b.length && a.every((combo) => b.some((other) => sameCombo(combo, other)));

/** Store bộ phím. */
export const useKeymap = create<KeymapState>((set, get) => ({
  overrides: load(),
  setKeys: (changes) => {
    const next = { ...get().overrides };
    for (const [command, keys] of changes) {
      if (sameKeys(keys, command.keys)) delete next[command.id];
      else next[command.id] = keys;
    }
    save(next);
    set({ overrides: next });
  },
  resetAll: () => {
    save({});
    set({ overrides: {} });
  },
}));

/** Phím đổi được đang dùng của một lệnh. */
export const keysOf = (command: Command, overrides: Overrides): ReadonlyArray<Combo> =>
  overrides[command.id] ?? command.keys;

/**
 * Lệnh mà phím vừa bấm gọi tới, hoặc `null`.
 *
 * Giữ thêm `Shift` vẫn tính là phím đó (đang giữ `Shift` để tô nhiều nét mà bấm `H`), trừ khi có lệnh được gán riêng cho
 * tổ hợp có `Shift`. Hàng số, và tổ hợp có `Ctrl` hoặc `Alt`, phải bấm đúng.
 * @param e sự kiện `keydown`
 * @param commands các lệnh đang chạy được, theo tên mà chỗ gọi dùng
 */
export function pressed<K extends string>(
  e: KeyboardEvent,
  commands: Readonly<Record<K, Command>>,
): K | null {
  const combo = comboOf(e);
  if (!combo) return null;
  const { overrides } = useKeymap.getState();
  const names = Object.keys(commands) as K[];
  const find = (wanted: Combo): K | null => {
    const hits = names.filter((name) => {
      const command = commands[name];
      const all = [...keysOf(command, overrides), ...(command.fixed ?? [])];
      return all.some((c) => sameCombo(c, wanted));
    });
    // Bản mới có thể thêm phím mặc định trùng với phím người dùng đã gán: phím người dùng gán thắng.
    return hits.find((name) => commands[name].id in overrides) ?? hits[0] ?? null;
  };
  const exact = find(combo);
  const [first, key] = combo;
  if (exact !== null || first !== "Shift" || !key || /^\d$/.test(key)) return exact;
  const taken = Object.values(overrides).some((keys) => keys.some((c) => sameCombo(c, combo)));
  return taken ? null : find([key]);
}

/** Cách ghi phím của lệnh lên nút và gợi ý. */
export interface KeyHints {
  /** Phím chính của lệnh, vd. `Ctrl+Z`; `null` khi lệnh không có phím. */
  keyOf: (command: Command) => string | null;
  /** `text` kèm phím trong ngoặc, vd. `Hoàn tác (Ctrl+Z)`; lệnh không có phím thì chỉ có `text`. */
  hint: (text: string, command: Command) => string;
}

/** Ghi phím đang dùng lên nút; component tự vẽ lại khi người dùng đổi phím. */
export function useKeyHints(): KeyHints {
  const overrides = useKeymap((s) => s.overrides);
  const keyOf = (command: Command) => {
    const combo = keysOf(command, overrides)[0] ?? command.fixed?.[0];
    return combo ? comboText(combo) : null;
  };
  return {
    keyOf,
    hint: (text, command) => {
      const key = keyOf(command);
      return key ? `${text} (${key})` : text;
    },
  };
}
