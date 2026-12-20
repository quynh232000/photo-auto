/**
 * @module app/shortcuts/keyboard-map
 * Sơ đồ bàn phím: phím có chức năng ở màn đang xem được tô sáng, rê chuột vào để xem chức năng.
 */
import type { KeyName } from "@/core/lib/shortcuts";

/** Một phím trên sơ đồ: tên, và bề rộng theo đơn vị phím chữ (mặc định 1). */
type MapKey = KeyName | [KeyName, number];

const ROWS: ReadonlyArray<ReadonlyArray<MapKey>> = [
  ["Esc", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", ["Del", 2]],
  ["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=", ["Backspace", 2]],
  [["Tab", 1.5], "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]", ["\\", 1.5]],
  [["Caps", 1.75], "A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", ["Enter", 2.25]],
  [["Shift", 2.25], "Z", "X", "C", "V", "B", "N", "M", ",", ".", "?", "↑", ["Shift ", 1.75]],
  [["Ctrl", 1.5], ["Win", 1.25], ["Alt", 1.25], ["Space", 6], ["Ctrl ", 2], "←", "↓", "→"],
];

/** Thuộc tính của {@link KeyboardMap}. */
export interface KeyboardMapProps {
  /** Phím có chức năng → mô tả (hiện khi rê chuột). */
  labels: ReadonlyMap<KeyName, string>;
  /** Các phím đang được bấm hoặc đang được chỉ tới từ danh sách. */
  lit: ReadonlySet<KeyName>;
  /** Rê chuột vào hoặc ra khỏi một phím. */
  onHover: (key: KeyName | null) => void;
}

/** Sơ đồ bàn phím 75%. Phím trùng tên (Shift, Ctrl phải) viết kèm dấu cách ở cuối để phân biệt. */
export function KeyboardMap({ labels, lit, onHover }: KeyboardMapProps) {
  return (
    <div className="bg-well flex flex-col gap-1 rounded-xl p-3" aria-hidden="true">
      {ROWS.map((row) => (
        <div key={row.map(String).join()} className="flex gap-1">
          {row.map((k) => {
            const [id, width] = typeof k === "string" ? [k, 1] : k;
            const name = id.trim();
            const label = labels.get(name);
            const on = lit.has(name);
            return (
              <span
                key={id}
                title={label}
                onPointerEnter={() => onHover(label ? name : null)}
                onPointerLeave={() => onHover(null)}
                style={{ flexGrow: width, flexBasis: 0 }}
                className={`flex h-9 min-w-0 items-center justify-center rounded-md text-[12px] transition-colors ${
                  on
                    ? "bg-lamp-400 font-semibold text-neutral-950"
                    : label
                      ? "bg-lamp-900 text-lamp-200 font-medium shadow-[inset_0_-2px_0_rgba(0,0,0,0.35)]"
                      : "bg-panel text-neutral-600"
                }`}
              >
                {name}
              </span>
            );
          })}
        </div>
      ))}
    </div>
  );
}
