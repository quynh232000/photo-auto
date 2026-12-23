/**
 * @module app/shortcuts/shortcuts-dialog
 * Bảng phím tắt: chọn màn hình, xem sơ đồ bàn phím và danh sách phím. Mở bằng `?`, `F1`, mục
 * "Phím tắt" ở thanh điều hướng hoặc trang Cài đặt. Khi đang mở, bấm thử một phím thật sẽ tô sáng
 * chức năng của nó thay vì chạy lệnh.
 *
 * Nội dung lấy từ mô tả phím do từng module khai báo (`*_SHORTCUTS`).
 */
import { useEffect, useMemo, useState } from "react";
import { useLocation } from "react-router";
import type { KeyName, Shortcut, ShortcutScreen } from "@/core/lib/shortcuts";
import { IconButton, Kbd, Segmented } from "@/core/ui";
import { BURST_SHORTCUTS } from "@/modules/culling";
import { CROP_SHORTCUTS, DEVELOP_SHORTCUTS } from "@/modules/develop";
import { LIBRARY_SHORTCUTS } from "@/modules/library";
import { NORMALIZE_SHORTCUTS } from "@/modules/normalize";
import { KeyboardMap } from "./keyboard-map";
import { useShortcutsStore } from "./shortcuts.store";

const SCREENS: ReadonlyArray<ShortcutScreen> = [
  LIBRARY_SHORTCUTS,
  BURST_SHORTCUTS,
  NORMALIZE_SHORTCUTS,
  DEVELOP_SHORTCUTS,
  CROP_SHORTCUTS,
];

/** Màn hiện sẵn khi mở bảng, theo đầu đường dẫn. */
const BY_ROUTE: ReadonlyArray<[string, ShortcutScreen]> = [
  ["/develop", DEVELOP_SHORTCUTS],
  ["/normalize", NORMALIZE_SHORTCUTS],
];

/** Phím dùng được ở mọi màn. */
const GLOBAL: Shortcut = { keys: [["?"], ["F1"]], label: "Mở bảng phím tắt này" };

const SPECIAL: Record<string, KeyName> = {
  " ": "Space",
  Escape: "Esc",
  Control: "Ctrl",
  Meta: "Win",
  ArrowLeft: "←",
  ArrowRight: "→",
  ArrowUp: "↑",
  ArrowDown: "↓",
};

/** Tên phím trên sơ đồ ứng với một sự kiện bàn phím (không phụ thuộc Shift). */
function keyName(e: KeyboardEvent): KeyName {
  const digit = /^Digit(\d)$/.exec(e.code)?.[1];
  if (digit) return digit;
  if (e.code === "Slash") return "?";
  return SPECIAL[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
}

/** Đang gõ chữ trong ô nhập liệu. */
function isTyping(target: EventTarget | null): boolean {
  if (target instanceof HTMLInputElement) return !["range", "checkbox"].includes(target.type);
  return target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement;
}

/**
 * Bảng phím tắt kèm bộ bắt phím `?` / `F1`. Gắn một lần ở layout gốc và giữ gắn suốt phiên, để
 * bộ bắt phím đăng ký trước phím của các màn và chặn được chúng khi bảng đang mở.
 */
export function ShortcutsDialog() {
  const open = useShortcutsStore((s) => s.open);
  const [held, setHeld] = useState<ReadonlySet<KeyName>>(new Set());

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const { open: isOpen, setOpen } = useShortcutsStore.getState();
      if (!isOpen) {
        if (e.key === "F1" || (e.key === "?" && !isTyping(e.target))) {
          e.preventDefault();
          e.stopImmediatePropagation();
          setHeld(new Set());
          setOpen(true);
        }
        return;
      }
      // Bảng đang mở: không phím nào chạy lệnh ở màn bên dưới.
      e.stopImmediatePropagation();
      e.preventDefault();
      if (e.key === "Escape") {
        setOpen(false);
        return;
      }
      const name = keyName(e);
      setHeld((prev) => (prev.has(name) ? prev : new Set(prev).add(name)));
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (!useShortcutsStore.getState().open) return;
      const name = keyName(e);
      setHeld((prev) => new Set([...prev].filter((k) => k !== name)));
    };
    const release = () => setHeld(new Set());
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", release);
    };
  }, []);

  return open ? <ShortcutsSheet held={held} /> : null;
}

/** Phần hiển thị của bảng; `held` là các phím thật đang được giữ. */
function ShortcutsSheet({ held }: { held: ReadonlySet<KeyName> }) {
  const close = () => useShortcutsStore.getState().setOpen(false);
  const { pathname } = useLocation();
  // Màn phủ hoặc chế độ riêng tự đánh dấu bằng `data-shortcuts="<id>"`; còn lại chọn theo route.
  const [screenId, setScreenId] = useState(
    () =>
      document.querySelector<HTMLElement>("[data-shortcuts]")?.dataset.shortcuts ??
      (BY_ROUTE.find(([route]) => pathname.startsWith(route))?.[1] ?? LIBRARY_SHORTCUTS).id,
  );
  const screen = SCREENS.find((s) => s.id === screenId) ?? LIBRARY_SHORTCUTS;
  /** Phím đang rê chuột trên sơ đồ, hoặc tổ hợp của dòng đang rê trong danh sách. */
  const [pointed, setPointed] = useState<ReadonlySet<KeyName>>(new Set());

  const labels = useMemo(() => {
    const map = new Map<KeyName, string[]>();
    for (const s of [...screen.groups.flatMap((g) => g.items), GLOBAL]) {
      for (const combo of s.keys) {
        for (const key of combo) {
          const text = combo.length > 1 ? `${combo.join(" + ")}: ${s.label}` : s.label;
          map.set(key, [...(map.get(key) ?? []), text]);
        }
      }
    }
    return new Map([...map].map(([k, v]) => [k, [...new Set(v)].join("\n")]));
  }, [screen]);

  const lit = held.size > 0 ? held : pointed;
  /** Dòng khớp với phím đang giữ hoặc đang chỉ: mọi phím đó đều thuộc một tổ hợp của dòng. */
  const matches = (s: Shortcut) =>
    lit.size > 0 && s.keys.some((combo) => [...lit].every((k) => combo.includes(k)));

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center p-6">
      <button
        type="button"
        aria-label="Đóng bảng phím tắt"
        onClick={close}
        className="absolute inset-0 cursor-default bg-black/70"
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Phím tắt"
        className="bg-panel relative flex max-h-full w-[min(880px,100%)] flex-col overflow-hidden rounded-2xl shadow-[0_24px_80px_rgba(0,0,0,0.7)]"
      >
        <header className="flex flex-wrap items-center gap-x-4 gap-y-2 px-6 pt-5 pb-4">
          <h2 className="text-lg font-semibold text-neutral-50">Phím tắt</h2>
          <Segmented
            value={screen.id}
            onChange={setScreenId}
            options={SCREENS.map((s) => ({ value: s.id, label: s.title }))}
          />
          <IconButton icon="close" label="Đóng (Esc)" onClick={close} className="ml-auto" />
        </header>

        <div className="min-h-0 overflow-y-auto px-6 pb-6">
          <KeyboardMap
            labels={labels}
            lit={lit}
            onHover={(key) => setPointed(new Set(key ? [key] : []))}
          />
          <p className="mt-2.5 text-[13px] text-neutral-400">
            Phím sáng là phím có chức năng ở màn {screen.title}. Bấm thử một phím để xem nó làm gì.
          </p>

          <div className="mt-5 grid gap-x-10 gap-y-6 md:grid-cols-2">
            {screen.groups.map((group, i) => (
              <section key={group.title}>
                <h3 className="mb-1.5 text-[13px] font-semibold text-neutral-100">{group.title}</h3>
                <ul>
                  {[...group.items, ...(i === screen.groups.length - 1 ? [GLOBAL] : [])].map(
                    (s) => (
                      <li
                        key={s.label}
                        onPointerEnter={() => setPointed(new Set(s.keys[0]))}
                        onPointerLeave={() => setPointed(new Set())}
                        className={`-mx-2 flex min-h-8 items-center justify-between gap-4 rounded-md px-2 py-1 transition-colors ${
                          matches(s) ? "bg-lamp-900/60 text-lamp-200" : "text-neutral-300"
                        }`}
                      >
                        <span>{s.label}</span>
                        <Combos keys={s.keys} />
                      </li>
                    ),
                  )}
                </ul>
              </section>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

/** Các tổ hợp của một phím tắt: phím trong một tổ hợp nối bằng dấu +, các tổ hợp cách nhau. */
function Combos({ keys }: { keys: Shortcut["keys"] }) {
  return (
    <span className="flex shrink-0 flex-wrap items-center justify-end gap-x-1.5 gap-y-1">
      {keys.map((combo) => (
        <span key={combo.join("+")} className="flex items-center gap-1 text-neutral-500">
          {combo.map((k, i) => (
            <span key={k} className="flex items-center gap-1">
              {i > 0 ? "+" : null}
              <Kbd>{k}</Kbd>
            </span>
          ))}
        </span>
      ))}
    </span>
  );
}
