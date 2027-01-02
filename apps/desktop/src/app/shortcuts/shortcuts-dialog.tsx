/**
 * @module app/shortcuts/shortcuts-dialog
 * Bảng phím tắt: xem, tìm và đổi phím. Mở bằng `?`, `F1`, mục "Phím tắt" ở thanh điều hướng hoặc trang Cài đặt.
 *
 * - **Xem:** chọn màn hình, xem sơ đồ bàn phím và danh sách phím. Bấm thử một phím thật sẽ tô sáng chức năng của nó
 *   thay vì chạy lệnh.
 * - **Đổi phím:** mỗi lệnh có nút gỡ, thêm và về mặc định ({@link KeyEditor}); phím mới dùng được ngay.
 * - **Tìm:** theo tên lệnh (không cần dấu) hoặc theo phím, trên mọi màn.
 *
 * Nội dung lấy từ các lệnh do từng module khai báo (`*_SHORTCUTS`).
 */
import { type RefObject, useEffect, useMemo, useRef, useState } from "react";
import { useLocation } from "react-router";
import {
  type Combo,
  comboOf,
  comboText,
  type FixedShortcut,
  isCommand,
  isTyping,
  type KeyName,
  keyName,
  refusal,
  type Shortcut,
  useKeymap,
} from "@/core/hotkeys";
import { Button, IconButton, Kbd, Segmented } from "@/core/ui";
import { assign, type Draft, KeyEditor, LockedKey } from "./key-editor";
import { KeyboardMap } from "./keyboard-map";
import { combosOf, currentScreenId, holdersOf, SCREENS } from "./screens";
import { useShortcutsStore } from "./shortcuts.store";

/** Phím dùng được ở mọi màn. */
const GLOBAL: FixedShortcut = { keys: [["?"], ["F1"]], label: "Mở bảng phím tắt này" };

/** Bấm "Đặt lại tất cả" lần đầu rồi để quá chừng này (ms) thì phải bấm lại từ đầu. */
const CONFIRM_MS = 4000;

/** Nơi bảng đang mở nhận phím từ bộ bắt phím chung. */
type KeyReceiver = RefObject<((e: KeyboardEvent) => void) | null>;

/** Bỏ dấu và viết thường, để tìm "hoan tac" ra "Hoàn tác". */
const plain = (text: string) =>
  text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .replaceAll("đ", "d");

/**
 * Bảng phím tắt kèm bộ bắt phím `?` / `F1`. Gắn một lần ở layout gốc và giữ gắn suốt phiên, để
 * bộ bắt phím đăng ký trước phím của các màn và chặn được chúng khi bảng đang mở.
 */
export function ShortcutsDialog() {
  const open = useShortcutsStore((s) => s.open);
  const receiver: KeyReceiver = useRef(null);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const { open: isOpen, setOpen } = useShortcutsStore.getState();
      if (isOpen) {
        // Không phím nào chạy lệnh ở màn bên dưới.
        e.stopImmediatePropagation();
        receiver.current?.(e);
      } else if (e.key === "F1" || (e.key === "?" && !isTyping(e.target))) {
        e.preventDefault();
        e.stopImmediatePropagation();
        setOpen(true);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  return open ? <ShortcutsSheet receiver={receiver} /> : null;
}

/** Phần hiển thị của bảng. */
function ShortcutsSheet({ receiver }: { receiver: KeyReceiver }) {
  const close = () => useShortcutsStore.getState().setOpen(false);
  const editing = useShortcutsStore((s) => s.editing);
  const setEditing = useShortcutsStore((s) => s.setEditing);
  const overrides = useKeymap((s) => s.overrides);
  const { pathname } = useLocation();
  const [screenId, setScreenId] = useState(() => currentScreenId(pathname));
  const screen = SCREENS.find((s) => s.id === screenId) ?? SCREENS[0];
  const [query, setQuery] = useState("");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  /** Phím thật đang được giữ. */
  const [held, setHeld] = useState<ReadonlySet<KeyName>>(new Set());
  /** Phím đang rê chuột trên sơ đồ, hoặc tổ hợp của dòng đang rê trong danh sách. */
  const [pointed, setPointed] = useState<ReadonlySet<KeyName>>(new Set());

  const dialogRef = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    dialogRef.current?.showModal();
    // `showModal` tự chọn nút đầu tiên: bỏ đi, để phím bấm thử không bấm nhầm nút.
    dialogRef.current?.focus();
  }, []);

  /** Nhận phím mới cho lệnh đang đổi. */
  const record = (current: Draft, e: KeyboardEvent) => {
    e.preventDefault();
    if (e.repeat) return;
    if (e.key === "Escape") {
      setDraft(null);
      return;
    }
    const combo = comboOf(e);
    if (!combo) return;
    const problem = refusal(combo);
    if (problem) {
      setDraft({ ...current, problem });
      return;
    }
    const holders = holdersOf(current.command, combo, overrides);
    if (holders.length > 0) {
      setDraft({ ...current, combo, holders, problem: null });
      return;
    }
    assign(current.command, combo);
    setDraft(null);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (draft && draft.combo === null) {
      record(draft, e);
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      if (draft) setDraft(null);
      else if (query) setQuery("");
      else close();
      return;
    }
    if (isTyping(e.target)) return;
    // Tab, Enter và phím cách vẫn dùng để đi giữa các nút và bấm chúng.
    if (!["Tab", "Enter", " "].includes(e.key)) e.preventDefault();
    const name = keyName(e);
    setHeld((prev) => (prev.has(name) ? prev : new Set(prev).add(name)));
  };
  useEffect(() => {
    receiver.current = onKeyDown;
    return () => {
      receiver.current = null;
    };
  });
  useEffect(() => {
    const onKeyUp = (e: KeyboardEvent) => {
      const name = keyName(e);
      setHeld((prev) => new Set([...prev].filter((k) => k !== name)));
    };
    const release = () => setHeld(new Set());
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", release);
    };
  }, []);

  const labels = useMemo(() => {
    const map = new Map<KeyName, string[]>();
    for (const s of [...(screen?.groups.flatMap((g) => g.items) ?? []), GLOBAL]) {
      for (const combo of combosOf(s, overrides)) {
        for (const key of combo) {
          const text = combo.length > 1 ? `${combo.join(" + ")}: ${s.label}` : s.label;
          map.set(key, [...(map.get(key) ?? []), text]);
        }
      }
    }
    return new Map([...map].map(([k, v]) => [k, [...new Set(v)].join("\n")]));
  }, [screen, overrides]);

  /** Các nhóm đang hiện: của màn đang chọn, hoặc mọi dòng khớp ô tìm trên mọi màn. */
  const wanted = plain(query.trim());
  const sections = useMemo(() => {
    if (!wanted) {
      return (screen?.groups ?? []).map((g, i, all) => ({
        id: `${screen?.id}:${g.title}`,
        title: g.title,
        items: i === all.length - 1 ? [...g.items, GLOBAL] : g.items,
      }));
    }
    const found = (s: Shortcut) =>
      plain(s.label).includes(wanted) ||
      combosOf(s, overrides).some((c) => plain(comboText(c)) === wanted);
    return SCREENS.flatMap((s) =>
      s.groups.map((g) => ({
        id: `${s.id}:${g.title}`,
        title: `${s.title}: ${g.title}`,
        items: g.items.filter(found),
      })),
    ).filter((g) => g.items.length > 0);
  }, [screen, wanted, overrides]);

  const lit = held.size > 0 ? held : pointed;
  /** Dòng khớp với phím đang giữ hoặc đang chỉ: mọi phím đó đều thuộc một tổ hợp của dòng. */
  const matches = (s: Shortcut) =>
    !editing &&
    lit.size > 0 &&
    combosOf(s, overrides).some((combo) => [...lit].every((k) => combo.includes(k)));

  return (
    <dialog
      ref={dialogRef}
      tabIndex={-1}
      aria-label="Phím tắt"
      onCancel={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
      className="m-auto max-h-[calc(100%-3rem)] w-[min(880px,calc(100%-3rem))] max-w-none overflow-hidden rounded-2xl bg-transparent p-0 text-neutral-200 shadow-[0_24px_80px_rgba(0,0,0,0.7)] outline-none! backdrop:bg-black/70 open:flex"
    >
      <div className="bg-panel flex min-h-0 w-full flex-col">
        <header className="flex flex-col gap-3 px-6 pt-5 pb-4">
          <div className="flex items-center gap-3">
            <h2 className="text-lg font-semibold text-neutral-50">Phím tắt</h2>
            <input
              type="search"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setDraft(null);
              }}
              placeholder="Tìm lệnh hoặc phím"
              aria-label="Tìm lệnh hoặc phím"
              className="bg-well h-8 min-w-0 flex-1 rounded-md border border-neutral-700/70 px-2.5 text-[13px] text-neutral-100 outline-none placeholder:text-neutral-500 focus:border-neutral-500"
            />
            <Button
              aria-pressed={editing}
              onClick={() => {
                setDraft(null);
                setNotice(null);
                setEditing(!editing);
              }}
            >
              {editing ? "Xong" : "Đổi phím"}
            </Button>
            <IconButton icon="close" label="Đóng (Esc)" onClick={close} />
          </div>
          {wanted ? null : (
            <div className="overflow-x-auto">
              <Segmented
                value={screen?.id ?? ""}
                onChange={(id) => {
                  setScreenId(id);
                  setDraft(null);
                }}
                options={SCREENS.map((s) => ({ value: s.id, label: s.title }))}
              />
            </div>
          )}
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-6">
          {editing ? (
            <p className="text-[13px] text-neutral-400">
              Bấm Thêm rồi bấm phím muốn dùng; một lệnh có thể có nhiều phím. Phím có ổ khoá thì giữ
              nguyên.
            </p>
          ) : wanted ? null : (
            <>
              <KeyboardMap
                labels={labels}
                lit={lit}
                onHover={(key) => setPointed(new Set(key ? [key] : []))}
              />
              <p className="mt-2.5 text-[13px] text-neutral-400">
                Phím sáng là phím có chức năng ở màn {screen?.title}. Bấm thử một phím để xem nó làm
                gì.
              </p>
            </>
          )}

          {sections.length === 0 ? (
            <p className="py-8 text-center text-[13px] text-neutral-400">
              Không có lệnh hay phím nào khớp “{query.trim()}”.
            </p>
          ) : null}
          <div className={`mt-5 grid gap-x-10 gap-y-6 ${editing ? "" : "md:grid-cols-2"}`}>
            {sections.map((section) => (
              <section key={section.id}>
                <h3 className="mb-1.5 text-[13px] font-semibold text-neutral-100">
                  {section.title}
                </h3>
                <ul>
                  {section.items.map((s) => {
                    const rowKey = `${section.id}:${s.label}`;
                    return (
                      <li
                        key={rowKey}
                        onPointerEnter={() => setPointed(new Set(combosOf(s, overrides)[0]))}
                        onPointerLeave={() => setPointed(new Set())}
                        className={`-mx-2 flex min-h-8 justify-between gap-4 rounded-md px-2 py-1 transition-colors ${
                          matches(s) ? "bg-lamp-900/60 text-lamp-200" : "text-neutral-300"
                        } ${editing ? "items-start hover:bg-neutral-800/50" : "items-center"}`}
                      >
                        <span className={editing ? "py-0.5" : ""}>{s.label}</span>
                        {!editing ? (
                          <Combos combos={combosOf(s, overrides)} />
                        ) : isCommand(s) ? (
                          <KeyEditor
                            rowKey={rowKey}
                            command={s}
                            draft={draft?.rowKey === rowKey ? draft : null}
                            onDraft={setDraft}
                            onNotice={setNotice}
                          />
                        ) : (
                          <span className="flex flex-wrap justify-end gap-1.5">
                            {s.keys.map((combo) => (
                              <LockedKey key={comboText(combo)} combo={combo} />
                            ))}
                          </span>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            ))}
          </div>
        </div>

        {editing ? (
          <footer className="flex items-center justify-between gap-4 border-t border-black/40 px-6 py-3">
            <span role="status" className="text-[13px] text-neutral-400">
              {notice}
            </span>
            <ResetAll
              onReset={() => {
                setDraft(null);
                setNotice("Mọi phím đã về mặc định.");
              }}
            />
          </footer>
        ) : null}
      </div>
    </dialog>
  );
}

/** Nút đưa mọi phím về mặc định; phải bấm hai lần vì không hoàn tác được. */
function ResetAll({ onReset }: { onReset: () => void }) {
  const changed = useKeymap((s) => Object.keys(s.overrides).length);
  const resetAll = useKeymap((s) => s.resetAll);
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const timer = window.setTimeout(() => setAsking(false), CONFIRM_MS);
    return () => window.clearTimeout(timer);
  }, [asking]);
  return (
    <Button
      variant={asking ? "danger" : "ghost"}
      disabled={changed === 0}
      onClick={() => {
        if (asking) {
          resetAll();
          onReset();
        }
        setAsking(!asking);
      }}
    >
      {asking ? `Bấm lần nữa để bỏ ${changed} thay đổi` : "Đặt lại tất cả"}
    </Button>
  );
}

/** Các tổ hợp của một phím tắt: phím trong một tổ hợp nối bằng dấu +, các tổ hợp cách nhau. */
function Combos({ combos }: { combos: ReadonlyArray<Combo> }) {
  if (combos.length === 0)
    return <span className="text-[12px] text-neutral-500">Chưa có phím</span>;
  return (
    <span className="flex shrink-0 flex-wrap items-center justify-end gap-x-1.5 gap-y-1">
      {combos.map((combo) => (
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
