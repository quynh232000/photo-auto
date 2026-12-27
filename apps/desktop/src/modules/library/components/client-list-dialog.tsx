/**
 * @module modules/library/components/client-list-dialog
 * Hộp thoại lọc ảnh theo danh sách khách gửi: dán tin nhắn chứa mã ảnh, xem mã nào tìm thấy, mã nào cần chọn
 * tay (hai máy trùng số, tên gần giống) và mã nào không có, rồi lưu ảnh vào một bộ sưu tập.
 *
 * Ảnh chắc chắn được chọn sẵn. Ảnh cần xem lại thì không, để không giao nhầm ảnh cho khách.
 */
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Button, IconButton } from "@/core/ui";
import {
  type CollectionTarget,
  useCollections,
  useMatchCodes,
  useSaveToCollection,
} from "../hooks/use-collections";
import { basename } from "../lib/format";
import { useLibraryStore } from "../store/library.store";
import type { CodeMatch, Collection, MatchStatus, Photo } from "../types";

/** Thuộc tính của {@link ClientListDialog}. */
export interface ClientListDialogProps {
  /** Đóng hộp thoại. */
  onClose: () => void;
}

const DEFAULT_NAME = "Khách chọn";

const count = (n: number) => n.toLocaleString("vi-VN");

/** Tên gợi ý chưa dùng: "Khách chọn", "Khách chọn 2"… */
function freeName(collections: Collection[]): string {
  const used = new Set(collections.map((c) => c.name));
  let name = DEFAULT_NAME;
  for (let n = 2; used.has(name); n++) name = `${DEFAULT_NAME} ${n}`;
  return name;
}

/** Hộp thoại lọc theo danh sách; gắn vào cây khi mở, gỡ ra khi đóng. */
export function ClientListDialog({ onClose }: ClientListDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const openCollection = useLibraryStore((s) => s.openCollection);
  const collections = useCollections().data ?? [];
  const match = useMatchCodes();
  const save = useSaveToCollection();
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<ReadonlySet<number>>(new Set());
  /** Bộ sưu tập đã có để thêm vào; `null` là tạo bộ mới. */
  const [existing, setExisting] = useState<number | null>(null);
  const [typedName, setTypedName] = useState<string | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // `showModal` tự focus nút đầu tiên (nút đóng): đưa con trỏ về ô dán.
    input.current?.focus();
    // Bấm vào chỗ trống của hộp thoại thì focus về `body`: phím tắt của lưới ảnh vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  const name = typedName ?? freeName(collections);
  const report = match.data;
  const withStatus = (status: MatchStatus) =>
    report?.matches.filter((m) => m.status === status) ?? [];
  const found = withStatus("found");
  const review = withStatus("review");
  const missing = withStatus("missing");
  /** Mã cần xem lại mà chưa chọn ảnh nào. */
  const undecided = review.filter((m) => !m.photos.some((p) => picked.has(p.id))).length;

  const search = () =>
    match.mutate(text, {
      onSuccess: (r) =>
        setPicked(
          new Set(
            r.matches.filter((m) => m.status === "found").flatMap((m) => m.photos.map((p) => p.id)),
          ),
        ),
    });
  const toggle = (id: number) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  const submit = () => {
    const target: CollectionTarget = existing === null ? { name } : { id: existing };
    save.mutate(
      { target, ids: [...picked] },
      {
        onSuccess: (id) => {
          openCollection(id);
          onClose();
        },
      },
    );
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby="client-list-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e: KeyboardEvent) => e.nativeEvent.stopPropagation()}
      className="m-auto w-[min(920px,94vw)] rounded-xl bg-transparent p-0 text-neutral-200 opacity-100 transition-opacity duration-150 backdrop:bg-black/50 starting:opacity-0"
    >
      <div className="bg-panel flex h-[min(640px,88vh)] flex-col rounded-xl border border-neutral-700/60">
        <header className="flex shrink-0 items-center justify-between pt-3 pr-2.5 pb-2 pl-5">
          <h2 id="client-list-title" className="text-[15px] font-medium text-neutral-50">
            Lọc theo danh sách khách gửi
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>

        <div className="flex min-h-0 flex-1 gap-4 px-5">
          <div className="flex w-[260px] shrink-0 flex-col gap-2">
            <textarea
              ref={input}
              value={text}
              spellCheck={false}
              aria-label="Danh sách mã ảnh"
              placeholder={"Dán tin nhắn của khách, vd:\n0123, 456, DSC_0789\n120-125"}
              onChange={(e) => {
                setText(e.target.value);
                // Kết quả cũ không còn khớp với danh sách đang sửa.
                match.reset();
              }}
              className="bg-well min-h-0 flex-1 resize-none rounded-md border border-neutral-700/70 p-2.5 text-[13px] text-neutral-100 outline-none focus:border-neutral-500"
            />
            <Button
              variant={report ? "secondary" : "primary"}
              disabled={text.trim() === "" || match.isPending}
              onClick={search}
            >
              {match.isPending ? "Đang tìm…" : "Tìm ảnh"}
            </Button>
          </div>

          <div className="min-h-0 min-w-0 flex-1 overflow-y-auto pr-1 text-[13px]">
            {match.error ? (
              <p role="alert" className="text-red-300">
                Chưa tìm được: {match.error.message}
              </p>
            ) : !report ? (
              <p className="text-neutral-500">
                App so theo tên file: số có hay không có số 0 ở đầu đều được, và hiểu cả khoảng số
                như 120-125.
              </p>
            ) : report.matches.length === 0 ? (
              <p className="text-amber-300">Không thấy mã ảnh nào trong nội dung vừa dán.</p>
            ) : (
              <div className="flex flex-col gap-5">
                {missing.length > 0 ? (
                  <Group
                    title={`Không thấy (${count(missing.length)})`}
                    tone="text-red-300"
                    hint="Hỏi lại khách, hoặc kiểm tra đã nhập đủ thư mục ảnh chưa."
                  >
                    <p className="[overflow-wrap:anywhere] text-neutral-200 select-text">
                      {missing.map((m) => m.code).join(", ")}
                    </p>
                  </Group>
                ) : null}
                {review.length > 0 ? (
                  <Group
                    title={`Cần chọn (${count(review.length)})`}
                    tone="text-amber-300"
                    hint="Nhiều ảnh trùng số, hoặc tên chỉ gần giống. Bấm vào ảnh đúng."
                  >
                    <div className="flex flex-col gap-3">
                      {review.map((m) => (
                        <div key={m.code}>
                          <p className="mb-1 text-neutral-200">Khách ghi: {m.code}</p>
                          <Thumbs photos={m.photos} picked={picked} onToggle={toggle} />
                        </div>
                      ))}
                    </div>
                  </Group>
                ) : null}
                {found.length > 0 ? (
                  <Group
                    title={`Đã thấy (${count(found.length)} mã)`}
                    tone="text-emerald-300"
                    hint={rangeNote(found)}
                  >
                    <Thumbs photos={uniquePhotos(found)} picked={picked} onToggle={toggle} />
                  </Group>
                ) : null}
                {report.ignored.length > 0 ? (
                  <p className="text-[12px] [overflow-wrap:anywhere] text-neutral-500">
                    Bỏ qua chữ không phải mã: {report.ignored.join(" ")}
                  </p>
                ) : null}
              </div>
            )}
          </div>
        </div>

        <footer className="mt-3 flex shrink-0 flex-wrap items-center gap-2 border-t border-black/50 px-5 py-3 text-[13px]">
          <span className="text-neutral-400">Lưu vào</span>
          {collections.length > 0 ? (
            <select
              aria-label="Bộ sưu tập"
              value={existing ?? ""}
              onChange={(e) => setExisting(e.target.value ? Number(e.target.value) : null)}
              className="bg-well h-8 max-w-44 rounded-md px-2 text-neutral-200 outline-none"
            >
              <option value="">Bộ sưu tập mới</option>
              {collections.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          ) : null}
          {existing === null ? (
            <input
              type="text"
              aria-label="Tên bộ sưu tập mới"
              value={name}
              onChange={(e) => setTypedName(e.target.value)}
              className="bg-well h-8 w-44 rounded-md border border-neutral-700/70 px-2 text-neutral-100 outline-none focus:border-neutral-500"
            />
          ) : null}
          <span className="min-w-0 flex-1 text-[12.5px]">
            {save.error ? (
              <span role="alert" className="text-red-300">
                {save.error.message}
              </span>
            ) : undecided > 0 ? (
              <span className="text-amber-300">Còn {count(undecided)} mã chưa chọn ảnh</span>
            ) : null}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Huỷ
          </Button>
          <Button
            variant={report ? "primary" : "secondary"}
            disabled={
              !report ||
              picked.size === 0 ||
              save.isPending ||
              (existing === null && name.trim() === "")
            }
            onClick={submit}
          >
            {save.isPending ? "Đang lưu…" : `Lưu ${count(report ? picked.size : 0)} ảnh`}
          </Button>
        </footer>
      </div>
    </dialog>
  );
}

/** Các ảnh khác nhau của nhiều mã (một ảnh có thể khớp cả mã lẻ lẫn khoảng số). */
function uniquePhotos(matches: CodeMatch[]): Photo[] {
  return [...new Map(matches.flatMap((m) => m.photos).map((p) => [p.id, p])).values()];
}

/** Nói rõ khoảng số nào thiếu ảnh, vì các số còn lại trong khoảng không được báo "không thấy". */
function rangeNote(found: CodeMatch[]): string | undefined {
  const partial = found.filter((m) => m.photos.length < m.expected);
  if (partial.length === 0) return undefined;
  const parts = partial.map((m) => `${m.code} có ${m.photos.length}/${m.expected} ảnh`);
  return `Khoảng số thiếu ảnh: ${parts.join("; ")}.`;
}

/** Thuộc tính của {@link Group}. */
interface GroupProps {
  /** Tiêu đề kèm số lượng. */
  title: string;
  /** Lớp màu chữ của tiêu đề. */
  tone: string;
  /** Giải thích ngắn. */
  hint: string | undefined;
  /** Nội dung nhóm. */
  children: ReactNode;
}

/** Một nhóm kết quả. */
function Group({ title, tone, hint, children }: GroupProps) {
  return (
    <section>
      <h3 className={`font-medium ${tone}`}>{title}</h3>
      {hint ? <p className="mt-0.5 text-[12px] text-neutral-500">{hint}</p> : null}
      <div className="mt-2">{children}</div>
    </section>
  );
}

/** Thuộc tính của {@link Thumbs}. */
interface ThumbsProps {
  /** Ảnh cần hiện. */
  photos: Photo[];
  /** Id các ảnh đang chọn. */
  picked: ReadonlySet<number>;
  /** Chọn hoặc bỏ chọn một ảnh. */
  onToggle: (id: number) => void;
}

/** Dãy ảnh nhỏ bấm để chọn hoặc bỏ. */
function Thumbs({ photos, picked, onToggle }: ThumbsProps) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-2 p-0.5">
      {photos.map((p) => {
        const on = picked.has(p.id);
        return (
          <button
            key={p.id}
            type="button"
            aria-pressed={on}
            title={p.sourcePath}
            onClick={() => onToggle(p.id)}
            className={`overflow-hidden rounded-md text-left transition-colors ${
              on ? "ring-lamp-400 bg-neutral-700 ring-2" : "bg-raised opacity-60 hover:opacity-100"
            }`}
          >
            <img
              src={paAssetUrl("thumbs", p.fileHash)}
              alt=""
              loading="lazy"
              decoding="async"
              draggable={false}
              className="bg-well h-20 w-full object-contain"
            />
            <span className="block truncate px-1.5 py-1 text-[12px] text-neutral-200">
              {basename(p.sourcePath)}
            </span>
          </button>
        );
      })}
    </div>
  );
}
