/**
 * @module modules/normalize/components/ceremony-editor
 * Hộp thoại sửa danh sách phần lễ của dự án: đổi tên, nhóm, số ảnh tối thiểu, thứ tự; thêm và xoá phần. Chỉ ghi khi
 * bấm Lưu.
 */
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { Button, IconButton } from "@/core/ui";
import { useSaveCeremonies } from "../hooks/use-ceremony";
import { count } from "../lib/labels";
import type { Ceremony, CeremonyCount } from "../types";

/** Thuộc tính của {@link CeremonyEditor}. */
export interface CeremonyEditorProps {
  /** Danh sách đang lưu, kèm số ảnh để cảnh báo khi xoá. */
  items: ReadonlyArray<CeremonyCount>;
  /** Đóng hộp thoại. */
  onClose: () => void;
}

/** Một dòng đang sửa; `key` chỉ để React nhận ra dòng khi đổi thứ tự. */
interface Row extends Ceremony {
  key: number;
}

/** Số ảnh tối thiểu của một phần mới (khớp `DEFAULT_MIN` ở `ceremony.rs`). */
const DEFAULT_MIN = 5;

const FIELD =
  "bg-well h-8 min-w-0 rounded-md border border-neutral-700/70 px-2 text-[13px] text-neutral-100 outline-none focus:border-neutral-500";

/** Hộp thoại sửa danh sách; gắn vào cây khi mở, gỡ ra khi đóng. */
export function CeremonyEditor({ items, onClose }: CeremonyEditorProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const nextKey = useRef(items.length);
  const save = useSaveCeremonies();
  const [rows, setRows] = useState<Row[]>(() =>
    items.map(({ id, group, name, min }, key) => ({ key, id, group, name, min })),
  );

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Bấm vào chỗ trống thì focus về `body`: phím tắt của màn Cảnh vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  const patch = (key: number, change: Partial<Ceremony>) =>
    setRows((prev) => prev.map((r) => (r.key === key ? { ...r, ...change } : r)));
  const swap = (i: number, j: number) =>
    setRows((prev) => {
      const next = [...prev];
      const [a, b] = [next[i], next[j]];
      if (a && b) [next[i], next[j]] = [b, a];
      return next;
    });
  const add = () => {
    const key = nextKey.current++;
    setRows((prev) => [
      ...prev,
      { key, id: "", group: prev.at(-1)?.group ?? "", name: "", min: DEFAULT_MIN },
    ]);
  };

  const kept = new Set(rows.map((r) => r.id));
  const orphans = items.filter((c) => !kept.has(c.id)).reduce((n, c) => n + c.photos, 0);
  const unnamed = rows.some((r) => r.name.trim() === "");
  const submit = () =>
    save.mutate(
      rows.map(({ id, group, name, min }) => ({ id, group, name, min })),
      { onSuccess: onClose },
    );

  return (
    <dialog
      ref={ref}
      aria-labelledby="ceremony-editor-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e: KeyboardEvent) => e.nativeEvent.stopPropagation()}
      className="m-auto w-[min(640px,94vw)] rounded-xl bg-transparent p-0 text-neutral-200 opacity-100 transition-opacity duration-150 backdrop:bg-black/50 starting:opacity-0"
    >
      <div className="bg-panel flex max-h-[88vh] flex-col rounded-xl border border-neutral-700/60">
        <header className="flex shrink-0 items-center justify-between pt-3 pr-2.5 pb-1 pl-5">
          <h2 id="ceremony-editor-title" className="text-[15px] font-medium text-neutral-50">
            Các phần lễ của buổi chụp
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>
        <p className="px-5 pb-3 text-[13px] leading-5 text-neutral-400">
          Xoá những phần đám cưới này không có. Phần có ít ảnh hơn mức tối thiểu sẽ được báo; đặt 0
          để không báo.
        </p>
        <div className="min-h-0 flex-1 overflow-y-auto px-5">
          <div className="grid grid-cols-[140px_1fr_72px_96px] items-center gap-x-2 gap-y-1.5">
            <span className="text-[12px] text-neutral-500">Nhóm</span>
            <span className="text-[12px] text-neutral-500">Tên phần</span>
            <span className="text-[12px] text-neutral-500">Tối thiểu</span>
            <span />
            {rows.map((r, i) => (
              <div key={r.key} className="contents">
                <input
                  aria-label="Nhóm"
                  value={r.group}
                  maxLength={60}
                  onChange={(e) => patch(r.key, { group: e.target.value })}
                  className={FIELD}
                />
                <input
                  aria-label="Tên phần"
                  value={r.name}
                  maxLength={60}
                  onChange={(e) => patch(r.key, { name: e.target.value })}
                  className={FIELD}
                />
                <input
                  aria-label="Số ảnh tối thiểu"
                  type="number"
                  min={0}
                  max={9999}
                  value={r.min}
                  onChange={(e) => {
                    const min = Math.trunc(Number(e.target.value));
                    patch(r.key, { min: Math.min(9999, Math.max(0, min || 0)) });
                  }}
                  className={FIELD}
                />
                <span className="flex">
                  <IconButton
                    icon="up"
                    label="Đưa lên"
                    disabled={i === 0}
                    onClick={() => swap(i, i - 1)}
                  />
                  <IconButton
                    icon="down"
                    label="Đưa xuống"
                    disabled={i === rows.length - 1}
                    onClick={() => swap(i, i + 1)}
                  />
                  <IconButton
                    icon="close"
                    label="Xoá phần này"
                    onClick={() => setRows((prev) => prev.filter((x) => x.key !== r.key))}
                  />
                </span>
              </div>
            ))}
          </div>
          <Button variant="ghost" className="mt-2" onClick={add}>
            Thêm phần
          </Button>
        </div>
        <footer className="mt-2 flex shrink-0 items-center gap-2 border-t border-black/50 px-5 py-3">
          <span className="min-w-0 flex-1 text-[12.5px] leading-4">
            {save.error ? (
              <span role="alert" className="text-red-300">
                {save.error.message}
              </span>
            ) : orphans > 0 ? (
              <span className="text-amber-300">
                {count(orphans)} ảnh thuộc phần bị xoá sẽ trở thành chưa đặt.
              </span>
            ) : null}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Huỷ
          </Button>
          <Button variant="primary" disabled={unnamed || save.isPending} onClick={submit}>
            {save.isPending ? "Đang lưu…" : "Lưu"}
          </Button>
        </footer>
      </div>
    </dialog>
  );
}
