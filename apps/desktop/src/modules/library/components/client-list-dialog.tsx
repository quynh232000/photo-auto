/**
 * @module modules/library/components/client-list-dialog
 * Hộp thoại tìm ảnh khách chọn, theo mã ảnh khách nhắn hoặc theo chính ảnh khách gửi, rồi lưu vào một bộ sưu tập.
 *
 * Ảnh chắc chắn được chọn sẵn. Ảnh cần xem lại thì không, để không giao nhầm ảnh cho khách. Hai tab gộp chung khi
 * lưu, vì một khách có thể vừa nhắn mã vừa gửi ảnh; số trên mỗi tab là số ảnh đang chọn ở tab đó.
 */
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { onFileDrop } from "@/core/ipc";
import { Button, IconButton, Segmented } from "@/core/ui";
import { useClientPhotos } from "../hooks/use-client-photos";
import {
  type CollectionTarget,
  useCollections,
  useMatchCodes,
  useSaveToCollection,
} from "../hooks/use-collections";
import { useLibraryStore } from "../store/library.store";
import type { Collection, MatchStatus, Photo } from "../types";
import { ClientCodesPanel } from "./client-codes-panel";
import { ClientPhotosPanel } from "./client-photos-panel";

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

/** Id ảnh đang chọn. */
type Picked = ReadonlySet<number>;

const without = (picked: Picked, id: number): Picked =>
  new Set([...picked].filter((p) => p !== id));

/** Số mục cần xem lại mà chưa chọn ảnh nào. */
function undecidedIn(matches: { status: MatchStatus; photos: Photo[] }[], picked: Picked): number {
  return matches.filter((m) => m.status === "review" && !m.photos.some((p) => picked.has(p.id)))
    .length;
}

/** Hộp thoại tìm ảnh khách chọn; gắn vào cây khi mở, gỡ ra khi đóng. */
export function ClientListDialog({ onClose }: ClientListDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const openCollection = useLibraryStore((s) => s.openCollection);
  const collections = useCollections().data ?? [];
  const match = useMatchCodes();
  const save = useSaveToCollection();
  const [text, setText] = useState("");
  const [tab, setTab] = useState<"codes" | "photos">("codes");
  const [codePicks, setCodePicks] = useState<Picked>(new Set());
  const [photoPicks, setPhotoPicks] = useState<Picked>(new Set());
  const photos = useClientPhotos((m) =>
    setPhotoPicks((prev) => new Set([...prev, ...m.photos.map((p) => p.id)])),
  );
  const [dragging, setDragging] = useState(false);
  /** Bộ sưu tập đã có để thêm vào; `null` là tạo bộ mới. */
  const [existing, setExisting] = useState<number | null>(null);
  const [typedName, setTypedName] = useState<string | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // `showModal` tự focus nút đầu tiên (nút đóng): đưa con trỏ về ô dán.
    dialog?.querySelector("textarea")?.focus();
    // Bấm vào chỗ trống của hộp thoại thì focus về `body`: phím tắt của lưới ảnh vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  const addPhotos = photos.add;
  useEffect(() => {
    let off: (() => void) | undefined;
    let gone = false;
    void onFileDrop((e) => {
      setDragging(e.type === "over");
      if (e.type === "leave") return;
      setTab("photos");
      if (e.type === "drop") void addPhotos(e.paths);
    }).then((stop) => {
      if (gone) stop();
      else off = stop;
    });
    return () => {
      gone = true;
      off?.();
    };
  }, [addPhotos]);

  const name = typedName ?? freeName(collections);
  const report = match.data;
  const picked = new Set([...codePicks, ...photoPicks]);
  const undecided =
    undecidedIn(report?.matches ?? [], picked) + undecidedIn(photos.results, picked);

  /** Chọn ảnh ở tab đang mở; bỏ thì bỏ ở cả hai tab, để ảnh đã bỏ chắc chắn không được lưu. */
  const toggle = (id: number) => {
    if (picked.has(id)) {
      setCodePicks((prev) => without(prev, id));
      setPhotoPicks((prev) => without(prev, id));
    } else {
      (tab === "codes" ? setCodePicks : setPhotoPicks)((prev) => new Set([...prev, id]));
    }
  };
  const search = () =>
    match.mutate(text, {
      onSuccess: (r) =>
        setCodePicks(
          new Set(
            r.matches.filter((m) => m.status === "found").flatMap((m) => m.photos.map((p) => p.id)),
          ),
        ),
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
            Tìm ảnh khách chọn
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>

        <div className="px-5 pb-3">
          <Segmented
            value={tab}
            onChange={setTab}
            options={[
              { value: "codes", label: "Theo mã ảnh", count: codePicks.size },
              { value: "photos", label: "Theo ảnh khách gửi", count: photoPicks.size },
            ]}
          />
        </div>

        <div className="flex min-h-0 flex-1 gap-4 px-5">
          {tab === "codes" ? (
            <ClientCodesPanel
              text={text}
              onText={(next) => {
                setText(next);
                // Kết quả cũ không còn khớp với danh sách đang sửa.
                match.reset();
                setCodePicks(new Set());
              }}
              onSearch={search}
              pending={match.isPending}
              error={match.error}
              report={report}
              picked={picked}
              onToggle={toggle}
            />
          ) : (
            <ClientPhotosPanel
              search={photos}
              dragging={dragging}
              picked={picked}
              onToggle={toggle}
            />
          )}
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
            ) : photos.running ? (
              <span className="text-neutral-400">Tìm xong hoặc bấm Dừng thì mới lưu được</span>
            ) : photos.waiting > 0 ? (
              <span className="text-amber-300">
                Còn {count(photos.waiting)} ảnh khách gửi chưa tìm
              </span>
            ) : undecided > 0 ? (
              <span className="text-amber-300">Còn {count(undecided)} mục chưa chọn ảnh</span>
            ) : null}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Huỷ
          </Button>
          <Button
            variant={picked.size > 0 ? "primary" : "secondary"}
            disabled={
              photos.running ||
              picked.size === 0 ||
              save.isPending ||
              (existing === null && name.trim() === "")
            }
            onClick={submit}
          >
            {save.isPending ? "Đang lưu…" : `Lưu ${count(picked.size)} ảnh`}
          </Button>
        </footer>
      </div>
    </dialog>
  );
}
