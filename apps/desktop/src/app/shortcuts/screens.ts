/**
 * @module app/shortcuts/screens
 * Gom phím tắt của mọi màn, và tìm lệnh đang giữ một tổ hợp khi người dùng gán lại phím.
 */
import {
  type Combo,
  type Command,
  isCommand,
  keysOf,
  type Overrides,
  type Shortcut,
  type ShortcutScreen,
  sameCombo,
} from "@/core/hotkeys";
import { BURST_SHORTCUTS } from "@/modules/culling";
import {
  CROP_SHORTCUTS,
  DEVELOP_SHORTCUTS,
  LOCAL_SHORTCUTS,
  RETOUCH_SHORTCUTS,
  WAIST_SHORTCUTS,
} from "@/modules/develop";
import { LIBRARY_SHORTCUTS } from "@/modules/library";
import { NORMALIZE_SHORTCUTS } from "@/modules/normalize";

/** Mọi màn có phím tắt, theo thứ tự hiện trong bảng. */
export const SCREENS: ReadonlyArray<ShortcutScreen> = [
  LIBRARY_SHORTCUTS,
  BURST_SHORTCUTS,
  NORMALIZE_SHORTCUTS,
  DEVELOP_SHORTCUTS,
  CROP_SHORTCUTS,
  RETOUCH_SHORTCUTS,
  WAIST_SHORTCUTS,
  LOCAL_SHORTCUTS,
];

/** Màn hiện sẵn khi mở bảng, theo đầu đường dẫn. */
const BY_ROUTE: ReadonlyArray<[string, ShortcutScreen]> = [
  ["/develop", DEVELOP_SHORTCUTS],
  ["/normalize", NORMALIZE_SHORTCUTS],
];

/**
 * Id của màn người dùng đang đứng. Màn phủ hoặc chế độ riêng tự đánh dấu bằng `data-shortcuts="<id>"`; còn lại chọn
 * theo đường dẫn.
 */
export function currentScreenId(pathname: string): string {
  return (
    document.querySelector<HTMLElement>("[data-shortcuts]")?.dataset.shortcuts ??
    (BY_ROUTE.find(([route]) => pathname.startsWith(route))?.[1] ?? LIBRARY_SHORTCUTS).id
  );
}

/** Lệnh đổi phím được mà màn hiện trong bảng. */
const commandsOf = (screen: ShortcutScreen): Command[] =>
  screen.groups.flatMap((g) => g.items).filter(isCommand);

/** Một lệnh đang giữ tổ hợp mà lệnh khác muốn nhận. */
export interface Holder {
  /** Lệnh đang giữ. */
  command: Command;
  /** Tên màn có lệnh đó. */
  screen: string;
}

/**
 * Các lệnh khác đang dùng `combo` và chạy được cùng lúc với `command`. Hai màn không bao giờ cùng mở (vd. Cảnh và Chỉnh
 * màu) thì dùng chung một phím được.
 */
export function holdersOf(command: Command, combo: Combo, overrides: Overrides): Holder[] {
  const found = new Map<string, Holder>();
  for (const screen of SCREENS) {
    const own = commandsOf(screen);
    const active = [...own, ...(screen.background ?? [])];
    if (!active.some((c) => c.id === command.id)) continue;
    for (const other of active) {
      if (other.id === command.id || found.has(other.id)) continue;
      if (keysOf(other, overrides).some((c) => sameCombo(c, combo))) {
        // Lệnh của màn bên dưới thì gọi theo tên của màn đó.
        const home = own.includes(other)
          ? screen
          : SCREENS.find((s) => commandsOf(s).includes(other));
        found.set(other.id, { command: other, screen: (home ?? screen).title });
      }
    }
  }
  return [...found.values()];
}

/** Mọi tổ hợp đang chạy một dòng, kể cả phím cố định. */
export const combosOf = (s: Shortcut, overrides: Overrides): ReadonlyArray<Combo> =>
  isCommand(s) ? [...keysOf(s, overrides), ...(s.fixed ?? [])] : s.keys;
